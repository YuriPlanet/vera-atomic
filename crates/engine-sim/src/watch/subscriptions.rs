// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compiled fan-out. Only subscriptions intersecting a changed input get
//! sampled, even for a stationary target revealed by somebody else's move.
use super::*;
use engine_schema::WatchDependency;

pub(crate) fn dirty_page(dirty: &mut ScopedTags, bounds: engine_map::CellBounds, index: usize) {
    let width = bounds.width();
    let page = (index / width / CHUNK) * width.div_ceil(CHUNK) + (index % width) / CHUNK;
    dirty.set(page, true);
}
const CHUNK: usize = 8;
#[derive(Default)]
pub(super) struct Inputs {
    pub keys: Vec<Key>,
    pub crossed: Vec<Crossing>,
    pub retired: Vec<SlotHandle>,
    pub cells: ScopedTags,
    pub all_sight: bool,
    pub sensor_changes: u32,
    pub scratch: Vec<usize>,
    pub overflow: Option<EventId>,
    pub changes: Vec<(Dependency, SlotTarget)>,
    pub dirty: ScopedTags,
    pub initial: bool,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Dependency {
    Tag(TagId),
    Owned(TagId),
    Counter(CounterId),
}

impl From<WatchDependency> for Dependency {
    fn from(dep: WatchDependency) -> Self {
        match dep {
            WatchDependency::Tag(_, id) => Dependency::Tag(id),
            WatchDependency::Counter(_, id) => Dependency::Counter(id),
            WatchDependency::Owned(id) => Dependency::Owned(id),
        }
    }
}

#[derive(Default)]
struct Chunk {
    rules: Vec<usize>,
    contacts: ScopedTags,
}

pub(super) struct Subscriptions {
    pub rules: Vec<Rule>,
    pub houses: u32,
    pub sight: Option<EventId>,
    pub spatial: bool,
    pub instant: bool,
    pub deaths: bool,
    pub members: Vec<ScopedTags>,
    pub dependencies: Vec<(Dependency, usize)>,
    pub sensors: ScopedTags,
    pub gates: Vec<Dependency>,
    pub volatile_templates: ScopedTags,
    pub volatile: ScopedTags,
    bounds: Option<engine_map::CellBounds>,
    chunks: Vec<Chunk>,
    unrestricted: Vec<usize>,
}

fn range<T: Ord + Copy>(values: &[(T, usize)], key: T) -> &[(T, usize)] {
    let first = values.partition_point(|v| v.0 < key);
    &values[first..first + values[first..].partition_point(|v| v.0 == key)]
}

impl Subscriptions {
    pub fn compile(
        rules: &Rules,
        map: Option<&StaticMap>,
        houses: u32,
    ) -> Result<Option<Self>, InitError> {
        let mut ranked: Vec<_> = rules
            .rules()
            .iter()
            .enumerate()
            .filter_map(|(i, d)| {
                let EventKind::Watch(spec) = d.event else {
                    return None;
                };
                (d.global || !d.templates.is_empty()).then(|| {
                    (
                        d.dispatch_key(),
                        Rule {
                            id: EventId(i as u32),
                            spec,
                        },
                    )
                })
            })
            .collect();
        if ranked.is_empty() {
            return Ok(None);
        }
        ranked.sort_by(|a, b| a.0.cmp(&b.0));
        let bounds = map.and_then(StaticMap::bounds);
        let sight = ranked
            .iter()
            .find_map(|(_, r)| r.spec.observed().then_some(r.id));
        let mut result = Self {
            houses,
            bounds,
            sight,
            instant: false,
            spatial: false,
            deaths: false,
            rules: Vec::with_capacity(ranked.len()),
            members: vec![ScopedTags::default(); ranked.len()],
            dependencies: Vec::new(),
            unrestricted: Vec::new(),
            chunks: Vec::new(),
            sensors: ScopedTags::default(),
            gates: Vec::new(),
            volatile_templates: ScopedTags::default(),
            volatile: ScopedTags::default(),
        };
        let mut links = 0usize;
        for (_, rule) in ranked {
            let id = rule.id;
            let invalid = |field| {
                let mut error = InitError::default();
                error.reject(
                    RuntimeUnsupported::Event(id),
                    None,
                    RuntimeUnsupportedReason::Field(field),
                );
                error
            };
            let s = rule.spec;
            if s.house.is_some_and(|n| u32::from(n) >= houses) {
                return Err(invalid("Watch.House"));
            }
            if let Some(surface) = s.surface
                && map.is_none_or(|m| surface != 0 && !m.surface_ids().any(|s| s.0 == surface))
            {
                return Err(invalid("Watch.Surface"));
            }
            if s.observed() && bounds.is_none() {
                return Err(invalid("observations require a map"));
            }
            let idx = result.rules.len();
            result.rules.push(rule);
            result.deaths |= s.edge == WatchEdge::Death;
            result.instant |= matches!(s.edge, WatchEdge::Enter | WatchEdge::Leave);
            if s.scope == WatchScope::Entity || s.observed() {
                result.spatial = true;
                if let Some([a, b, c, d]) = s.rect {
                    let (Some((x0, y0)), Some((x1, y1))) = (
                        result.chunk_xy(CellCoord { x: a, y: b }),
                        result.chunk_xy(CellCoord { x: c, y: d }),
                    ) else {
                        return Err(invalid("Watch.Rect"));
                    };
                    let width = bounds.unwrap().width().div_ceil(CHUNK);
                    links = links.saturating_add((x1 - x0 + 1).saturating_mul(y1 - y0 + 1));
                    if links > MAX_KEYS {
                        return Err(invalid("watch chunk capacity"));
                    }
                    if result.chunks.is_empty() {
                        result.build_chunks()
                    }
                    for y in y0..=y1 {
                        for x in x0..=x1 {
                            result.chunks[y * width + x].rules.push(idx);
                        }
                    }
                } else {
                    result.unrestricted.push(idx);
                }
            }
            let def = &rules.rules()[id.0 as usize];
            for dep in def.watch_dependencies(rules).map_err(invalid)? {
                let key = Dependency::from(dep);
                result.dependencies.push((key, idx));
            }
        }
        if sight.is_some() {
            for (idx, template) in rules.templates().iter().enumerate() {
                // Direction changes can alter a cone without a position change.
                if template.visibility_detector_area.is_some_and(|area| {
                    matches!(
                        rules.search_areas[area.0 as usize].shape,
                        engine_schema::AreaShape::Cone { .. }
                            | engine_schema::AreaShape::Line { .. }
                    )
                }) {
                    result.volatile_templates.set(idx, true);
                }
                let Some(condition) = template.identity.active_condition else {
                    continue;
                };
                match WatchDependency::collect(
                    rules,
                    WatchScope::Entity,
                    vec![Condition::Ref(condition)],
                ) {
                    Ok(deps) => result.gates.extend(deps.into_iter().map(Dependency::from)),
                    // Non-indexable inputs (health, facing etc.) require direct
                    // checks, restricted to these mounted emitters only.
                    Err(_) => result.volatile_templates.set(idx, true),
                }
            }
            result.gates.sort_unstable();
            result.gates.dedup();
        }
        result.dependencies.sort_unstable();
        result.dependencies.dedup();
        if sight.is_some() && result.chunks.is_empty() {
            result.build_chunks()
        }
        Ok(Some(result))
    }

