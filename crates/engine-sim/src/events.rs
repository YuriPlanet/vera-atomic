// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use damage::{ChainProgress, Hit, Phase};
use engine_schema::{RuleDef, TileEffectId, WarheadId};
use timers::{TimerKind, TimerOccurrence, TimerTarget};

/// Rule names are IDs, never priorities within a commit.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Bucket {
    Spawn,
    ReachTarget,
    Counter(CounterId),
    Timer(TimerKind),
    Damage(Phase),
}

#[derive(Default)]
struct Buckets(Vec<(Bucket, Vec<usize>)>);

impl Buckets {
    fn add(&mut self, bucket: Bucket, rule: usize) {
        let index = self
            .0
            .binary_search_by_key(&bucket, |entry| entry.0)
            .unwrap_or_else(|index| {
                self.0.insert(index, (bucket, Vec::new()));
                index
            });
        let ids = &mut self.0[index].1;
        if ids.last() != Some(&rule) {
            ids.push(rule);
        }
    }

    fn get(&self, bucket: Bucket) -> &[usize] {
        self.0
            .binary_search_by_key(&bucket, |entry| entry.0)
            .map_or(&[], |index| &self.0[index].1)
    }

    fn arm_periodic(&self, timers: &mut timers::Timers, target: TimerTarget, frame: u64) {
        let first = self
            .0
            .partition_point(|entry| entry.0 < Bucket::Timer(TimerKind::Periodic(0)));
        for &(bucket, _) in &self.0[first..] {
            let Bucket::Timer(kind @ TimerKind::Periodic(interval)) = bucket else {
                break;
            };
            if let Some(due) = frame.checked_add(interval) {
                timers.set(target, kind, due);
            }
        }
    }
}

pub(super) struct EventRules {
    global: Buckets,
    templates: Vec<Buckets>,
}

impl EventRules {
    pub(super) fn new(rules: &Rules) -> Self {
        let mut result = Self {
            global: Buckets::default(),
            templates: (0..rules.templates().len())
                .map(|_| Buckets::default())
                .collect(),
        };
        for (index, rule) in rules.rules().iter().enumerate() {
            let bucket = match rule.event {
                EventKind::Spawn => Bucket::Spawn,
                EventKind::ReachTarget => Bucket::ReachTarget,
                EventKind::CounterChanged(id) => Bucket::Counter(id),
                EventKind::PeriodicTick(interval) if interval > 0 => {
                    Bucket::Timer(TimerKind::Periodic(interval as u64))
                }
                EventKind::CustomSignal(id) => Bucket::Timer(TimerKind::Signal(id)),
                EventKind::PreTakeDamage => Bucket::Damage(Phase::PreTake),
                EventKind::PreFatalDamage => Bucket::Damage(Phase::PreFatal),
                EventKind::PostTakeDamage => Bucket::Damage(Phase::PostTake),
                EventKind::Death => Bucket::Damage(Phase::Death),
                _ => continue,
            };
            if rule.global {
                result.global.add(bucket, index);
            } else {
                for template in &rule.templates {
                    result.templates[template.0 as usize].add(bucket, index);
                }
            }
        }
        result
    }

    pub(super) fn arm_global(&self, timers: &mut timers::Timers) {
        self.global.arm_periodic(timers, TimerTarget::Global, 0);
    }

    pub(super) fn arm_entity(
        &self,
        timers: &mut timers::Timers,
        entity: SlotHandle,
        template: TemplateId,
        frame: u64,
    ) {
        self.templates[template.0 as usize].arm_periodic(
            timers,
            TimerTarget::Entity(entity),
            frame,
        );
    }

    fn accepts_signal(&self, template: Option<TemplateId>, signal: EventId) -> bool {
        let buckets = template.map_or(&self.global, |id| &self.templates[id.0 as usize]);
        !buckets
            .get(Bucket::Timer(TimerKind::Signal(signal)))
            .is_empty()
    }
}

#[derive(Clone, Copy)]
pub(super) struct Event {
    pub(super) bucket: Option<Bucket>,
    pub(super) subject: SlotTarget,
    pub(super) source: Option<SlotHandle>,
    pub(super) target: Option<SlotHandle>,
    pub(super) depth: u8,
}

