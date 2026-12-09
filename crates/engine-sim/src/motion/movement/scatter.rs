// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded displacement of idle blockers using the ordinary yield transaction.
use super::*;
use engine_map::SurfaceNode;
use engine_schema::{ActorSelector, Effect, EffectId, ValueInput};

enum EffectScan<'a> {
    Operations(std::slice::Iter<'a, Effect>),
    References(std::slice::Iter<'a, EffectId>),
}

impl EffectScan<'_> {
    fn next(&mut self) -> Option<Effect> {
        match self {
            Self::Operations(operations) => operations.next().copied(),
            Self::References(references) => references.next().copied().map(Effect::Ref),
        }
    }
}

#[cfg(test)]
#[path = "scatter_tests.rs"]
mod tests;

impl Sim {
    /// Charge authored passage checks to the same frame budget as yielding.
    pub(super) fn scatter_passage_open(
        &mut self,
        actor: SlotHandle,
        from: SurfaceNode,
        node: SurfaceNode,
    ) -> bool {
        if !self.path_cross_playable(actor, from, node) {
            return false;
        }
        let available = super::yielding::MAX_YIELD_WORK.saturating_sub(
            self.movement.work.yield_modifier_checks + self.movement.work.yield_candidate_checks,
        );
        let mut remaining = available;
        let result = self.passage_cross_blocked(actor, from, node, &mut remaining);
        self.movement.work.yield_modifier_checks += available - remaining;
        if result.is_err() {
            self.movement.work.yield_modifier_budget_exhausted = true;
        }
        result == Ok(false)
    }

    /// Predict a direct hit only when its damage path has no active hooks or
    /// non-unit scaling and no other contact subscription can change the hit.
    fn simple_contact_damage_is_lethal(
        &self,
        mover: SlotHandle,
        target: SlotHandle,
        amount: i64,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        use crate::damage::Phase;
        use crate::events::Bucket;
        let Some(&health) = self.entities.health.get(target.slot) else {
            return Ok(false);
        };
        let template = self.entities.templates[target.slot as usize];
        if amount < health
            || amount <= 0
            || self.entities.statuses.count(target) != 0
            || !self.rules.elevation_model.damage_by_delta.is_empty()
            || [Phase::PreArmor, Phase::PreTake, Phase::PreFatal]
                .into_iter()
                .any(|phase| self.event_rules.listens(Bucket::Damage(phase), template))
        {
            return Ok(false);
        }
        let firepower = self.combined_modifier_bounded(
            mover,
            engine_schema::ModifierKind::WeaponDamage,
            budget,
        )?;
        let resistance = self.combined_modifier_bounded(
            target,
            engine_schema::ModifierKind::DamageTaken,
            budget,
        )?;
        Ok(firepower == 1_i64 << 32 && resistance == 1_i64 << 32)
    }

    pub(super) fn scatter_chain(
        &mut self,
        requester: SlotHandle,
        blocked: SurfaceNode,
        forbidden: &[CellCoord],
        direction: Option<(i64, i64)>,
    ) -> bool {
        if self.rules.pathfinding.scatter_chain_depth == 0 || blocked.surface.0 != 0 {
            return false;
        }
        let mut pending = Vec::new();
        let mut visited = BitSet::default();
        let mut roots = self.actual_ground_occupants_node(blocked);
        roots.sort_unstable();
        for entity in roots.into_iter().flatten() {
            if self.yield_actor_eligible(requester, entity, blocked, false) {
                visited.set(entity.slot as usize, true);
                pending.push((entity, blocked, 0_u8));
            }
        }
        let mut cursor = 0;
        while cursor < pending.len() {
            let (actor, from, depth) = pending[cursor];
            cursor += 1;
            if depth >= self.rules.pathfinding.scatter_chain_depth {
                continue;
            }
            let Some(locomotor) = self
                .effective_ground_locomotor(actor)
                .ok()
                .flatten()
                .map(|id| self.rules.locomotors[id.0 as usize].clone())
            else {
                continue;
            };
            if !is_ground_mode(locomotor.mode) || locomotor.speed.unwrap_or(0) <= 0 {
                continue;
            }
            let Some(map) = self.map.as_ref().cloned() else {
                return false;
            };
            for (dx, dy) in crate::search::NEIGHBORS {
                if self.movement.work.yield_candidate_checks
                    + self.movement.work.yield_modifier_checks
                    >= super::yielding::MAX_YIELD_WORK
                {
                    self.movement.work.yield_modifier_budget_exhausted = true;
                    return false;
                }
                self.movement.work.yield_candidate_checks += 1;
                let Some((x, y)) = from.cell.x.checked_add(dx).zip(from.cell.y.checked_add(dy))
                else {
                    continue;
                };
                let to = SurfaceNode {
                    cell: CellCoord { x, y },
                    ..from
                };
                if forbidden.binary_search(&to.cell).is_ok()
                    || self.movement.occupancy.is_footprint(to.cell)
                    || !self.yield_step_open(&map, actor, from, to, &locomotor, true)
                {
                    continue;
                }
                let mut occupants = self.actual_ground_occupants_node(to);
                occupants.sort_unstable();
                for other in occupants.into_iter().flatten() {
                    if visited.contains(other.slot as usize)
                        || !self.yield_actor_eligible(requester, other, to, false)
                    {
                        continue;
                    }
                    visited.set(other.slot as usize, true);
                    if self.try_yield_actor(requester, other, to, forbidden, direction, None, false)
                    {
                        return true;
                    }
                    pending.push((other, to, depth + 1));
                }
            }
        }
        false
    }

