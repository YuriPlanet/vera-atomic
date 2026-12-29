// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! One decision per observed ownership lease. Permanent captures and
//! released/recycled IDs never participate in these orders.
use super::*;
use engine_sim::{AbilityTarget, OwnerBinding, UiAbilityPhase};

#[derive(Default)]
pub(super) struct Assignments {
    tasks: BTreeMap<EntityId, Assignment>,
    pending: Option<EntityId>,
}

struct Assignment {
    source: EntityId,
    since: u64,
    fate: Fate,
    next: u64,
    target: Option<EntityId>,
    cast: Option<CastId>,
}

fn live(c: &Context<'_>, id: EntityId, source: EntityId, since: u64) -> bool {
    c.sim.owner(id) == Some(c.house)
        && c.sim.is_alive(id)
        && c.sim.owner_binding(id) == Some(OwnerBinding::Temporary { source, since })
}

impl ControlPolicy {
    fn decide(&self, c: &Context<'_>, id: EntityId, since: u64) -> Fate {
        let counter = |key| {
            c.sim
                .counter(ScopeTarget::House(c.house), key)
                .unwrap_or_default()
        };
        let index = if counter(self.funds) < self.low_funds {
            0
        } else if counter(self.supply) < counter(self.demand) {
            1
        } else if c.sim.health(id).is_some_and(|(hp, max)| {
            i128::from(hp) * 10000 < i128::from(max) * i128::from(self.low_health)
        }) {
            2
        } else {
            3
        };
        let mut roll = mix_u64(since ^ id.to_wire() ^ (u64::from(c.house.0) << 32)) % 100;
        for (weight, fate) in self.weights[index].iter().zip([
            Fate::Join,
            Fate::Process,
            Fate::Garrison,
            Fate::Hunt,
            Fate::Hold,
        ]) {
            if roll < u64::from(*weight) {
                return fate;
            }
            roll -= u64::from(*weight);
        }
        unreachable!("checked percentages")
    }
}

impl Assignments {
    pub(super) fn contains(&self, id: EntityId) -> bool {
        self.tasks.contains_key(&id)
    }
    pub(super) fn claims(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.tasks.keys().copied()
    }
    pub(super) fn clear(&mut self) {
        self.tasks.clear();
        self.pending = None;
    }

    pub(super) fn refresh(
        &mut self,
        missions: &mut [Mission],
        rule: &ControlPolicy,
        p: &Policy,
        c: &Context<'_>,
        w: &mut Work,
    ) {
        self.tasks
            .retain(|&id, task| live(c, id, task.source, task.since));
        // Charge the same observation budget even when nobody is under control.
        for m in missions.iter() {
            if !w.reserve(m.slots.len() + m.joined.len()) {
                return;
            }
        }
        let mut claims = None;
        for &unit in c.own() {
            if !w.spend() {
                return;
            }
            if unit.blueprint
                || self.tasks.contains_key(&unit.id)
                || c.claimed.contains(&unit.id)
                || !c.has(unit, rule.units)
            {
                continue;
            }
            let Some(OwnerBinding::Temporary { source, since }) = c.sim.owner_binding(unit.id)
            else {
                continue;
            };
            let claims = claims.get_or_insert_with(|| {
                missions
                    .iter()
                    .enumerate()
                    .flat_map(|(i, m)| m.members().map(move |id| (id, i)))
                    .collect::<BTreeMap<_, _>>()
            });
            if claims.contains_key(&unit.id) {
                continue;
            }
            let leader = claims.get(&source).copied();
            let mut fate = leader.map_or(Fate::Choose, |i| {
                p.library.teams[missions[i].team].on_control
            });
            if fate == Fate::Choose {
                fate = rule.decide(c, unit.id, since);
            }
            if fate == Fate::Join {
                if let Some(i) = leader
                    && !missions[i].protected
                    && !c.sim.exit_tethered(unit.id)
                    && c.sim
                        .visibility_access(c.house, unit.id, &mut w.0)
                        .is_ok_and(|v| v.controllable)
                {
                    missions[i].joined.push((unit.id, source, since));
                    missions[i].dispatched = None;
                    continue;
                }
                if w.0 == 0 {
                    return;
                }
                fate = Fate::Hunt;
            }
            self.tasks.insert(
                unit.id,
                Assignment {
                    source,
                    since,
                    fate,
                    next: c.frame,
                    target: None,
                    cast: None,
                },
            );
        }
    }

