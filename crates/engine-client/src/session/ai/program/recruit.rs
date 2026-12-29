// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::Scope;
use engine_sim::UiQueueRef;
use std::collections::BTreeSet;

impl Mission {
    fn can_recruit(&self, def: &Team) -> bool {
        !self.started || (def.reinforce && !self.protected)
    }

    pub(super) fn release_allowed(
        &self,
        destination: &Team,
        p: &Policy,
        c: &Context<'_>,
        id: EntityId,
    ) -> bool {
        let donor = &p.library.teams[self.team];
        destination.recruiter
            && donor.transferable
            && !self.protected
            && donor.priority < destination.priority
            && self.cast.is_none()
            && !c.sim.exit_tethered(id)
            && c.sim.position(id).is_some()
            && c.sim.cast_sessions(id).is_empty()
            && c.sim.container_templates(id).next().is_none()
            && (c.sim.movement_status(id).is_none_or(|s| s.ready)
                || c.sim.holding_guard_post(c.house, id))
    }
}

impl Director {
    pub(super) fn recruit(&mut self, p: &Policy, c: &Context<'_>, w: &mut Work) {
        // Keep the full priority order once recruitment starts: a transfer can
        // open a slot in a previously complete lower-priority team.
        if !self.active.iter().any(|m| {
            m.can_recruit(&p.library.teams[m.team]) && m.slots.iter().any(|(_, id)| id.is_none())
        }) {
            return;
        }
        let mut taken: BTreeSet<_> = self.claims().chain(c.claimed.iter().copied()).collect();
        let mut priority: Vec<_> = (0..self.active.len()).collect();
        priority.sort_by_key(|&i| Reverse(p.library.teams[self.active[i].team].priority));
        for i in priority {
            let def = &p.library.teams[self.active[i].team];
            if !self.active[i].can_recruit(def) {
                continue;
            }
            for slot in 0..self.active[i].slots.len() {
                let (tag, current) = self.active[i].slots[slot];
                if current.is_some() {
                    continue;
                }
                let mut free = None;
                for &unit in c.own() {
                    if !w.spend() {
                        return;
                    }
                    if !unit.blueprint
                        && !taken.contains(&unit.id)
                        && c.has(unit, tag)
                        && !c.sim.exit_tethered(unit.id)
                        && c.sim
                            .visibility_access(c.house, unit.id, &mut w.0)
                            .is_ok_and(|a| a.controllable)
                    {
                        free = Some(unit.id);
                        break;
                    }
                }
                if free.is_none() && def.recruiter {
                    for donor in &mut self.active {
                        if !w.reserve(donor.slots.len()) {
                            return;
                        }
                        if let Some(index) = donor.slots.iter().position(|(_, id)| {
                            id.is_some_and(|id| {
                                donor.release_allowed(def, p, c, id)
                                    && c.sim.has_tag(ScopeTarget::Entity(id), tag)
                                    && c.sim
                                        .visibility_access(c.house, id, &mut w.0)
                                        .is_ok_and(|a| a.controllable)
                            })
                        }) {
                            free = donor.slots[index].1.take();
                            donor.started = false;
                            donor.progress = c.frame;
                            donor.dispatched = None;
                            break;
                        }
                    }
                }
                if let Some(id) = free {
                    self.active[i].slots[slot].1 = Some(id);
                    self.active[i].progress = c.frame;
                    taken.insert(id);
                }
            }
        }
    }

    pub(super) fn fill(&mut self, p: &Policy, c: &Context<'_>, w: &mut Work) -> Option<Command> {
        if !p.auto_produce {
            return None;
        }
        let key = mix_u64(c.frame ^ u64::from(c.house.0));
        let n = self.active.len();
        let start = if n == 0 || key % 100 < u64::from(p.earliest) {
            0
        } else {
            (key as usize) % n
        };
        for offset in 0..n {
            let i = (start + offset) % n;
            let m = &self.active[i];
            let def = &p.library.teams[m.team];
            if m.done || !m.can_recruit(def) {
                continue;
            }
            for (slot, &(tag, id)) in m.slots.iter().enumerate() {
                if !w.spend() {
                    return None;
                }
                if id.is_some() || m.orders.iter().any(|(s, _)| *s == slot) {
                    continue;
                }
                for &ability in p.library.products.get(&tag)? {
                    let product = c.rules.abilities[ability.0 as usize].produce_entity?;
                    if c.own()
                        .iter()
                        .any(|u| u.template == product && c.sim.exit_tethered(u.id))
                    {
                        continue;
                    }
                    for &u in c.own() {
                        if !w.spend() {
                            return None;
                        }
                        if u.blueprint
                            || !c.rules.templates()[u.template.0 as usize]
                                .abilities
                                .contains(&ability)
                        {
                            continue;
                        }
                        let manager = c.rules.abilities[ability.0 as usize].queue_manager?;
                        let lane = match c.rules.queue_managers[manager.0 as usize].scope {
                            Scope::House => UiQueueRef::House { manager },
                            Scope::Entity => UiQueueRef::Entity {
                                entity: u.id,
                                manager,
                            },
                            _ => continue,
                        };
                        if c.sim
                            .observe_production_bounded(c.house, lane, &mut w.0)
                            .is_ok_and(|q| q.orders.is_empty())
                            && c.sim
                                .observe_production_admission(c.house, u.id, ability, &mut w.0)
                                == Ok(true)
                        {
                            self.pending = Some((i, Some(slot)));
                            return Some(Command::RequestAbility {
                                house: c.house,
                                caster: u.id.into(),
                                ability,
                            });
                        }
                    }
                }
            }
        }
        None
    }
}
