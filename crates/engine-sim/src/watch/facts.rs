// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! World crossings and authorized contacts never share an implicit actor.
//! The handle identifying an observer's contact stays private to this module.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Fact {
    pub matched: bool,
    pub owner: Option<HouseId>,
    pub place: Option<Place>,
    pub enabled: bool,
}

impl Key {
    pub fn root(self, owner: Option<HouseId>, place: Option<Place>, bucket: Bucket) -> Event {
        let source = if let SlotTarget::Entity(e) = self.subject {
            Some(e)
        } else {
            None
        };
        Event {
            bucket: Some(bucket),
            subject: self.subject,
            source,
            caster_house: owner,
            target: None,
            target_cell: place.map(|p| p.cell),
            target_surface: place.filter(|p| p.layer == Layer::Ground).map(|p| {
                crate::SurfaceTarget {
                    position: crate::Position::at_cell_center(p.cell),
                    node: engine_map::SurfaceNode {
                        surface: engine_map::SurfaceId(p.surface),
                        cell: p.cell,
                    },
                }
            }),
            depth: 0,
            sequence_parent: None,
        }
    }
}

impl WatchState {
    pub(super) fn test(&mut self, sim: &Sim, key: Key, instant: Option<Place>) -> Result<Fact, ()> {
        let rule = self.index.rules[key.rule];
        let w = rule.spec;
        if !self.spend(key.rule) {
            return Err(());
        }
        self.stats.samples += 1;
        let owner = match key.subject {
            SlotTarget::Entity(id) => sim.owner_slot(id),
            _ => key.house(),
        };
        let event = key.root(owner, instant, Bucket::Watch(rule.id, None));
        let enabled = match w.enabled {
            Some(id) => sim.target_condition(event, Condition::Ref(id), &mut self.work)?,
            None => true,
        };
        let mut fact = Fact {
            matched: false,
            owner,
            place: instant,
            enabled,
        };
        if !enabled {
            return Ok(fact);
        }
        let def = &sim.rules.rules()[rule.id.0 as usize];
        if let Some(entity) = key.entity() {
            let Some(template) = sim.template_slot(entity) else {
                return Ok(fact);
            };
            if !def.global && !def.templates.contains(&template) {
                return Ok(fact);
            }
            if instant.is_none() {
                if sim.topology_blueprint_pending(entity) {
                    return Ok(fact);
                }
                let place = sim.spatial_pose_slot(entity).map(Place::from);
                if place.is_none_or(|p| !rule.contains(p)) {
                    return Ok(fact);
                }
                fact.place = place;
            }
            if w.observed() {
                let h = owner.expect("observer required");
                let access = sim.access_for_slot(h, entity, &mut self.work)?;
                if !access.visible || w.scope == WatchScope::Identified && !access.identified {
                    fact.place = None;
                    return Ok(fact);
                }
                if let Some(id) = w.filter {
                    let Some(face) = access.appearance else {
                        return Ok(fact);
                    };
                    if !sim.apparent_filter_matches(
                        h,
                        face,
                        &sim.rules.filters[id.0 as usize],
                        &mut self.work,
                    )? {
                        fact.place = None;
                        return Ok(fact);
                    }
                }
            }
        }
        // An unavailable contact cannot make a negated predicate true.
        // The expression itself can only read the admitted subject's inputs.
        for &op in &def.conditions {
            if !sim.target_condition(event, op, &mut self.work)? {
                return Ok(fact);
            }
        }
        fact.matched = true;
        Ok(fact)
    }

