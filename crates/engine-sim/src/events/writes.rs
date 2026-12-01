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
    pub(super) pending: Vec<PendingWrite>,
}

impl BucketWrites {
    pub(super) fn clear(&mut self) {
        self.leaves.clear();
        self.pending.clear();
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
        let kind = if self.depth >= MAX_EVENT_DEPTH {
            DiagnosticKind::DepthLimit
        } else if self.chain + self.reserved >= MAX_DERIVED_EVENTS {
            DiagnosticKind::EventLimit
        } else if self.frame + self.reserved >= MAX_FRAME_DERIVED_EVENTS {
            DiagnosticKind::FrameEventLimit
        } else {
            self.reserved += 1;
            return Ok(());
        };
        Err((rule, kind))
    }
}

impl Sim {
    pub(super) fn collect_leaves(
        &self,
        event: Event,
        writes: &mut BucketWrites,
        budget: &mut WriteBudget,
    ) -> BucketResult {
        // Charge the independent leaf budgets even when one rejects the
        // bucket. Rule order cannot change the work left for later roots.
        let mut splash_failure: Option<EventId> = None;
        let mut placement_failure: Option<EventId> = None;
        for &(rule, effect) in &writes.leaves {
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
        if let Effect::DealDamage(actor, damage, Some(warhead)) = effect
            && self.rules.warheads[warhead.0 as usize].cell_spread > 0
        {
            let Some(SlotTarget::Entity(center)) = self.actor_target(event, actor) else {
                return Ok(());
            };
            let Some(position) = self.position_slot(center) else {
                return Ok(());
            };
            let contacts = self
                .splash_contacts(position, warhead, &mut budget.splash)
                .map_err(|()| (rule, DiagnosticKind::SplashWorkLimit))?;
            for (entity, factor) in contacts {
                writes.push(PendingWrite {
                    target: SlotTarget::Entity(entity),
                    op: Write::Damage(
                        Some(warhead),
                        i128::from(damage) * i128::from(factor) / (1_i128 << 32),
                    ),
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
            Effect::DealDamage(actor, damage, warhead) => {
                (actor, Write::Damage(warhead, i128::from(damage)))
            }
            Effect::ApplyTileEffect(actor, id) => (actor, Write::TileEffect(id)),
            Effect::PreventDeath => (ActorSelector::Self_, Write::PreventDeath),
            Effect::DestroySelf => (ActorSelector::Self_, Write::Destroy),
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
