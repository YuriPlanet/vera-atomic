// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded displacement of idle blockers using the ordinary yield transaction.
use super::yielding::can_yield;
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
    fn yield_predecessor(&self, entity: SlotHandle) -> YieldPredecessor {
        let unit = self
            .movement
            .units
            .get(entity.slot)
            .expect("dispatched yield");
        YieldPredecessor {
            entity,
            revision: unit.order_revision,
            position: self.entities.positions[entity.slot as usize],
            facing: self.movement.anchors[entity.slot as usize]
                .as_ref()
                .map_or(0, |anchor| anchor.facing),
            speed_fraction: unit.speed_fraction,
            stalled: 0,
        }
    }
    fn install_waiting_yield(&mut self, entity: SlotHandle, destination: SurfaceNode) {
        if self.movement.units.get(entity.slot).is_none() {
            self.movement.units.insert(entity.slot, Unit::default());
        }
        let unit = self.movement.units.get_mut(entity.slot).unwrap();
        debug_assert!(can_yield(unit));
        unit.orders.push_back(Order {
            points: vec![destination.cell],
            threat_avoidance: None,
            surface: Some(destination.surface),
            kind: OrderKind::YieldWaiting,
            index: 0,
            forward_yield_used: false,
            near_yielded: Vec::new(),
        });
    }

    /// Advance previously dispatched chains only after their destination lease
    /// is actually available. Waiting units keep their source lease throughout.
    pub(super) fn advance_waiting_yields(&mut self) {
        let waits = std::mem::take(&mut self.movement.waiting_yields);
        let mut remaining = Vec::with_capacity(waits.len());
        for mut wait in waits {
            if self.movement.work.yield_candidate_checks + self.movement.work.yield_modifier_checks
                >= super::yielding::MAX_YIELD_WORK
            {
                self.movement.work.yield_modifier_budget_exhausted = true;
                remaining.push(wait);
                continue;
            }
            self.movement.work.yield_candidate_checks += 1;
            let waiting = self.is_alive_slot(wait.entity)
                && self
                    .movement
                    .units
                    .get(wait.entity.slot)
                    .is_some_and(|unit| {
                        unit.orders
                            .front()
                            .is_some_and(|order| order.kind == OrderKind::YieldWaiting)
                    });
            if !waiting {
                continue;
            }
            let requester_valid = self.is_alive_slot(wait.requester)
                && self.movement.active.contains(wait.requester.slot as usize)
                && self.movement.anchors[wait.requester.slot as usize]
                    .as_ref()
                    .and_then(|anchor| anchor.placement)
                    .map(CellLease::node)
                    == Some(wait.requester_source)
                && self
                    .movement
                    .units
                    .get(wait.requester.slot)
                    .is_some_and(|unit| {
                        if unit.order_revision != wait.requester_revision || unit.retreat() {
                            return false;
                        }
                        if unit.arrivals != wait.requester_arrivals
                            || unit.cycles != wait.requester_cycles
                            || !unit.orders.front().is_some_and(|order| {
                                order.kind == wait.requester_kind
                                    && order.index == wait.requester_index
                                    && order.points.get(order.index) == Some(&wait.requester_goal)
                            })
                        {
                            return false;
                        }
                        if unit.request.is_some() {
                            return true;
                        }
                        let Some(step) = unit.path.front_step() else {
                            return false;
                        };
                        if step.via_link {
                            return step.node == wait.requester_to;
                        }
                        if step.node.surface != wait.requester_to.surface {
                            return false;
                        }
                        let mut next = None;
                        straight::trace(
                            self.entities.positions[wait.requester.slot as usize],
                            straight::center(step.node.cell),
                            &mut 1,
                            |_, to| {
                                next = Some(to);
                                false
                            },
                        );
                        next == Some(wait.requester_to.cell)
                    });
            let source_valid = self.movement.anchors[wait.entity.slot as usize]
                .as_ref()
                .and_then(|anchor| anchor.placement)
                .map(CellLease::node)
                == Some(wait.source);
            if !requester_valid || !source_valid {
                self.movement.cancel_pending_yield(wait.entity);
                continue;
            }
            if self
                .movement
                .units
                .get(wait.requester.slot)
                .is_some_and(|unit| unit.request.is_some())
            {
                remaining.push(wait);
                continue;
            }
            let access = self.ground_access(wait.entity);
            if self
                .movement
                .select_lease_node(wait.destination, access, Some(wait.entity), None)
                .is_none()
            {
                let occupants = self.actual_ground_occupants_node(wait.destination);
                let mut snapshot = self.movement.cell_snapshot_node(wait.destination);
                let mut progressing = true;
                for occupant in occupants.into_iter().flatten() {
                    let Some(predecessor) = wait
                        .predecessors
                        .iter_mut()
                        .flatten()
                        .find(|predecessor| predecessor.entity == occupant)
                    else {
                        continue;
                    };
                    let Some(unit) = self.movement.units.get(occupant.slot) else {
                        progressing = false;
                        break;
                    };
                    let kind = unit.orders.front().map(|order| order.kind);
                    let following = kind == Some(OrderKind::YieldWaiting);
                    if unit.order_revision != predecessor.revision
                        || !(following
                            || (self.movement.active.contains(occupant.slot as usize)
                                && matches!(
                                    kind,
                                    Some(OrderKind::YieldPending | OrderKind::Yielding)
                                )))
                    {
                        progressing = false;
                        break;
                    }
                    if !following {
                        let position = self.entities.positions[occupant.slot as usize];
                        let facing = self.movement.anchors[occupant.slot as usize]
                            .as_ref()
                            .map_or(0, |anchor| anchor.facing);
                        if position == predecessor.position
                            && facing == predecessor.facing
                            && unit.speed_fraction == predecessor.speed_fraction
                        {
                            predecessor.stalled = predecessor.stalled.saturating_add(1);
                        } else {
                            predecessor.stalled = 0;
                        }
                        predecessor.position = position;
                        predecessor.facing = facing;
                        predecessor.speed_fraction = unit.speed_fraction;
                        if predecessor.stalled >= RETRY_LIMIT {
                            progressing = false;
                            break;
                        }
                    }
                    snapshot.exclude(occupant);
                }
                if progressing && snapshot.select(access, None).is_some() {
                    remaining.push(wait);
                } else {
                    self.movement.cancel_pending_yield(wait.entity);
                }
                continue;
            }
            self.movement.cancel_pending_yield(wait.entity);
            let awarded = self.try_yield_actor_to(
                wait.requester,
                wait.entity,
                wait.source,
                &[],
                None,
                None,
                false,
                Some(wait.destination),
            );
            if !awarded && self.movement.work.yield_modifier_budget_exhausted {
                self.install_waiting_yield(wait.entity, wait.destination);
                remaining.push(wait);
            }
        }
        self.movement.waiting_yields = remaining;
    }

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
        excluded: &[SlotHandle],
    ) -> bool {
        if self.rules.pathfinding.scatter_chain_depth == 0 {
            return false;
        }
        let mut pending = Vec::new();
        let mut visited = BitSet::default();
        let mut roots = self.actual_ground_occupants_node(blocked);
        roots.sort_unstable();
        for entity in roots.into_iter().flatten() {
            if !excluded.contains(&entity)
                && self.yield_actor_eligible(requester, entity, blocked, false)
            {
                visited.set(entity.slot as usize, true);
                pending.push((entity, blocked, 0_u8, None));
            }
        }
        let mut cursor = 0;
        while cursor < pending.len() {
            let index = cursor;
            let (actor, from, depth, _) = pending[cursor];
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
            if !is_ground_mode(locomotor.mode) || locomotor.speed_per_tick.unwrap_or(0) <= 0 {
                continue;
            }
            let Some(map) = self.map.as_ref().cloned() else {
                return false;
            };
            for to in super::yielding::yield_neighbors(&map, from, crate::search::NEIGHBORS) {
                if self.movement.work.yield_candidate_checks
                    + self.movement.work.yield_modifier_checks
                    >= super::yielding::MAX_YIELD_WORK
                {
                    self.movement.work.yield_modifier_budget_exhausted = true;
                    return false;
                }
                self.movement.work.yield_candidate_checks += 1;
                if forbidden.binary_search(&to.cell).is_ok()
                    || self.movement.occupancy.is_footprint_node(to)
                    || !self.yield_step_open(&map, actor, from, to, &locomotor, true)
                    || !self.scatter_passage_open(actor, from, to)
                {
                    continue;
                }
                let mut occupants = self.actual_ground_occupants_node(to);
                occupants.sort_unstable();
                let access = self.ground_access(actor);
                let mut snapshot = self.movement.cell_snapshot_node(to);
                if snapshot.select(access, None).is_some() {
                    continue;
                }
                let mut required = [None; 5];
                let mut count = 0;
                for other in occupants.into_iter().flatten() {
                    if visited.contains(other.slot as usize)
                        || !self.yield_actor_eligible(requester, other, to, false)
                    {
                        continue;
                    }
                    snapshot.exclude(other);
                    required[count] = Some(other);
                    count += 1;
                    if snapshot.select(access, None).is_some() {
                        break;
                    }
                }
                if snapshot.select(access, None).is_none()
                    || (count > 1 && !self.rules.pathfinding.scatter_all_subcells)
                {
                    continue;
                }
                let single_slot = count == 1;
                if single_slot {
                    // Any individually removable occupant is a candidate. A
                    // legal slot does not imply that its owner can move.
                    for other in occupants.into_iter().flatten() {
                        if required.contains(&Some(other))
                            || visited.contains(other.slot as usize)
                            || !self.yield_actor_eligible(requester, other, to, false)
                        {
                            continue;
                        }
                        let mut alternative = self.movement.cell_snapshot_node(to);
                        alternative.exclude(other);
                        if alternative.select(access, None).is_some() {
                            required[count] = Some(other);
                            count += 1;
                        }
                    }
                }
                for other in occupants.into_iter().flatten() {
                    if !required.contains(&Some(other)) {
                        continue;
                    }
                    visited.set(other.slot as usize, true);
                    let other_previous = self.movement.units.get(other.slot).cloned();
                    if self.try_yield_actor(requester, other, to, forbidden, direction, None, false)
                    {
                        let mut predecessors = [None; 5];
                        let mut previous: [Option<Unit>; 5] = std::array::from_fn(|_| None);
                        predecessors[0] = Some(self.yield_predecessor(other));
                        previous[0] = other_previous;
                        if !single_slot {
                            let mut count = 1;
                            for companion in required
                                .into_iter()
                                .flatten()
                                .filter(|&candidate| candidate != other)
                            {
                                let was_previous = self.movement.units.get(companion.slot).cloned();
                                if !self.try_yield_actor(
                                    requester, companion, to, forbidden, direction, None, false,
                                ) {
                                    // No unit has moved yet: roll back the entire
                                    // unstarted group if any member has no exit.
                                    for (predecessor, previous) in
                                        predecessors.into_iter().zip(previous)
                                    {
                                        let Some(predecessor) = predecessor else {
                                            continue;
                                        };
                                        if self.movement.cancel_pending_yield(predecessor.entity) {
                                            self.movement.work.yields_awarded -= 1;
                                            if let Some(unit) = previous {
                                                *self
                                                    .movement
                                                    .units
                                                    .get_mut(predecessor.entity.slot)
                                                    .unwrap() = unit;
                                            } else {
                                                self.movement.units.remove(predecessor.entity.slot);
                                            }
                                        }
                                    }
                                    return false;
                                }
                                predecessors[count] = Some(self.yield_predecessor(companion));
                                previous[count] = was_previous;
                                count += 1;
                            }
                        }
                        let Some(requester_source) = self.movement.anchors[requester.slot as usize]
                            .as_ref()
                            .and_then(|anchor| anchor.placement)
                            .map(CellLease::node)
                        else {
                            return true;
                        };
                        let Some(requester_unit) = self.movement.units.get(requester.slot) else {
                            return true;
                        };
                        let Some(requester_order) = requester_unit.orders.front() else {
                            return true;
                        };
                        let Some(&requester_goal) =
                            requester_order.points.get(requester_order.index)
                        else {
                            return true;
                        };
                        let (
                            requester_revision,
                            requester_kind,
                            requester_index,
                            requester_arrivals,
                            requester_cycles,
                        ) = (
                            requester_unit.order_revision,
                            requester_order.kind,
                            requester_order.index,
                            requester_unit.arrivals,
                            requester_unit.cycles,
                        );
                        let requester_to = requester_unit
                            .path
                            .front_step()
                            .filter(|step| step.via_link)
                            .map(|step| step.node)
                            .or_else(|| {
                                direction.and_then(|(dx, dy)| {
                                    Some(SurfaceNode {
                                        cell: CellCoord {
                                            x: requester_source
                                                .cell
                                                .x
                                                .checked_add(i32::try_from(dx).ok()?)?,
                                            y: requester_source
                                                .cell
                                                .y
                                                .checked_add(i32::try_from(dy).ok()?)?,
                                        },
                                        ..requester_source
                                    })
                                })
                            })
                            .unwrap_or(blocked);
                        let mut child = to;
                        let mut parent = Some(index);
                        while let Some(next) = parent {
                            let (entity, source, _, previous) = pending[next];
                            self.install_waiting_yield(entity, child);
                            self.movement.waiting_yields.push(WaitingYield {
                                entity,
                                requester,
                                source,
                                destination: child,
                                requester_source,
                                requester_revision,
                                requester_kind,
                                requester_goal,
                                requester_index,
                                requester_arrivals,
                                requester_cycles,
                                requester_to,
                                predecessors,
                            });
                            child = source;
                            predecessors = [None; 5];
                            predecessors[0] = Some(self.yield_predecessor(entity));
                            parent = previous;
                        }
                        return true;
                    }
                    // A grouped edge must be dispatched as a unit. Do not
                    // pretend a single deeper branch clears the whole group.
                    if single_slot {
                        pending.push((other, to, depth + 1, Some(index)));
                    }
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
            use crate::effects::{ResolvedEffect, resolve_event};
            let mut pending = vec![EffectScan::Operations(rule.effects.iter())];
            let mut leaves = 0;
            let mut damage = None;
            while let Some(frame) = pending.last_mut() {
                let Some(effect) = frame.next() else {
                    pending.pop();
                    continue;
                };
                let effect = match resolve_event(&self.rules, effect, budget)? {
                    ResolvedEffect::Leaf(op) => op,
                    ResolvedEffect::Set(id) => {
                        pending.push(EffectScan::References(
                            self.rules.effects[id.0 as usize].set.iter(),
                        ));
                        continue;
                    }
                    ResolvedEffect::Sequence(id) => {
                        pending.push(EffectScan::References(
                            self.rules.effects[id.0 as usize].sequence.iter(),
                        ));
                        continue;
                    }
                };
                *budget = budget.checked_sub(1).ok_or(())?;
                leaves += 1;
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
                    ) => damage = Some(amount),
                    _ => {}
                }
            }
            // Only an isolated leaf has no sibling writes that could change the prediction.
            if single_contact_rule
                && leaves == 1
                && let Some(amount) = damage
            {
                return self.simple_contact_damage_is_lethal(mover, target, amount, budget);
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
                    || (step.via_link && !self.walks_link(placement.node(), step.node))
                    || (!step.via_link && step.node.surface != placement.surface)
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
                let blocked = SurfaceNode { cell, ..step.node };
                if !self.contact_step_valid(mover, placement, blocked, step.via_link) {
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
