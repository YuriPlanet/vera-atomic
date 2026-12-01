// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::{ModifierKind, TileEffectId, WarheadId};

/// The variant order is the canonical write order within one target.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Field {
    Tag(TagId),
    Counter(CounterId),
    Signal(EventId),
    Damage(Option<WarheadId>),
    TileEffect(TileEffectId),
    PreventDeath,
    Destroy,
    Modifier(ModifierKind, SlotHandle),
}

#[derive(Clone, Copy)]
enum Write {
    Tag(TagId, bool),
    Counter(CounterId, CounterWrite),
    Signal(EventId, TimerWrite),
    Damage(Option<WarheadId>, i128),
    TileEffect(TileEffectId),
    PreventDeath,
    Destroy,
    Modifier(ModifierKind, SlotHandle, ModifierWrite),
}

#[derive(Clone, Copy)]
struct CounterWrite {
    amount: i128,
    intercept: bool,
}

#[derive(Clone, Copy, Default)]
struct TimerWrite {
    reset: Option<u64>,
    extend: u64,
    cancel: bool,
}

impl TimerWrite {
    fn reset(delay: i64) -> Self {
        Self {
            reset: Some(delay as u64),
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ModifierWrite {
    Remove,
    Set(i64),
}

impl Write {
    fn field(self) -> Field {
        match self {
            Self::Tag(id, _) => Field::Tag(id),
            Self::Counter(id, _) => Field::Counter(id),
            Self::Signal(id, _) => Field::Signal(id),
            Self::Damage(id, _) => Field::Damage(id),
            Self::TileEffect(id) => Field::TileEffect(id),
            Self::PreventDeath => Field::PreventDeath,
            Self::Destroy => Field::Destroy,
            Self::Modifier(kind, source, _) => Field::Modifier(kind, source),
        }
    }

    fn merge(&mut self, other: Self) {
        match (self, other) {
            (Self::Tag(_, a), Self::Tag(_, b)) => *a &= b,
            (Self::Counter(_, a), Self::Counter(_, b)) => {
                a.amount += b.amount;
                a.intercept |= b.intercept;
            }
            (Self::Signal(_, a), Self::Signal(_, b)) => {
                a.reset = match (a.reset, b.reset) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
                a.extend = a.extend.saturating_add(b.extend);
                a.cancel |= b.cancel;
            }
            (Self::Damage(_, a), Self::Damage(_, b)) => *a += b,
            (Self::Modifier(_, _, a), Self::Modifier(_, _, b)) => *a = (*a).min(b),
            (Self::TileEffect(_) | Self::PreventDeath | Self::Destroy, _) => {}
            _ => unreachable!("writes are grouped by field"),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PendingWrite {
    target: SlotTarget,
    op: Write,
    rule: EventId,
}

#[derive(Default)]
pub(crate) struct BucketWrites {
    pub(super) leaves: Vec<(EventId, Effect)>,
    expanded: Vec<(EventId, Effect, Event)>,
    pub(super) pending: Vec<PendingWrite>,
}

fn spend_effect_work(budget: &mut usize, count: usize, rule: EventId) -> BucketResult {
    if count > *budget {
        *budget = 0;
        Err((rule, DiagnosticKind::EffectWorkLimit))
    } else {
        *budget -= count;
        Ok(())
    }
}

impl BucketWrites {
    pub(super) fn clear(&mut self) {
        self.leaves.clear();
        self.expanded.clear();
        self.pending.clear();
    }
}

/// Check an entire write set before any of its derived work is committed.
pub(crate) fn derived_limit(
    depth: u8,
    chain: usize,
    frame: usize,
    count: usize,
) -> Result<(), DiagnosticKind> {
    if count == 0 {
        Ok(())
    } else if depth >= MAX_EVENT_DEPTH {
        Err(DiagnosticKind::DepthLimit)
    } else if count > MAX_DERIVED_EVENTS.saturating_sub(chain) {
        Err(DiagnosticKind::EventLimit)
    } else if count > MAX_FRAME_DERIVED_EVENTS.saturating_sub(frame) {
        Err(DiagnosticKind::FrameEventLimit)
    } else {
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub(super) struct DerivedBudget {
    depth: u8,
    chain: usize,
    frame: usize,
    pub(super) reserved: usize,
}

impl DerivedBudget {
    pub(super) fn new(depth: u8, chain: usize, frame: usize) -> Self {
        Self {
            depth,
            chain,
            frame,
            reserved: 0,
        }
    }

    pub(super) fn reserve(&mut self, rule: EventId) -> BucketResult {
        derived_limit(
            self.depth,
            self.chain.saturating_add(self.reserved),
            self.frame.saturating_add(self.reserved),
            1,
        )
        .map_err(|kind| (rule, kind))?;
        self.reserved += 1;
        Ok(())
    }
}

impl Sim {
    pub(super) fn collect_leaves(
        &self,
        event: Event,
        writes: &mut BucketWrites,
        budget: &mut WriteBudget,
    ) -> BucketResult {
        // A Set is a single stage, so flatten its named children before area
        // ordering and before collecting any writes from the shared pre-state.
        if writes
            .leaves
            .iter()
            .any(|(_, op)| matches!(op, Effect::Ref(_)))
        {
            let roots = std::mem::take(&mut writes.leaves);
            for (rule, root) in roots {
                let mut stack = vec![(root, 0usize)];
                while let Some((op, depth)) = stack.pop() {
                    let Effect::Ref(id) = op else {
                        writes.leaves.push((rule, op));
                        continue;
                    };
                    if depth >= effects::MAX_REFERENCE_NODES {
                        return Err((rule, DiagnosticKind::EffectWorkLimit));
                    }
                    spend_effect_work(&mut budget.effects, 1, rule)?;
                    let def = &self.rules.effects[id.0 as usize];
                    if let Some(op) = def.op {
                        stack.push((op, depth + 1));
                    } else {
                        spend_effect_work(&mut budget.effects, def.set.len(), rule)?;
                        stack.extend(
                            def.set
                                .iter()
                                .rev()
                                .map(|&child| (Effect::Ref(child), depth + 1)),
                        );
                    }
                }
            }
        }
        // Area queries consume shared frame work. Their order must not follow
        // event IDs, which change when a rule section is renamed. Ordinary
        // leaves run afterwards and retain the existing independent budgets.
        let has_area = writes
            .leaves
            .iter()
            .any(|(_, op)| matches!(op, Effect::SearchArea(..)));
        if has_area {
            writes.leaves.sort_unstable_by_key(|(_, op)| match *op {
                Effect::SearchArea(actor, area, child) => {
                    let actor = match actor {
                        ActorSelector::Self_ => 0,
                        ActorSelector::Source => 1,
                        ActorSelector::Target => 2,
                        _ => unreachable!("invalid area selector rejected at initialization"),
                    };
                    (0, actor, area.0, child.0)
                }
                _ => (1, 0, 0, 0),
            });
        }
        // Complete all area and Set expansion before charging leaf budgets.
        // An unsuccessful query discards this entire buffer and consumes no
        // splash or placement work regardless of child declaration order.
        if has_area {
            for &(rule, effect) in &writes.leaves {
                let mut stack = Vec::new();
                let mut next = Some((event, effect, 0usize));
                while let Some((event, effect, depth)) = next.take().or_else(|| stack.pop()) {
                    match effect {
                        Effect::SearchArea(actor, id, child) => {
                            if depth >= effects::MAX_REFERENCE_NODES {
                                return Err((rule, DiagnosticKind::EffectWorkLimit));
                            }
                            let Some(SlotTarget::Entity(origin)) = self.actor_target(event, actor)
                            else {
                                continue;
                            };
                            let area = self.rules.search_areas[id.0 as usize];
                            let targets = self
                                .search_area_targets(origin, event, area, &mut budget.area)
                                .map_err(|()| (rule, DiagnosticKind::AreaWorkLimit))?;
                            spend_effect_work(&mut budget.effects, targets.len(), rule)?;
                            for target in targets.into_iter().rev() {
                                stack.push((
                                    Event {
                                        target: Some(target),
                                        ..event
                                    },
                                    Effect::Ref(child),
                                    depth + 1,
                                ));
                            }
                        }
                        Effect::Ref(id) => {
                            if depth >= effects::MAX_REFERENCE_NODES {
                                return Err((rule, DiagnosticKind::EffectWorkLimit));
                            }
                            spend_effect_work(&mut budget.effects, 1, rule)?;
                            let def = &self.rules.effects[id.0 as usize];
                            if let Some(op) = def.op {
                                stack.push((event, op, depth + 1));
                            } else {
                                spend_effect_work(&mut budget.effects, def.set.len(), rule)?;
                                stack.extend(
                                    def.set
                                        .iter()
                                        .rev()
                                        .map(|&child| (event, Effect::Ref(child), depth + 1)),
                                );
                            }
                        }
                        effect => {
                            writes.expanded.push((rule, effect, event));
                        }
                    }
                }
            }
        }
        // Charge independent leaf budgets even when one rejects the bucket.
        let mut splash_failure: Option<EventId> = None;
        let mut placement_failure: Option<EventId> = None;
        let leaves = writes.expanded.iter().copied().chain(
            writes
                .leaves
                .iter()
                .filter(|_| !has_area)
                .map(|&(rule, effect)| (rule, effect, event)),
        );
        for (rule, effect, event) in leaves {
            if let Err((rule, kind)) =
                self.collect_leaf(event, rule, effect, &mut writes.pending, budget)
            {
                let failure = match kind {
                    DiagnosticKind::SplashWorkLimit => &mut splash_failure,
                    DiagnosticKind::TilePlacementLimit => &mut placement_failure,
                    _ => unreachable!("leaf collection only checks its work budgets"),
                };
                *failure = Some(failure.map_or(rule, |previous| previous.min(rule)));
            }
        }
        if let Some(rule) = splash_failure {
            Err((rule, DiagnosticKind::SplashWorkLimit))
        } else if let Some(rule) = placement_failure {
            Err((rule, DiagnosticKind::TilePlacementLimit))
        } else {
            Ok(())
        }
    }

    fn collect_leaf(
        &self,
        event: Event,
        rule: EventId,
        effect: Effect,
        writes: &mut Vec<PendingWrite>,
        budget: &mut WriteBudget,
    ) -> BucketResult {
        if let Effect::DealDamage(actor, damage, warhead) = effect {
            let Some(SlotTarget::Entity(center)) = self.actor_target(event, actor) else {
                return Ok(());
            };
            let contacts = self
                .damage_contacts(center, damage, warhead, &mut budget.splash)
                .map_err(|()| (rule, DiagnosticKind::SplashWorkLimit))?;
            for (entity, amount) in contacts.into_iter() {
                writes.push(PendingWrite {
                    target: SlotTarget::Entity(entity),
                    op: Write::Damage(warhead, i128::from(amount)),
                    rule,
                });
            }
            return Ok(());
        }

        let (actor, op) = match effect {
            Effect::SetTag {
                actor,
                tag,
                present,
            } => (actor, Write::Tag(tag, present)),
            Effect::AddCounter {
                actor,
                counter,
                delta,
            } => (
                actor,
                Write::Counter(
                    counter,
                    CounterWrite {
                        amount: i128::from(delta),
                        intercept: false,
                    },
                ),
            ),
            Effect::InterceptDamageToCounter(actor, counter) => (
                actor,
                Write::Counter(
                    counter,
                    CounterWrite {
                        amount: 0,
                        intercept: true,
                    },
                ),
            ),
            Effect::ApplyTileEffect(actor, id) => (actor, Write::TileEffect(id)),
            Effect::PreventDeath => (ActorSelector::Self_, Write::PreventDeath),
            Effect::DestroySelf => (ActorSelector::Self_, Write::Destroy),
            Effect::DestroyEntity(actor) => (actor, Write::Destroy),
            Effect::SignalAfter(actor, signal, delay)
            | Effect::ResetTimer(actor, signal, delay) => {
                (actor, Write::Signal(signal, TimerWrite::reset(delay)))
            }
            Effect::SignalAfterIf(actor, signal, delay, condition) => {
                let Some(subject) = self.actor_target(event, actor) else {
                    return Ok(());
                };
                if !self.matches(Event { subject, ..event }, Condition::Ref(condition)) {
                    return Ok(());
                }
                (actor, Write::Signal(signal, TimerWrite::reset(delay)))
            }
            Effect::CancelTimer(actor, signal) => (
                actor,
                Write::Signal(
                    signal,
                    TimerWrite {
                        cancel: true,
                        ..TimerWrite::default()
                    },
                ),
            ),
            Effect::AddTimerDuration(actor, signal, delay) => (
                actor,
                Write::Signal(
                    signal,
                    TimerWrite {
                        extend: delay as u64,
                        ..TimerWrite::default()
                    },
                ),
            ),
            Effect::SetModifier(actor, source, kind, factor) => {
                let Some(SlotTarget::Entity(source)) = self.actor_target(event, source) else {
                    return Ok(());
                };
                (
                    actor,
                    Write::Modifier(kind, source, ModifierWrite::Set(factor)),
                )
            }
            Effect::RemoveModifier(actor, source, kind) => {
                let Some(SlotTarget::Entity(source)) = self.actor_target(event, source) else {
                    return Ok(());
                };
                (actor, Write::Modifier(kind, source, ModifierWrite::Remove))
            }
            _ => unreachable!("unsupported attached effect rejected by try_new"),
        };
        let Some(target) = self.actor_target(event, actor) else {
            return Ok(());
        };
        match op {
            Write::TileEffect(_) => {
                budget.tile_placements = budget
                    .tile_placements
                    .checked_sub(1)
                    .ok_or((rule, DiagnosticKind::TilePlacementLimit))?;
            }
            Write::Signal(signal, _) => {
                let template = match target {
                    SlotTarget::Entity(entity) => self.template_slot(entity),
                    SlotTarget::Global => None,
                    _ => unreachable!("unsupported timer target rejected by try_new"),
                };
                if !self.event_rules.accepts_signal(template, signal) {
                    return Ok(());
                }
            }
            _ => {}
        }
        writes.push(PendingWrite { target, op, rule });
        Ok(())
    }

    pub(super) fn prepare_writes(
        &self,
        writes: &mut Vec<PendingWrite>,
        budget: &mut DerivedBudget,
    ) -> BucketResult<i64> {
        writes.sort_unstable_by_key(|write| (write.target, write.op.field()));
        let mut read = 0;
        let mut kept = 0;
        let mut remaining = self.damage.remaining;
        let mut intercepting = false;
        while read < writes.len() {
            let mut merged = writes[read];
            read += 1;
            while let Some(next) = writes.get(read)
                && (next.target, next.op.field()) == (merged.target, merged.op.field())
            {
                merged.op.merge(next.op);
                merged.rule = merged.rule.min(next.rule);
                read += 1;
            }
            match &mut merged.op {
                Write::Counter(id, counter) => {
                    if counter.intercept && self.damage.remaining > 0 {
                        if intercepting {
                            return Err((merged.rule, DiagnosticKind::AmbiguousInterception));
                        }
                        intercepting = true;
                        let old = self
                            .counter_slot(merged.target, *id)
                            .expect("valid counter target");
                        let floor = self.rules.counters()[id.0 as usize].min;
                        let absorbed =
                            (i128::from(old) - i128::from(floor)).min(i128::from(remaining)) as i64;
                        remaining -= absorbed;
                        counter.amount -= i128::from(absorbed);
                    }
                    let Some(value) = self.counter_candidate(merged.target, *id, counter.amount)
                    else {
                        continue;
                    };
                    counter.amount = i128::from(value);
                    budget.reserve(merged.rule)?;
                }
                Write::Damage(_, damage) => {
                    let SlotTarget::Entity(entity) = merged.target else {
                        unreachable!("damage target must be an entity");
                    };
                    if *damage == 0 || self.entities.health.get(entity.slot).is_none() {
                        continue;
                    }
                    budget.reserve(merged.rule)?;
                }
                _ => {}
            }
            writes[kept] = merged;
            kept += 1;
        }
        writes.truncate(kept);
        self.reserve_tile_capacity(writes)?;
        Ok(remaining)
    }

    fn reserve_tile_capacity(&self, writes: &[PendingWrite]) -> BucketResult {
        let available = MAX_ACTIVE_TILE_EFFECTS - self.active_tile_effects();
        if writes.len() <= available {
            return Ok(());
        }
        let mut pending = Vec::new();
        let mut rule = None;
        for write in writes {
            if let (Write::TileEffect(id), SlotTarget::Entity(target)) = (write.op, write.target)
                && let Some(position) = self.position_slot(target)
                && let Some(pair) = self.tile_effects.new_pair(position.cell_floor(), id)
            {
                pending.push(pair);
                rule = Some(rule.map_or(write.rule, |previous: EventId| previous.min(write.rule)));
            }
        }
        if let Some(rule) = rule {
            pending.sort_unstable();
            pending.dedup();
            if pending.len() > available {
                return Err((rule, DiagnosticKind::TileCapacityLimit));
            }
        }
        Ok(())
    }

    pub(super) fn commit_writes(
        &mut self,
        writes: &[PendingWrite],
        context: EventContext,
        queue: &mut Vec<Event>,
        chain: &mut ChainProgress,
    ) {
        for &write in writes
            .iter()
            .filter(|write| !matches!(write.op, Write::Destroy))
        {
            self.commit_write(write, context, queue, chain);
        }
        // Despawn after all writes so lifecycle cleanup removes any newly set links.
        for &write in writes
            .iter()
            .filter(|write| matches!(write.op, Write::Destroy))
        {
            self.commit_write(write, context, queue, chain);
        }
    }

    fn commit_write(
        &mut self,
        write: PendingWrite,
        context: EventContext,
        queue: &mut Vec<Event>,
        chain: &mut ChainProgress,
    ) {
        let event = context.event;
        match write.op {
            Write::Tag(tag, present) => match write.target {
                SlotTarget::Entity(entity) => self.set_entity_tag(entity.slot, tag, present),
                SlotTarget::House(id) => {
                    self.houses[id.0 as usize].tags.set(tag.0 as usize, present)
                }
                target => self.set_group_tag(target, tag, present),
            },
            Write::Counter(id, counter) => {
                self.set_counter(write.target, id, counter.amount as i64);
                queue.push(Event {
                    sequence_parent: event.sequence_parent,
                    ..Event::counter(write.target, id, event.depth + 1)
                });
            }
            Write::Signal(id, timer) => {
                let target = TimerTarget::from_subject(write.target).expect("valid timer target");
                let kind = TimerKind::Signal(id);
                if timer.cancel {
                    self.timers.cancel(target, kind);
                } else {
                    let base = timer
                        .reset
                        .map(|delay| self.frame.saturating_add(delay))
                        .or_else(|| self.timers.due(target, kind));
                    if let Some(base) = base {
                        self.timers
                            .set(target, kind, base.saturating_add(timer.extend));
                    }
                }
            }
            Write::Modifier(kind, source, modifier) => {
                if let SlotTarget::Entity(target) = write.target {
                    let factor = match modifier {
                        ModifierWrite::Remove => None,
                        ModifierWrite::Set(factor) => Some(factor),
                    };
                    self.entities.modifiers.set(target, source, kind, factor);
                }
            }
            Write::Damage(warhead, damage) => {
                let SlotTarget::Entity(target) = write.target else {
                    unreachable!("damage target must be an entity");
                };
                let token = chain.token(&mut self.damage);
                self.damage.pending.push(Hit {
                    source: if matches!(
                        event.bucket,
                        Some(Bucket::ReachTarget | Bucket::TilePulse(_))
                    ) {
                        event.source
                    } else {
                        event.entity()
                    },
                    target,
                    firepower: context.firepower,
                    damage: damage.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64,
                    warhead,
                    depth: event.depth + 1,
                    chain: Some(token),
                    sequence_parent: event.sequence_parent,
                });
            }
            Write::TileEffect(id) => {
                if let SlotTarget::Entity(target) = write.target
                    && let Some(position) = self.position_slot(target)
                {
                    let source = event.source.or_else(|| event.entity());
                    let def = &self.rules.tile_effects[id.0 as usize];
                    self.tile_effects
                        .apply(position.cell_floor(), id, source, self.frame, def);
                }
            }
            Write::PreventDeath => self.damage.prevent_death = true,
            Write::Destroy => {
                if let SlotTarget::Entity(entity) = write.target
                    && self.is_alive_slot(entity)
                {
                    self.despawn_entity(entity);
                }
            }
        }
    }
}
