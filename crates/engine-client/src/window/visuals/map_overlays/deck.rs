// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Project visible section state onto authored overlay strips. See
//! src/cell.cpp:1464–1537 and src/map.cpp:5609–5710,7286–7530.
//! A section and its two neighbours must all read the same observation.

#[cfg(test)]
mod tests;

use super::Cached;
use crate::{
    session::SessionHost,
    visuals::{
        ResolvedVisual, VisualAssets, VisualConfig, VisualError,
        deck::{Art, Style},
    },
};
use engine_map::{CellCoord, SurfaceId, SurfaceNode, SurfaceSection};
use engine_render_proto::{RenderFramePacket, fog::FogCell};
use engine_schema::CounterId;
use engine_sim::{EntityId, ScopeTarget};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Intact(usize),
    Transition(usize),
    Cracked,
    End(usize),
    Head(usize, bool),
    Missing,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Status {
    #[default]
    Unknown,
    Open,
    Cracked,
    Missing,
}

struct Picture {
    #[cfg(test)]
    name: String,
    art: ResolvedVisual,
}

struct Strip {
    intact: Vec<Picture>,
    transitions: [Picture; 2],
    cracked: Picture,
    ends: [Picture; 2],
    heads: Option<[[Picture; 2]; 2]>,
    damage: Option<(CounterId, i64)>,
    along_x: bool,
}

impl Strip {
    fn load(
        style: &Style,
        config: &VisualConfig,
        assets: &mut VisualAssets,
    ) -> Result<Self, VisualError> {
        let mut picture = |key: &Art| -> Result<Picture, VisualError> {
            let mut art = assets
                .resolve_map_overlay(config, &key.name, key.data)?
                .ok_or_else(|| VisualError {
                    source: key.name.clone(),
                    line: 0,
                    section: format!("MapOverlayVisual:{}", key.name),
                    message: format!("missing deck image or frame {}", key.data),
                })?;
            if style.shadow_offset != [0; 2]
                && let Some(shadow) = &mut art.shadow
            {
                // Change the image origin, never its receiving cell or fog anchor.
                let frame = Arc::make_mut(shadow);
                frame.offset_x += style.shadow_offset[0];
                frame.offset_y += style.shadow_offset[1];
            }
            Ok(Picture {
                #[cfg(test)]
                name: key.name.clone(),
                art,
            })
        };
        Ok(Self {
            intact: style
                .intact
                .iter()
                .map(&mut picture)
                .collect::<Result<_, _>>()?,
            transitions: [
                picture(&style.transitions[0])?,
                picture(&style.transitions[1])?,
            ],
            cracked: picture(&style.cracked)?,
            ends: [picture(&style.ends[0])?, picture(&style.ends[1])?],
            heads: if let Some([negative, positive]) = &style.heads {
                Some([
                    [picture(&negative[0])?, picture(&negative[1])?],
                    [picture(&positive[0])?, picture(&positive[1])?],
                ])
            } else {
                None
            },
            damage: style.damage,
            along_x: style.along_x,
        })
    }

    fn apply(&self, shape: Shape, use_base_shadow: bool, item: &mut Cached) {
        let image = match shape {
            Shape::Intact(i) => &self.intact[i],
            Shape::Transition(i) => &self.transitions[i],
            Shape::Cracked => &self.cracked,
            Shape::End(i) => &self.ends[i],
            Shape::Head(side, broken) => {
                &self.heads.as_ref().expect("bound deck head")[side][usize::from(broken)]
            }
            Shape::Missing => return,
        };
        #[cfg(test)]
        item.name.clone_from(&image.name);
        item.body.frame = image.art.frame.clone();
        item.body.opacity = image.art.opacity;
        item.body.pick_through = !item.body.frame.depth_only;
        // The intact variation is a draw-time substitution. Its shadow still
        // comes from the underlying base data, unlike an explicitly chosen tile.
        let shadow = if use_base_shadow && matches!(shape, Shape::Intact(_)) {
            &self.intact[0].art.shadow
        } else {
            &image.art.shadow
        };
        item.shadow = shadow.as_ref().map(|frame| crate::sprite::SpriteInstance {
            frame: frame.clone(),
            ..item.body.clone()
        });
    }
}

fn initial(style: &Style, name: &str, data: u8) -> Shape {
    let matches = |a: &Art| a.data == data && a.name.eq_ignore_ascii_case(name);
    if let Some(heads) = &style.heads {
        for (side, pair) in heads.iter().enumerate() {
            if let Some(i) = pair.iter().position(matches) {
                return Shape::Head(side, i != 0);
            }
        }
    }
    if matches(&style.cracked) {
        Shape::Cracked
    } else if let Some(i) = style.ends.iter().position(matches) {
        Shape::End(i)
    } else if let Some(i) = style.transitions.iter().position(matches) {
        Shape::Transition(i)
    } else {
        Shape::Intact(style.intact.iter().position(matches).unwrap_or(0))
    }
}

fn variant(cell: CellCoord, style: &Style) -> usize {
    let i = cell.x.rem_euclid(4) + 4 * cell.y.rem_euclid(4);
    style
        .pattern
        .map_or(0, |pattern| usize::from(pattern[i as usize]))
}