    pub(super) fn confirm_destruction(&mut self, sim: &Sim, entity: SlotHandle, place: Place) {
        if sim.topology_blueprint_pending(entity) {
            return;
        }
        let mut candidates = Vec::new();
        for idx in self.index.at(Some(place)) {
            let rule = self.index.rules[idx];
            if rule.spec.edge == WatchEdge::Death && rule.contains(place) {
                for h in observers(rule.spec, self.index.houses) {
                    if candidates.len() >= self.work {
                        self.inputs.overflow.get_or_insert(rule.id);
                        break;
                    }
                    candidates.push(Key {
                        rule: idx,
                        subject: SlotTarget::House(h),
                        contact: Some(entity),
                    });
                }
            }
        }
        for key in candidates {
            let rule = self.index.rules[key.rule];
            match self.test(sim, key, Some(place)) {
                Ok(fact) if fact.matched => self.inputs.cross(rule, key, place),
                Ok(_) => (),
                Err(()) => {
                    self.inputs.overflow.get_or_insert(rule.id);
                    break;
                }
            }
        }
    }

    fn bind(&mut self, sim: &Sim, idx: usize, e: SlotHandle) {
        let rule = self.index.rules[idx];
        if rule.spec.instantaneous() {
            return;
        }
        let def = &sim.rules.rules()[rule.id.0 as usize];
        let applies = sim
            .template_slot(e)
            .is_some_and(|template| def.global || def.templates.contains(&template))
            && !sim.topology_blueprint_pending(e)
            && sim
                .spatial_pose_slot(e)
                .is_some_and(|p| rule.contains(p.into()));
        self.index.members[idx].set(e.slot as usize, applies);
        if !applies {
            return;
        }
        if rule.spec.observed() {
            for h in observers(rule.spec, self.index.houses) {
                self.inputs.mark(
                    rule,
                    Key {
                        rule: idx,
                        subject: SlotTarget::House(h),
                        contact: Some(e),
                    },
                );
            }
        } else {
            self.inputs.mark(
                rule,
                Key {
                    rule: idx,
                    subject: SlotTarget::Entity(e),
                    contact: None,
                },
            );
        }
    }

    fn wake_slot(&mut self, sim: &Sim, slot: usize) {
        let Some(&generation) = sim.entities.generations.get(slot) else {
            return;
        };
        let entity = SlotHandle {
            slot: slot as u32,
            generation,
        };
        // Retain old keys even after a jump out of the last covered chunk.
        for &(key, _) in self.ledger.for_slot(slot as u32) {
            self.inputs.mark(self.index.rules[key.rule], key);
        }
        if !sim.is_alive_slot(entity) {
            return;
        }
        let current = sim.spatial_pose_slot(entity).map(Place::from);
        let mut rules = std::mem::take(&mut self.inputs.scratch);
        for idx in self.index.at(current) {
            if self.work == 0 {
                self.inputs.overflow.get_or_insert(self.index.rules[idx].id);
                break;
            }
            self.work -= 1;
            rules.push(idx);
        }
        for idx in rules.drain(..) {
            self.bind(sim, idx, entity)
        }
        self.inputs.scratch = rules;
    }