    fn build_chunks(&mut self) {
        let b = self.bounds.expect("checked watch map");
        self.chunks.resize_with(
            b.width().div_ceil(CHUNK) * b.height().div_ceil(CHUNK),
            Chunk::default,
        );
    }
    fn chunk_xy(&self, cell: CellCoord) -> Option<(usize, usize)> {
        let b = self.bounds?;
        b.index(cell)?;
        Some((
            cell.x.abs_diff(b.min().x) as usize / CHUNK,
            cell.y.abs_diff(b.min().y) as usize / CHUNK,
        ))
    }
    pub fn chunk(&self, p: Place) -> Option<usize> {
        let (x, y) = self.chunk_xy(p.cell)?;
        Some(y * self.bounds?.width().div_ceil(CHUNK) + x)
    }
    pub fn leave_region(&mut self, slot: usize, old: Place, new: Option<Place>) {
        let local = self.chunk(old).and_then(|id| self.chunks.get(id));
        for &idx in self
            .unrestricted
            .iter()
            .chain(local.into_iter().flat_map(|c| &c.rules))
        {
            if !new.is_some_and(|p| self.rules[idx].contains(p)) {
                self.members[idx].set(slot, false);
            }
        }
    }
    pub fn update_contacts(&mut self, slot: usize, old: Option<Place>, new: Option<Place>) {
        if self.sight.is_none() {
            return;
        }
        let from = old.and_then(|p| self.chunk(p));
        let to = new.and_then(|p| self.chunk(p));
        if from != to {
            if let Some(id) = from {
                self.chunks[id].contacts.set(slot, false)
            }
            if let Some(id) = to {
                self.chunks[id].contacts.set(slot, true)
            }
        }
    }
    pub fn at(&self, p: Option<Place>) -> impl Iterator<Item = usize> + '_ {
        let local = p
            .and_then(|p| self.chunk(p))
            .and_then(|i| self.chunks.get(i));
        self.unrestricted
            .iter()
            .chain(local.into_iter().flat_map(|c| &c.rules))
            .copied()
    }
    pub fn affected(&self, d: Dependency) -> &[(Dependency, usize)] {
        range(&self.dependencies, d)
    }
    pub fn contacts(&self, id: usize) -> impl Iterator<Item = usize> + '_ {
        self.chunks[id].contacts.iter()
    }
    pub fn sensor_changed(
        &self,
        cells: &mut ScopedTags,
        overflow: &mut Option<EventId>,
        work: &mut usize,
        p: Place,
        radius: u16,
    ) {
        let Some((x, y)) = self.chunk_xy(p.cell) else {
            return;
        };
        let b = self.bounds.unwrap();
        let w = b.width().div_ceil(CHUNK);
        let h = b.height().div_ceil(CHUNK);
        let r = usize::from(radius).div_ceil(CHUNK);
        let (x0, x1) = (x.saturating_sub(r), (x + r).min(w - 1));
        let (y0, y1) = (y.saturating_sub(r), (y + r).min(h - 1));
        let pages = (x1 - x0 + 1) * (y1 - y0 + 1);
        if pages > *work {
            overflow.get_or_insert(self.sight.expect("observed cells"));
            return;
        }
        *work -= pages;
        for row in y0..=y1 {
            for col in x0..=x1 {
                let idx = row * w + col;
                if !self.chunks[idx].contacts.is_empty() {
                    cells.set(idx, true);
                }
            }
        }
    }
}

impl Inputs {
    pub fn mark(&mut self, rule: Rule, key: Key) {
        if self.keys.len() >= MAX_KEYS {
            self.overflow.get_or_insert(rule.id);
        } else {
            self.keys.push(key);
        }
    }
    pub fn cross(&mut self, rule: Rule, key: Key, place: Place) {
        if self.crossed.len() >= crate::MAX_FRAME_DERIVED_EVENTS {
            self.overflow.get_or_insert(rule.id);
        } else {
            self.crossed.push(Crossing { key, place });
        }
    }
}