    /// Inspect matching contact subscriptions without executing their effects.
    /// Removal, nonzero impulses and provably lethal direct damage qualify.
    fn contact_threatens_displacement(
        &self,
        mover: SlotHandle,
        target: SlotHandle,
        cell: CellCoord,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        if !self
            .prospective_contact_allowed(mover, target, budget)
            .map_err(|_| ())?
        {
            return Ok(false);
        }
        let template = self.entities.templates[mover.slot as usize];
        let single_contact_rule = self
            .event_rules
            .contact_rule_indices(template)
            .take(2)
            .count()
            == 1;
        let event = self.contact_event(mover, target, cell);
        for index in self.event_rules.contact_rule_indices(template) {
            *budget = budget.checked_sub(1).ok_or(())?;
            let rule = &self.rules.rules()[index];
            let mut matches = true;
            for &condition in &rule.conditions {
                if !self.target_condition(event, condition, budget)? {
                    matches = false;
                    break;
                }
            }
            if !matches {
                continue;
            }
            let mut pending = vec![EffectScan::Operations(rule.effects.iter())];
            while let Some(frame) = pending.last_mut() {
                let Some(effect) = frame.next() else {
                    pending.pop();
                    continue;
                };
                *budget = budget.checked_sub(1).ok_or(())?;
                match effect {
                    Effect::DestroyEntity(ActorSelector::Target) => return Ok(true),
                    Effect::ApplyImpulse {
                        actor: ActorSelector::Target,
                        vector,
                        radial,
                        ..
                    } if vector != (0, 0, 0) || radial != 0 => return Ok(true),
                    Effect::DealDamage(
                        ActorSelector::Target,
                        ValueInput::Integer(amount),
                        None,
                        None,
                    ) if single_contact_rule
                        && rule.effects.len() == 1
                        && rule.effects.first() == Some(&effect)
                        && self
                            .simple_contact_damage_is_lethal(mover, target, amount, budget)? =>
                    {
                        return Ok(true);
                    }
                    Effect::Ref(id) => {
                        let Some(definition) = self.rules.effects.get(id.0 as usize) else {
                            continue;
                        };
                        pending.push(EffectScan::References(definition.set.iter()));
                        pending.push(EffectScan::References(definition.sequence.iter()));
                        pending.push(EffectScan::Operations(definition.op.as_slice().iter()));
                    }
                    _ => {}
                }
            }
        }
        Ok(false)
    }

    /// Ask an idle prospective-contact target to leave before the next edge.
    pub(super) fn pre_scatter_contacts(&mut self, budget: &mut usize) {
        if !self.rules.pathfinding.pre_scatter_on_contact
            || self.rules.pathfinding.passage_rules.is_empty()
        {
            return;
        }
        for word in 0..self.movement.active.0.len() {
            let mut active = self.movement.active.0[word];
            while active != 0 {
                let i = word * 64 + active.trailing_zeros() as usize;
                active &= active - 1;
                let Some(left) = budget.checked_sub(1) else {
                    return;
                };
                *budget = left;
                let mover = SlotHandle {
                    slot: i as u32,
                    generation: self.entities.generations[i],
                };
                let Some(unit) = self.movement.units.get(mover.slot) else {
                    continue;
                };
                let Some(step) = unit.path.front_step() else {
                    continue;
                };
                let Some(placement) = self.movement.anchors[i].as_ref().and_then(|a| a.placement)
                else {
                    continue;
                };
                if unit.retreat()
                    || unit.combat_paused()
                    || unit.surface_paused()
                    || unit.arc().is_some()
                    || step.via_link
                    || placement.surface.0 != 0
                    || step.node.surface != placement.surface
                {
                    continue;
                }
                let position = self.entities.positions[i];
                let mut next = None;
                straight::trace(
                    position,
                    straight::center(step.node.cell),
                    &mut 1,
                    |_, to| {
                        next = Some(to);
                        false
                    },
                );
                let Some(cell) = next else { continue };
                let blocked = SurfaceNode {
                    cell,
                    ..placement.node()
                };
                if !self.contact_step_valid(mover, placement, blocked, false) {
                    continue;
                }
                let targets = match self.contact_candidates_node(mover, blocked, budget) {
                    Ok(Some(targets)) => targets,
                    Ok(None) => continue,
                    Err(()) => return,
                };
                if targets
                    .iter()
                    .any(|&target| self.has_attempted_contact_node(mover, blocked, target))
                {
                    continue;
                }
                let mut forbidden = [position.cell_floor(), cell];
                forbidden.sort_unstable();
                let direction = Some((
                    i64::from(cell.x) - i64::from(position.cell_floor().x),
                    i64::from(cell.y) - i64::from(position.cell_floor().y),
                ));
                for &target in targets.iter() {
                    if !self.yield_actor_eligible(mover, target, blocked, true) {
                        continue;
                    }
                    match self.contact_threatens_displacement(mover, target, cell, budget) {
                        Ok(true) => {
                            self.try_yield_actor(
                                mover, target, blocked, &forbidden, direction, None, true,
                            );
                        }
                        Ok(false) => {}
                        Err(()) => return,
                    }
                }
            }
        }
    }

    pub(super) fn pre_scatter_contact_pending(
        &self,
        mover: SlotHandle,
        node: SurfaceNode,
        budget: &mut usize,
    ) -> bool {
        if !self.rules.pathfinding.pre_scatter_on_contact {
            return false;
        }
        for target in self
            .actual_ground_occupants_node(node)
            .into_iter()
            .flatten()
        {
            if !self.movement.units.get(target.slot).is_some_and(|unit| {
                unit.orders
                    .front()
                    .is_some_and(|order| order.kind == OrderKind::YieldPending)
            }) {
                continue;
            }
            match self.contact_threatens_displacement(mover, target, node.cell, budget) {
                Ok(true) => return true,
                Ok(false) => {}
                Err(()) => {
                    *budget = 0;
                    return false;
                }
            }
        }
        false
    }
}