    fn dependency(&mut self, sim: &Sim, idx: usize, target: SlotTarget) {
        let rule = self.index.rules[idx];
        if rule.spec.instantaneous() {
            return;
        }
        let player = if let SlotTarget::House(h) = target {
            Some(h)
        } else {
            None
        };
        if rule.spec.scope == WatchScope::Global {
            self.inputs.mark(
                rule,
                Key {
                    rule: idx,
                    subject: SlotTarget::Global,
                    contact: None,
                },
            );
        } else if rule.spec.scope == WatchScope::House {
            for h in
                observers(rule.spec, self.index.houses).filter(|&h| player.is_none_or(|p| h == p))
            {
                self.inputs.mark(
                    rule,
                    Key {
                        rule: idx,
                        subject: SlotTarget::House(h),
                        contact: None,
                    },
                );
            }
        } else if let SlotTarget::Entity(entity) = target {
            if rule.spec.scope == WatchScope::Entity {
                self.inputs.mark(
                    rule,
                    Key {
                        rule: idx,
                        subject: target,
                        contact: None,
                    },
                );
                self.inputs.dirty.set(entity.slot as usize, true);
            }
        } else {
            // Reverse fan-out is restricted to entities inside this watched
            // region, not the cartesian product of houses and map objects.
            for slot in self.index.members[idx].iter() {
                if self.work == 0 {
                    self.inputs.overflow.get_or_insert(rule.id);
                    break;
                }
                self.work -= 1;
                let Some((e, _)) = sim.indexed_pose(slot as u32) else {
                    continue;
                };
                if rule.spec.observed() {
                    for h in observers(rule.spec, self.index.houses)
                        .filter(|h| player.is_none_or(|p| *h == p))
                    {
                        self.inputs.mark(
                            rule,
                            Key {
                                rule: idx,
                                subject: SlotTarget::House(h),
                                contact: Some(e),
                            },
                        );
                    }
                } else if player.is_none_or(|h| sim.owner_slot(e) == Some(h)) {
                    self.inputs.mark(
                        rule,
                        Key {
                            rule: idx,
                            subject: SlotTarget::Entity(e),
                            contact: None,
                        },
                    );
                }
            }
        }
    }

    pub(super) fn candidates(&mut self, sim: &Sim) -> Vec<Key> {
        if !self.inputs.initial || self.inputs.all_sight {
            for i in 0..self.index.rules.len() {
                let w = self.index.rules[i].spec;
                if (!self.inputs.initial && !w.spatial()) || (self.inputs.all_sight && w.observed())
                {
                    self.dependency(sim, i, SlotTarget::Global);
                }
            }
            self.inputs.initial = true;
            self.inputs.all_sight = false;
        }
        if self.inputs.sensor_changes != 0 {
            for slot in self.index.sensors.iter() {
                if self.inputs.sensor_changes & (1 << sim.entities.owners[slot].0) != 0 {
                    self.inputs.dirty.set(slot, true);
                }
            }
            self.inputs.sensor_changes = 0;
        }
        for slot in self.index.volatile.iter() {
            self.inputs.dirty.set(slot, true);
        }
        let mut changes = std::mem::take(&mut self.inputs.changes);
        changes.sort_unstable();
        changes.dedup();
        for (key, target) in changes.drain(..) {
            let deps = self.index.affected(key);
            let begin = self.index.dependencies.partition_point(|v| v.0 < key);
            for i in begin..begin + deps.len() {
                let idx = self.index.dependencies[i].1;
                if !self.spend(idx) {
                    break;
                }
                self.dependency(sim, idx, target);
            }
        }
        self.inputs.changes = changes;
        if self.index.sight.is_some() {
            for slot in self.inputs.dirty.iter() {
                if let Some((_, pose)) = sim.indexed_pose(slot as u32)
                    && let Some(r) = sim.watch_detector_radius(sim.entities.templates[slot])
                {
                    self.index.sensor_changed(
                        &mut self.inputs.cells,
                        &mut self.inputs.overflow,
                        &mut self.work,
                        pose.into(),
                        r,
                    );
                }
            }
            for idx in self.inputs.cells.iter() {
                for i in self.index.contacts(idx) {
                    self.inputs.dirty.set(i, true)
                }
            }
            self.inputs.cells = ScopedTags::default();
        }
        let dirty = std::mem::take(&mut self.inputs.dirty);
        for slot in dirty.iter() {
            self.wake_slot(sim, slot)
        }
        let mut keys = std::mem::take(&mut self.inputs.keys);
        keys.sort_unstable();
        keys.dedup();
        keys
    }

    pub(crate) fn recheck_sight(&mut self) {
        self.inputs.all_sight |= self.index.sight.is_some()
    }
}

fn observers(w: WatchDef, houses: u32) -> impl Iterator<Item = HouseId> {
    let first = w.house.map_or(0, u32::from);
    (first..w.house.map_or(houses, |_| first + 1)).map(HouseId)
}