fn facing(sides: [Status; 2], status: Status) -> [bool; 2] {
    sides.map(|s| s == status)
}

fn select(own: Status, sides: [Status; 2], base: Shape, normal: usize) -> Shape {
    if own == Status::Missing {
        return Shape::Missing;
    }
    if let Shape::Head(side, damaged) = base {
        let inner = sides[1 - side];
        return Shape::Head(
            side,
            damaged || own == Status::Cracked || matches!(inner, Status::Missing | Status::Cracked),
        );
    }
    // Only the simulation may remove a section. If it preserves an island
    // between two holes, keep a walkable damaged surface instead of a fake gap.
    match facing(sides, Status::Missing) {
        [true, true] => return Shape::Cracked,
        [true, false] => return Shape::End(0),
        [false, true] => return Shape::End(1),
        _ => {}
    }
    if let Shape::End(_) = base {
        return base;
    }
    if own == Status::Cracked {
        return Shape::Cracked;
    }
    let mut cracks = facing(sides, Status::Cracked);
    if let Shape::Transition(side) = base {
        cracks[side] = true;
    }
    match cracks {
        [true, true] => Shape::Cracked,
        [true, false] => Shape::Transition(0),
        [false, true] => Shape::Transition(1),
        _ => Shape::Intact(normal),
    }
}

struct Section {
    node: SurfaceNode,
    strip: usize,
    item: usize,
    original: Shape,
    variation: usize,
    initially_closed: bool,
    neighbours: [Option<usize>; 2],
    memory: Memory,
}

#[derive(Clone, Copy, Default)]
struct Memory {
    status: Status,
    drawn: Option<(Shape, bool)>,
    in_sight: bool,
}

#[derive(Default)]
pub(super) struct Decks {
    strips: Vec<Strip>,
    sections: Vec<Section>,
    by_center: HashMap<CellCoord, Vec<usize>>,
    restored: HashMap<SurfaceId, bool>,
    controllers: Vec<bool>,
}

/// Keep observer knowledge, never texture handles, when replacing a visual pack.
#[derive(Default)]
pub(super) struct History {
    observed: HashMap<SurfaceNode, Memory>,
    restored: HashMap<SurfaceId, bool>,
}

impl Decks {
    pub(super) fn history(&self) -> History {
        History {
            observed: self
                .sections
                .iter()
                .filter(|s| s.memory.drawn.is_some())
                .map(|s| (s.node, s.memory))
                .collect(),
            restored: self.restored.clone(),
        }
    }

    pub(super) fn restore(&mut self, items: &mut [Cached], history: &History) {
        for (id, restored) in &mut self.restored {
            *restored = history.restored.get(id).copied().unwrap_or(false);
        }
        for section in &mut self.sections {
            let Some(memory) = history.observed.get(&section.node) else {
                continue;
            };
            let Some((shape, base_shadow)) = memory.drawn else {
                continue;
            };
            let strip = &self.strips[section.strip];
            // A newly authored layout need not include the previous variant.
            let shape = match shape {
                Shape::Intact(i) if i >= strip.intact.len() => Shape::Intact(section.variation),
                Shape::Head(..) if strip.heads.is_none() => section.original,
                other => other,
            };
            let item = &mut items[section.item];
            item.visible = shape != Shape::Missing;
            strip.apply(shape, base_shadow, item);
            section.memory = Memory {
                status: memory.status,
                drawn: Some((shape, base_shadow)),
                in_sight: false,
            };
        }
    }

    pub(super) fn bind(
        &mut self,
        section: SurfaceSection,
        strip: usize,
        style: &Style,
        record: &engine_map::retail::OverlayRecord,
        item: usize,
    ) {
        let original = initial(
            style,
            record.name.as_deref().unwrap_or(""),
            record.data.unwrap_or(0),
        );
        let node = SurfaceNode {
            surface: section.surface,
            cell: record.cell,
        };
        self.by_center
            .entry(section.center())
            .or_default()
            .push(self.sections.len());
        self.restored.entry(node.surface).or_insert(false);
        self.sections.push(Section {
            node,
            strip,
            item,
            original,
            variation: variant(section.center(), style),
            neighbours: [None; 2],
            initially_closed: !section.enabled,
            memory: Memory::default(),
        });
    }

    pub(super) fn finish(&mut self, host: Option<&SessionHost>) {
        if self.sections.is_empty() {
            return;
        }
        let by_node: HashMap<_, _> = self
            .sections
            .iter()
            .enumerate()
            .map(|(i, s)| (s.node, i))
            .collect();
        for i in 0..self.sections.len() {
            let s = &self.sections[i];
            let along_x = self.strips[s.strip].along_x;
            let node = s.node;
            self.sections[i].neighbours = [-1, 1].map(|step| {
                let mut cell = node.cell;
                if along_x {
                    cell.x = cell.x.checked_add(step)?;
                } else {
                    cell.y = cell.y.checked_add(step)?;
                }
                let j = *by_node.get(&SurfaceNode { cell, ..node })?;
                (self.strips[self.sections[j].strip].along_x == along_x).then_some(j)
            });
        }
        if let Some(h) = host {
            self.controllers = h
                .rules()
                .templates()
                .iter()
                .map(|definition| {
                    self.strips.iter().any(|strip| {
                        strip
                            .damage
                            .is_some_and(|(id, _)| definition.counters.contains(&id))
                    })
                })
                .collect();
        }
    }