impl Event {
    pub(super) fn counter(target: SlotTarget, id: CounterId, depth: u8) -> Self {
        Self {
            bucket: Some(Bucket::Counter(id)),
            subject: target,
            source: None,
            target: None,
            depth,
        }
    }

    fn entity(self) -> Option<SlotHandle> {
        match self.subject {
            SlotTarget::Entity(entity) => Some(entity),
            _ => None,
        }
    }

    fn house(self, sim: &Sim) -> Option<HouseId> {
        match self.subject {
            SlotTarget::Entity(entity) => sim.owner_slot(entity),
            SlotTarget::House(house) => Some(house),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Field {
    Tag(TagId),
    Counter(CounterId),
    Signal(EventId),
    Damage(Option<WarheadId>),
    TileEffect(TileEffectId),
    PreventDeath,
    Destroy,
    Modifier(engine_schema::ModifierKind, SlotHandle),
}

#[derive(Clone, Copy)]
pub(super) struct PendingWrite {
    target: SlotTarget,
    field: Field,
    value: i128,
    firepower: Option<i64>,
    intercept: bool,
    rule: EventId,
    timer_reset: Option<i128>,
    timer_add: i128,
    timer_cancel: bool,
}

impl TimerTarget {
    fn from_subject(subject: SlotTarget) -> Option<Self> {
        match subject {
            SlotTarget::Entity(entity) => Some(Self::Entity(entity)),
            SlotTarget::Global => Some(Self::Global),
            _ => None,
        }
    }

    fn subject(self) -> SlotTarget {
        match self {
            Self::Entity(entity) => SlotTarget::Entity(entity),
            Self::Global => SlotTarget::Global,
        }
    }
}

impl Sim {
    pub(super) fn actor_target(&self, event: Event, actor: ActorSelector) -> Option<SlotTarget> {
        match actor {
            ActorSelector::Self_ => event
                .entity()
                .filter(|&id| self.is_alive_slot(id))
                .map(SlotTarget::Entity),
            ActorSelector::Source => event
                .source
                .filter(|&id| self.is_alive_slot(id))
                .map(SlotTarget::Entity),
            ActorSelector::Target => event
                .target
                .filter(|&id| self.is_alive_slot(id))
                .map(SlotTarget::Entity),
            ActorSelector::OwnerHouse => event.house(self).map(SlotTarget::House),
            ActorSelector::OwnerAlliance => match event.subject {
                SlotTarget::Ally(alliance) => Some(SlotTarget::Ally(alliance)),
                _ => event.house(self).map(|house| {
                    SlotTarget::Ally(AllianceId(self.house_setup[house.0 as usize].alliance))
                }),
            },
            ActorSelector::OwnerSide => event
                .house(self)
                .map(|house| SlotTarget::Side(SideId(self.house_setup[house.0 as usize].side))),
            ActorSelector::Global => Some(SlotTarget::Global),
            _ => None,
        }
    }

    pub(super) fn matches(&self, event: Event, condition: Condition) -> bool {
        match condition {
            Condition::Ref(id) => conditions::evaluate(self, event, id),
            Condition::EntityAlive(actor) => {
                matches!(self.actor_target(event, actor), Some(SlotTarget::Entity(id)) if self.is_alive_slot(id))
            }
            Condition::TriggeredTimesGte(actor, id, count) => self
                .actor_target(event, actor)
                .and_then(TimerTarget::from_subject)
                .is_some_and(|target| {
                    count >= 0 && self.timers.triggered(target, id) >= count as u64
                }),
            Condition::HasTag {
                actor,
                tag,
                present,
            } => self
                .actor_target(event, actor)
                .is_some_and(|target| self.has_tag_slot(target, tag) == present),
            Condition::CompareCounter {
                actor,
                counter,
                comparison,
                value,
            } => self
                .actor_target(event, actor)
                .and_then(|target| self.counter_slot(target, counter))
                .is_some_and(|actual| match comparison {
                    CounterComparison::Greater => actual > value,
                    CounterComparison::GreaterOrEqual => actual >= value,
                    CounterComparison::Less => actual < value,
                }),
            Condition::Always => true,
            _ => false,
        }
    }

    fn collect_writes(&self, event: Event, indexes: &[usize], writes: &mut Vec<PendingWrite>) {
        let firepower = if event.bucket == Some(Bucket::ReachTarget) {
            event
                .entity()
                .and_then(|entity| self.impact_firepower(entity))
        } else {
            None
        };
        for &index in indexes {
            let rule: &RuleDef = &self.rules.rules()[index];
            if !rule.conditions.iter().all(|&c| self.matches(event, c)) {
                continue;
            }
            for effect in &rule.effects {
                if let Effect::DealDamage(actor, damage, Some(warhead)) = *effect
                    && self.rules.warheads[warhead.0 as usize].cell_spread > 0
                {
                    let Some(SlotTarget::Entity(center)) = self.actor_target(event, actor) else {
                        continue;
                    };
                    let Some(position) = self.position_slot(center) else {
                        continue;
                    };
                    for (entity, factor) in self.splash_contacts(position, warhead) {
                        writes.push(PendingWrite {
                            target: SlotTarget::Entity(entity),
                            field: Field::Damage(Some(warhead)),
                            value: i128::from(damage) * i128::from(factor) / (1_i128 << 32),
                            firepower,
                            intercept: false,
                            rule: EventId(index as u32),
                            timer_reset: None,
                            timer_add: 0,
                            timer_cancel: false,
                        });
                    }
                    continue;
                }
                let (actor, field, value, timer_mode) = match *effect {
                    Effect::SetTag {
                        actor,
                        tag,
                        present,
                    } => (actor, Field::Tag(tag), i128::from(present), 0),
                    Effect::AddCounter {
                        actor,
                        counter,
                        delta,
                    } => (actor, Field::Counter(counter), i128::from(delta), 0),
                    Effect::InterceptDamageToCounter(actor, counter) => {
                        (actor, Field::Counter(counter), 0, 0)
                    }
                    Effect::DealDamage(actor, damage, warhead) => {
                        (actor, Field::Damage(warhead), i128::from(damage), 0)
                    }
                    Effect::ApplyTileEffect(actor, id) => (actor, Field::TileEffect(id), 0, 0),
                    Effect::PreventDeath => (ActorSelector::Self_, Field::PreventDeath, 0, 0),
                    Effect::DestroySelf => (ActorSelector::Self_, Field::Destroy, 0, 0),
                    Effect::SignalAfter(actor, signal, delay) => {
                        (actor, Field::Signal(signal), i128::from(delay), 1)
                    }
                    Effect::SignalAfterIf(actor, signal, delay, condition) => {
                        let Some(subject) = self.actor_target(event, actor) else {
                            continue;
                        };
                        if !self.matches(Event { subject, ..event }, Condition::Ref(condition)) {
                            continue;
                        }
                        (actor, Field::Signal(signal), i128::from(delay), 1)
                    }
                    Effect::ResetTimer(actor, signal, delay) => {
                        (actor, Field::Signal(signal), i128::from(delay), 1)
                    }
                    Effect::CancelTimer(actor, signal) => (actor, Field::Signal(signal), 0, 2),
                    Effect::AddTimerDuration(actor, signal, delay) => {
                        (actor, Field::Signal(signal), i128::from(delay), 3)
                    }
                    Effect::SetModifier(actor, source, kind, factor) => {
                        let Some(SlotTarget::Entity(source)) = self.actor_target(event, source)
                        else {
                            continue;
                        };
                        (actor, Field::Modifier(kind, source), i128::from(factor), 0)
                    }
                    Effect::RemoveModifier(actor, source, kind) => {
                        let Some(SlotTarget::Entity(source)) = self.actor_target(event, source)
                        else {
                            continue;
                        };
                        (actor, Field::Modifier(kind, source), -1, 0)
                    }
                    _ => unreachable!("unsupported attached effect rejected by try_new"),
                };
                if let Some(target) = self.actor_target(event, actor) {
                    if let Field::Signal(signal) = field {
                        let template = match target {
                            SlotTarget::Entity(entity) => self.template_slot(entity),
                            SlotTarget::Global => None,
                            _ => unreachable!("unsupported timer target rejected by try_new"),
                        };
                        if !self.event_rules.accepts_signal(template, signal) {
                            continue;
                        }
                    }
                    writes.push(PendingWrite {
                        target,
                        field,
                        value,
                        firepower,
                        intercept: matches!(effect, Effect::InterceptDamageToCounter(..)),
                        rule: EventId(index as u32),
                        timer_reset: (timer_mode == 1).then_some(value),
                        timer_cancel: timer_mode == 2,
                        timer_add: if timer_mode == 3 { value } else { 0 },
                    });
                }
            }
        }
    }

    fn event_writes(
        &self,
        event: Event,
        elapsed: &[TimerOccurrence],
        writes: &mut Vec<PendingWrite>,
    ) {
        let template = event
            .entity()
            .and_then(|entity| self.template_slot(entity))
            .map(|id| &self.event_rules.templates[id.0 as usize]);
        if let Some(bucket) = event.bucket {
            self.collect_writes(event, self.event_rules.global.get(bucket), writes);
            if let Some(template) = template {
                self.collect_writes(event, template.get(bucket), writes);
            }
        } else {
            let buckets = template.unwrap_or(&self.event_rules.global);
            for occurrence in elapsed {
                self.collect_writes(event, buckets.get(Bucket::Timer(occurrence.kind)), writes);
            }
        }
    }

    fn prepare_writes(
        &self,
        writes: &mut Vec<PendingWrite>,
        depth: u8,
        derived: usize,
        frame_derived: usize,
    ) -> Result<(usize, i64), (EventId, DiagnosticKind)> {
        writes.sort_unstable_by_key(|write| (write.target, write.field));
        let mut read = 0;
        let mut kept = 0;
        let mut new_events = 0;
        let mut remaining = self.damage.remaining;
        let mut intercepting = false;
        while read < writes.len() {
            let mut merged = writes[read];
            read += 1;
            while let Some(next) = writes.get(read)
                && (next.target, next.field) == (merged.target, merged.field)
            {
                match merged.field {
                    Field::Tag(_) | Field::Modifier(_, _) => {
                        merged.value = merged.value.min(next.value)
                    }
                    Field::Signal(_) => {
                        merged.timer_reset = match (merged.timer_reset, next.timer_reset) {
                            (Some(a), Some(b)) => Some(a.min(b)),
                            (a, b) => a.or(b),
                        };
                        merged.timer_add = merged.timer_add.saturating_add(next.timer_add);
                        merged.timer_cancel |= next.timer_cancel;
                    }
                    Field::Counter(_) | Field::Damage(_) => merged.value += next.value,
                    Field::PreventDeath | Field::Destroy | Field::TileEffect(_) => {}
                }
                merged.intercept |= next.intercept;
                merged.rule = merged.rule.min(next.rule);
                read += 1;
            }
            if let Field::Counter(id) = merged.field {
                if merged.intercept && self.damage.remaining > 0 {
                    if intercepting {
                        return Err((merged.rule, DiagnosticKind::AmbiguousInterception));
                    }
                    intercepting = true;
                }
                if merged.intercept && remaining > 0 {
                    let old = self
                        .counter_slot(merged.target, id)
                        .expect("valid counter target");
                    let floor = self.rules.counters()[id.0 as usize].min;
                    let absorbed =
                        (i128::from(old) - i128::from(floor)).min(i128::from(remaining)) as i64;
                    remaining -= absorbed;
                    merged.value -= i128::from(absorbed);
                }
                let Some(value) = self.counter_candidate(merged.target, id, merged.value) else {
                    continue;
                };
                merged.value = i128::from(value);
            }
            if let Field::Damage(_) = merged.field {
                let SlotTarget::Entity(entity) = merged.target else {
                    unreachable!("damage target must be an entity");
                };
                if merged.value == 0 || self.entities.health.get(entity.slot).is_none() {
                    continue;
                }
            }
            if matches!(merged.field, Field::Counter(_) | Field::Damage(_)) {
                let limit = if depth >= MAX_EVENT_DEPTH {
                    Some(DiagnosticKind::DepthLimit)
                } else if derived + new_events >= MAX_DERIVED_EVENTS {
                    Some(DiagnosticKind::EventLimit)
                } else if frame_derived + new_events >= MAX_FRAME_DERIVED_EVENTS {
                    Some(DiagnosticKind::FrameEventLimit)
                } else {
                    None
                };
                if let Some(kind) = limit {
                    return Err((merged.rule, kind));
                }
                new_events += 1;
            }
            writes[kept] = merged;
            kept += 1;
        }
        writes.truncate(kept);
        Ok((new_events, remaining))
    }

    fn commit_write(
        &mut self,
        write: PendingWrite,
        event: Event,
        queue: &mut Vec<Event>,
        chain: &mut ChainProgress,
    ) {
        match write.field {
            Field::Tag(tag) => {
                let present = write.value != 0;
                match write.target {
                    SlotTarget::Entity(entity) => self.set_entity_tag(entity.slot, tag, present),
                    SlotTarget::House(id) => {
                        let house = &mut self.houses[id.0 as usize];
                        house
                            .tags
                            .set(self.house_tag_index[tag.0 as usize].unwrap(), present);
                        track(&mut house.components.tags, tag.0, present);
                    }
                    target => self.set_group_tag(target, tag, present),
                }
            }
            Field::Counter(id) => {
                self.set_counter(write.target, id, write.value as i64);
                queue.push(Event::counter(write.target, id, event.depth + 1));
            }
            Field::Signal(id) => {
                let target = TimerTarget::from_subject(write.target).expect("valid timer target");
                let kind = TimerKind::Signal(id);
                if write.timer_cancel {
                    self.timers.cancel(target, kind);
                } else {
                    let base = write
                        .timer_reset
                        .map(|delay| self.frame.saturating_add(delay as u64))
                        .or_else(|| self.timers.due(target, kind));
                    if let Some(due) = base.map(|base| {
                        base.saturating_add(u64::try_from(write.timer_add).unwrap_or(u64::MAX))
                    }) {
                        self.timers.set(target, kind, due);
                    }
                }
            }
            Field::Modifier(kind, source) => {
                if let SlotTarget::Entity(target) = write.target {
                    self.entities.modifiers.set(
                        target,
                        source,
                        kind,
                        (write.value >= 0).then_some(write.value as i64),
                    );
                }
            }
            Field::Damage(warhead) => {
                let SlotTarget::Entity(target) = write.target else {
                    unreachable!("damage target must be an entity");
                };
                let token = *chain.token.get_or_insert_with(|| {
                    let token = self.damage.chains.len();
                    self.damage.chains.push(chain.status);
                    token
                });
                self.damage.pending.push(Hit {
                    source: if event.bucket == Some(Bucket::ReachTarget)
                        || (event.target.is_some()
                            && matches!(event.bucket, Some(Bucket::Timer(TimerKind::Signal(_)))))
                    {
                        event.source
                    } else {
                        event.entity()
                    },
                    target,
                    firepower: write.firepower,
                    damage: write
                        .value
                        .clamp(i128::from(i64::MIN), i128::from(i64::MAX))
                        as i64,
                    warhead,
                    depth: event.depth + 1,
                    chain: Some(token),
                });
            }
            Field::TileEffect(id) => {
                if let SlotTarget::Entity(target) = write.target
                    && let Some(position) = self.position_slot(target)
                {
                    let source = event.source.or_else(|| event.entity());
                    let def = &self.rules.tile_effects[id.0 as usize];
                    self.tile_effects
                        .apply(position.cell_floor(), id, source, self.frame, def);
                }
            }
            Field::PreventDeath => self.damage.prevent_death = true,
            Field::Destroy => {
                if let SlotTarget::Entity(entity) = write.target
                    && self.is_alive_slot(entity)
                {
                    self.despawn_entity(entity);
                }
            }
        }
    }

    pub(super) fn drain(
        &mut self,
        root: Event,
        elapsed: &[TimerOccurrence],
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) {
        self.drain_chain(
            root,
            elapsed,
            frame_derived,
            frame_fused,
            &mut ChainProgress::default(),
        );
    }

    pub(super) fn drain_chain(
        &mut self,
        root: Event,
        elapsed: &[TimerOccurrence],
        frame_derived: &mut usize,
        frame_fused: &mut bool,
        chain: &mut ChainProgress,
    ) {
        if root
            .entity()
            .is_some_and(|entity| !self.is_alive_slot(entity))
        {
            return;
        }
        let mut queue = std::mem::take(&mut self.chain);
        let mut writes = std::mem::take(&mut self.event_writes);
        queue.push(root);
        let mut cursor = 0;
        while cursor < queue.len() {
            let event = queue[cursor];
            cursor += 1;
            writes.clear();
            self.event_writes(event, elapsed, &mut writes);
            // Reserve all derived slots before publishing any write from this bucket.
            match self.prepare_writes(
                &mut writes,
                event.depth,
                chain.status.derived,
                *frame_derived,
            ) {
                Ok((count, remaining)) => {
                    chain.status.derived += count;
                    *frame_derived += count;
                    self.damage.remaining = remaining;
                    for &write in &writes {
                        self.commit_write(write, event, &mut queue, chain);
                    }
                }
                Err((rule, kind)) => {
                    chain.status.stopped = true;
                    *frame_fused = kind == DiagnosticKind::FrameEventLimit;
                    self.diagnostics.push(Diagnostic {
                        frame: self.frame,
                        rule,
                        kind,
                    });
                    break;
                }
            }
        }
        queue.clear();
        writes.clear();
        self.chain = queue;
        self.event_writes = writes;
        if let Some(token) = chain.token {
            self.damage.chains[token] = chain.status;
        }
    }

    pub(super) fn drain_due_events(&mut self, mut frame_derived: usize, mut frame_fused: bool) {
        let mut elapsed = std::mem::take(&mut self.elapsed_timers);
        self.timers.take_due(self.frame, &mut elapsed);
        for occurrences in elapsed.chunk_by(|first, next| first.target == next.target) {
            if frame_fused {
                break;
            }
            let root = Event {
                bucket: None,
                subject: occurrences[0].target.subject(),
                source: None,
                target: None,
                depth: 0,
            };
            if root
                .entity()
                .is_some_and(|entity| !self.is_alive_slot(entity))
            {
                continue;
            }
            for occurrence in occurrences {
                if let TimerKind::Signal(id) = occurrence.kind {
                    self.timers.record_dispatch(occurrence.target, id);
                }
            }
            self.drain(root, occurrences, &mut frame_derived, &mut frame_fused);
        }
        elapsed.clear();
        self.elapsed_timers = elapsed;
    }

    pub(super) fn dispatch_tile_signal(
        &mut self,
        target: SlotHandle,
        source: Option<SlotHandle>,
        signal: EventId,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) {
        let Some(template) = self.template_slot(target) else {
            return;
        };
        if !self.event_rules.accepts_signal(None, signal)
            && !self.event_rules.accepts_signal(Some(template), signal)
        {
            return;
        }
        self.timers
            .record_dispatch(TimerTarget::Entity(target), signal);
        self.drain(
            Event {
                bucket: Some(Bucket::Timer(TimerKind::Signal(signal))),
                subject: SlotTarget::Entity(target),
                source,
                target: Some(target),
                depth: 0,
            },
            &[],
            frame_derived,
            frame_fused,
        );
    }
}

/// Capability checks belong to the executor, not the static compiler.
pub(super) fn compute_unsupported(
    rules: &Rules,
    event_rules: &EventRules,
    has_map: bool,
) -> Vec<RuntimeUnsupported> {
    let mut unsupported = Vec::new();
    for (id, e) in rules.templates().iter().enumerate() {
        if e.components.iter().any(|c| {
            !matches!(
                c,
                Component::Transform
                    | Component::Counters
                    | Component::EcaHost
                    | Component::Vitality
                    | Component::UiBindings
                    | Component::LocomotorBallistic
                    | Component::Weapons
                    | Component::Appearance
            ) && !(has_map && matches!(c, Component::LocomotorTrack | Component::CommandQueue))
                && !(*c == Component::Collider
                    && e.components.contains(&Component::LocomotorBallistic))
        }) || e
            .counters
            .iter()
            .any(|counter| rules.counters()[counter.0 as usize].scope != Scope::Entity)
            || (e.components.contains(&Component::Vitality) && e.max_hp.is_none_or(|hp| hp <= 0))
            || ((e.components.contains(&Component::LocomotorTrack)
                || e.components.contains(&Component::LocomotorBallistic))
                && e.locomotor.is_none())
            || e.locomotor.is_some_and(|id| {
                rules
                    .locomotors
                    .get(id.0 as usize)
                    .is_none_or(|locomotor| match locomotor.mode {
                        Some(engine_schema::LocomotorMode::GroundTrack) => {
                            !has_map || !valid_speed(locomotor.speed)
                        }
                        Some(engine_schema::LocomotorMode::Ballistic) => {
                            !projectile::valid_locomotor(locomotor)
                        }
                        _ => true,
                    })
            })
            || !super::weapons::supported(rules, e, has_map)
            || !e.abilities.is_empty()
            || e.alpha.is_some()
            || e.collider_enabled.is_some()
        {
            unsupported.push(RuntimeUnsupported::Entity(TemplateId(id as u32)));
        }
    }
    let actor_ok = |actor| {
        matches!(
            actor,
            ActorSelector::Self_
                | ActorSelector::OwnerHouse
                | ActorSelector::OwnerAlliance
                | ActorSelector::OwnerSide
                | ActorSelector::Global
                | ActorSelector::Source
                | ActorSelector::Target
        )
    };
    let scope_ok = |actor, counter: CounterId| {
        rules.counters().get(counter.0 as usize).is_some_and(|c| {
            matches!(
                (actor, c.scope),
                (ActorSelector::Self_, Scope::Entity)
                    | (ActorSelector::Source | ActorSelector::Target, Scope::Entity)
                    | (ActorSelector::OwnerHouse, Scope::House)
                    | (ActorSelector::OwnerAlliance, Scope::Ally)
                    | (ActorSelector::Global, Scope::Global)
            )
        })
    };
    for (id, e) in rules.rules().iter().enumerate() {
        if !e.global && e.templates.is_empty() {
            continue;
        }
        let damage_event = matches!(
            e.event,
            EventKind::PreTakeDamage
                | EventKind::PreFatalDamage
                | EventKind::PostTakeDamage
                | EventKind::Death
        );
        let event_ok = matches!(
            e.event,
            EventKind::Spawn | EventKind::CounterChanged(_) | EventKind::CustomSignal(_)
        ) || matches!(e.event, EventKind::PeriodicTick(interval) if interval > 0)
            || damage_event
            || e.event == EventKind::ReachTarget;
        let supported_primitive = |condition| match condition {
            Condition::Always => true,
            Condition::EntityAlive(actor) => matches!(
                actor,
                ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
            ),
            Condition::TriggeredTimesGte(actor, _, count) => {
                count >= 0
                    && matches!(
                        actor,
                        ActorSelector::Self_
                            | ActorSelector::Global
                            | ActorSelector::Source
                            | ActorSelector::Target
                    )
            }
            Condition::HasTag { actor, .. } => actor_ok(actor),
            Condition::CompareCounter { actor, counter, .. } => {
                actor_ok(actor) && scope_ok(actor, counter)
            }
            _ => false,
        };
        let supported_condition =
            |condition| conditions::supported(rules, condition, &supported_primitive);
        let conditions_ok = e.conditions.iter().copied().all(supported_condition);
        let entity_subject = match e.event {
            EventKind::Spawn => true,
            EventKind::CounterChanged(id) => scope_ok(ActorSelector::Self_, id),
            EventKind::CustomSignal(_) | EventKind::PeriodicTick(_) => !e.global,
            _ if damage_event || e.event == EventKind::ReachTarget => true,
            _ => false,
        };
        let timer_ok = |actor, signal, delay| {
            delay > 0
                && match actor {
                    ActorSelector::Global => event_rules.accepts_signal(None, signal),
                    ActorSelector::Self_ if !entity_subject => false,
                    ActorSelector::Self_ if e.global => {
                        event_rules.templates.iter().any(|buckets| {
                            !buckets
                                .get(Bucket::Timer(TimerKind::Signal(signal)))
                                .is_empty()
                        })
                    }
                    ActorSelector::Self_ => e
                        .templates
                        .iter()
                        .all(|&id| event_rules.accepts_signal(Some(id), signal)),
                    _ => false,
                }
        };
        let effects_ok = e.effects.iter().all(|effect| match *effect {
            Effect::SetTag { actor, .. } => actor_ok(actor),
            Effect::AddCounter { actor, counter, .. } => {
                actor_ok(actor) && scope_ok(actor, counter)
            }
            Effect::ApplyTileEffect(actor, id) => {
                has_map
                    && actor_ok(actor)
                    && (actor != ActorSelector::Self_ || entity_subject)
                    && matches!(
                        actor,
                        ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
                    )
                    && rules.tile_effects.get(id.0 as usize).is_some_and(|def| {
                        def.duration > 0
                            && def.interval > 0
                            && (event_rules.accepts_signal(None, def.signal)
                                || event_rules.templates.iter().any(|buckets| {
                                    !buckets
                                        .get(Bucket::Timer(TimerKind::Signal(def.signal)))
                                        .is_empty()
                                }))
                    })
            }
            Effect::DealDamage(actor, _, warhead) => {
                actor_ok(actor)
                    && matches!(
                        actor,
                        ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
                    )
                    && warhead.is_none_or(|id| {
                        rules.warheads.get(id.0 as usize).is_some_and(|warhead| {
                            (0..=(16_i64 << 32)).contains(&warhead.cell_spread)
                                && (0..=(1_i64 << 32)).contains(&warhead.percent_at_max)
                                && (has_map || warhead.cell_spread == 0)
                        })
                    })
            }
            Effect::InterceptDamageToCounter(ActorSelector::Self_, counter) => {
                e.event == EventKind::PreTakeDamage && scope_ok(ActorSelector::Self_, counter)
            }
            Effect::PreventDeath => e.event == EventKind::PreFatalDamage,
            Effect::DestroySelf => e.event == EventKind::ReachTarget && !e.global,
            Effect::SignalAfter(actor, signal, delay) => timer_ok(actor, signal, delay),
            Effect::SignalAfterIf(actor, signal, delay, id) => {
                timer_ok(actor, signal, delay) && supported_condition(Condition::Ref(id))
            }
            Effect::ResetTimer(actor, signal, delay)
            | Effect::AddTimerDuration(actor, signal, delay) => timer_ok(actor, signal, delay),
            Effect::CancelTimer(actor, signal) => timer_ok(actor, signal, 1),
            Effect::SetModifier(actor, source, _, factor) => {
                factor >= 0
                    && [actor, source].into_iter().all(|a| {
                        matches!(
                            a,
                            ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
                        )
                    })
            }
            Effect::RemoveModifier(actor, source, _) => [actor, source].into_iter().all(|a| {
                matches!(
                    a,
                    ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target
                )
            }),
            _ => false,
        });
        if !(event_ok && conditions_ok && effects_ok) {
            unsupported.push(RuntimeUnsupported::Event(EventId(id as u32)));
        }
    }
    unsupported
}

fn valid_speed(speed: Option<i64>) -> bool {
    speed.is_some_and(|value| (1..=(1i64 << 32)).contains(&value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_stored_speed_boundaries() {
        for value in [
            None,
            Some(0),
            Some(-1),
            Some(i64::MIN),
            Some((1i64 << 32) + 1),
        ] {
            assert!(!valid_speed(value));
        }
        assert!(valid_speed(Some(1)));
        assert!(valid_speed(Some(1i64 << 32)));
    }

    #[test]
    fn event_bindings_are_explicit_and_generation_checked() {
        let compiled = engine_schema::compile_ini("binding.ini", "[Entity:Drone]\n").unwrap();
        let template = compiled.symbols.template("Drone").unwrap();
        let mut sim = Sim::new(compiled.rules, 1);
        let spawn = || Command::Spawn {
            template,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_int(0),
                y: SimFixed::from_int(0),
            },
        };
        sim.step(&[spawn(), spawn()]).unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let source = sim.registry.get(ids[0]).unwrap();
        let target = sim.registry.get(ids[1]).unwrap();
        let event = Event {
            bucket: Some(Bucket::Spawn),
            subject: SlotTarget::Entity(target),
            source: Some(source),
            target: Some(target),
            depth: 0,
        };
        assert_eq!(
            sim.actor_target(event, ActorSelector::Source),
            Some(SlotTarget::Entity(source))
        );
        assert_eq!(
            sim.actor_target(event, ActorSelector::Target),
            Some(SlotTarget::Entity(target))
        );
        let counter = Event::counter(SlotTarget::Entity(target), CounterId(0), 1);
        assert_eq!(sim.actor_target(counter, ActorSelector::Source), None);
        assert_eq!(sim.actor_target(counter, ActorSelector::Target), None);
        sim.step(&[Command::Despawn { entity: ids[0] }, spawn()])
            .unwrap();
        assert_eq!(sim.actor_target(event, ActorSelector::Source), None);
        assert_eq!(
            sim.actor_target(
                Event {
                    subject: SlotTarget::Entity(source),
                    ..event
                },
                ActorSelector::Self_
            ),
            None
        );
        assert_eq!(
            sim.actor_target(event, ActorSelector::Target),
            Some(SlotTarget::Entity(target))
        );
    }
}