    pub(super) fn committed(&mut self, op: Option<OperationId>, rejected: bool) {
        if let Some(id) = self.pending.take()
            && let Some(task) = self.tasks.get_mut(&id)
        {
            if rejected {
                task.cast = None;
                task.fate = Fate::Hunt;
            } else if let Some(OperationId::Cast {
                caster: AbilityCaster::Entity(actor),
                cast,
            }) = op
                && actor == id
            {
                task.cast = Some(cast);
            }
        }
    }

    pub(super) fn plan(
        &mut self,
        rule: &ControlPolicy,
        p: &Policy,
        c: &Context<'_>,
        w: &mut Work,
    ) -> Option<Command> {
        let house = c.house;
        for (&id, task) in &mut self.tasks {
            if !w.spend() {
                return None;
            }
            if task.fate == Fate::Hold || task.next > c.frame && task.cast.is_none() {
                continue;
            }
            let Some(pos) = c.sim.position(id) else {
                continue;
            };
            if c.sim.exit_tethered(id) {
                continue;
            }
            let origin = pos.cell_floor();
            task.next = c.frame.saturating_add(p.retry);
            if matches!(task.fate, Fate::Process | Fate::Garrison) {
                let (ability, host) = if task.fate == Fate::Process {
                    rule.process
                } else {
                    rule.garrison
                };
                if let Some(cast) = task.cast {
                    if let Ok(view) = c.sim.observe_ability(house, id, ability)
                        && view.cast == Some(cast)
                    {
                        if view.phase != UiAbilityPhase::WaitingTarget {
                            continue;
                        }
                        let target = task.target?;
                        if c.sim.owner(target) == Some(house) {
                            self.pending = Some(id);
                            task.cast = None;
                            return Some(Command::SelectAbilityTarget {
                                house,
                                caster: id.into(),
                                cast,
                                stage: view.stage?,
                                attempt: view.attempt?,
                                target: AbilityTarget::Entity(target),
                            });
                        }
                    }
                    task.cast = None;
                }
                if c.sim.movement_status(id).is_some_and(|v| !v.ready)
                    || !c.sim.cast_sessions(id).is_empty()
                {
                    continue;
                }
                let mut best = None;
                for &u in c.own() {
                    if !w.spend() {
                        return None;
                    }
                    if !u.blueprint
                        && c.has(u, host)
                        && let Some(cmd) = execute::dispatch(c, w, &[id], ability, Some(u.id))
                    {
                        let cell = c.sim.position(u.id)?.cell_floor();
                        let dx = i64::from(cell.x) - i64::from(origin.x);
                        let dy = i64::from(cell.y) - i64::from(origin.y);
                        let key = (dx * dx + dy * dy, u.id);
                        if best.as_ref().is_none_or(|(other, _)| key < *other) {
                            best = Some((key, cmd));
                        }
                    }
                }
                if w.0 == 0 {
                    return None;
                }
                if let Some(((_, host), cmd)) = best {
                    task.target = Some(host);
                    self.pending = Some(id);
                    return Some(cmd);
                }
                task.fate = Fate::Hunt;
            }
            if let Some(target) =
                Target::Tag(rule.hunt).find(p, c, w, id, Distance::Near, target::Side::Hostile)
                && c.sim
                    .preview_order_weapon(house, id, AbilityTarget::Entity(target.id), false)
                    .is_some()
            {
                return Some(Command::Attack {
                    house,
                    entities: vec![id],
                    target: target.id,
                });
            }
            if c.sim.movement_status(id).is_some_and(|s| s.ready)
                && let execute::Search::Found(dest) = execute::search_cell(p, c, w, origin, None)
            {
                return Some(tactics::team_move(house, vec![id], dest, true, None));
            }
        }
        None
    }
}

impl Mission {
    pub(super) fn release_links(&mut self, c: &Context<'_>) {
        self.joined
            .retain(|&(id, source, since)| live(c, id, source, since));
    }
}