    fn cracks(&mut self, host: &SessionHost, frame: &RenderFramePacket) {
        for entity in &frame.entities {
            if self.controllers.get(entity.template_id as usize) != Some(&true)
                || entity.blueprint_pending
                || !entity.identity.identified()
            {
                continue;
            }
            let at = CellCoord {
                x: (entity.x >> 32) as i32,
                y: (entity.y >> 32) as i32,
            };
            let Some(indices) = self.by_center.get(&at) else {
                continue;
            };
            for &i in indices {
                let section = &mut self.sections[i];
                if !section.memory.in_sight || section.memory.status != Status::Open {
                    continue;
                }
                let Some((counter, threshold)) = self.strips[section.strip].damage else {
                    continue;
                };
                if let Some(id) = EntityId::from_wire(entity.handle.0)
                    && host
                        .sim()
                        .template(id)
                        .is_some_and(|t| t.0 == entity.template_id)
                    && host
                        .sim()
                        .counter(ScopeTarget::Entity(id), counter)
                        .is_some_and(|n| n >= threshold)
                {
                    section.memory.status = Status::Cracked;
                }
            }
        }
    }

    pub(super) fn update(
        &mut self,
        items: &mut [Cached],
        frame: &RenderFramePacket,
        host: Option<&SessionHost>,
    ) {
        if self.sections.is_empty() {
            return;
        }
        let Some(host) = host.filter(|h| h.sim().frame() == frame.frame) else {
            return;
        };
        let mut any = false;
        for s in &mut self.sections {
            let [x, y, _] = items[s.item].body.position;
            let seen = frame
                .fog
                .as_ref()
                .is_none_or(|f| f.get(x.floor() as i32, y.floor() as i32) == FogCell::Visible);
            s.memory.in_sight = seen;
            if !seen {
                continue;
            }
            any = true;
            if host.sim().surface_enabled(s.node) {
                if s.memory.status == Status::Missing
                    || (s.initially_closed && s.memory.status == Status::Unknown)
                {
                    self.restored.insert(s.node.surface, true);
                }
                s.memory.status = Status::Open;
            } else {
                s.memory.status = Status::Missing;
            }
        }
        if !any {
            return;
        }
        self.cracks(host, frame);
        for s in &mut self.sections {
            if s.memory.in_sight
                && s.memory.status == Status::Open
                && s.original == Shape::Cracked
                && !self.restored[&s.node.surface]
            {
                s.memory.status = Status::Cracked;
            }
        }
        for i in 0..self.sections.len() {
            let s = &self.sections[i];
            if !s.memory.in_sight {
                continue;
            }
            let sides = s
                .neighbours
                .map(|n| n.map_or(Status::Unknown, |j| self.sections[j].memory.status));
            let base = if self.restored[&s.node.surface] {
                match s.original {
                    Shape::Head(side, _) => Shape::Head(side, false),
                    Shape::Intact(_) => s.original,
                    _ => Shape::Intact(0),
                }
            } else {
                s.original
            };
            let normal = if let Shape::Intact(n @ 1..) = base {
                n
            } else {
                s.variation
            };
            let selected = select(s.memory.status, sides, base, normal);
            let base_shadow = base == Shape::Intact(0);
            if s.memory.drawn != Some((selected, base_shadow)) {
                let item = &mut items[s.item];
                item.visible = selected != Shape::Missing;
                self.strips[s.strip].apply(selected, base_shadow, item);
                self.sections[i].memory.drawn = Some((selected, base_shadow));
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Layout {
    cells: HashMap<CellCoord, SurfaceSection>,
    strips: HashMap<(Option<usize>, String, u8), usize>,
}

impl Layout {
    pub(super) fn new(host: Option<&SessionHost>) -> Self {
        let mut layout = Self::default();
        if let Some(h) = host {
            for &section in h.map().sections() {
                for node in section.nodes() {
                    layout.cells.insert(node.cell, section);
                }
            }
        }
        layout
    }

    pub(super) fn section(&self, cell: CellCoord) -> Option<SurfaceSection> {
        self.cells.get(&cell).copied()
    }

    pub(super) fn load(
        &mut self,
        decks: &mut Decks,
        region: Option<usize>,
        style: &Style,
        config: &VisualConfig,
        assets: &mut VisualAssets,
    ) -> Result<usize, VisualError> {
        let key = (region, style.cracked.name.clone(), style.cracked.data);
        if let Some(&idx) = self.strips.get(&key) {
            return Ok(idx);
        }
        let idx = decks.strips.len();
        decks.strips.push(Strip::load(style, config, assets)?);
        self.strips.insert(key, idx);
        Ok(idx)
    }
}
