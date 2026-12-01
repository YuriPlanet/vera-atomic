// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::RuleDef;
use timers::{TimerKind, TimerOccurrence, TimerTarget};

/// Rule names are IDs, never priorities within a commit.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Bucket {
    Spawn,
    Counter(CounterId),
    Timer(TimerKind),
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
                EventKind::CounterChanged(id) => Bucket::Counter(id),
                EventKind::PeriodicTick(interval) if interval > 0 => {
                    Bucket::Timer(TimerKind::Periodic(interval as u64))
                }
                EventKind::CustomSignal(id) => Bucket::Timer(TimerKind::Signal(id)),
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
    pub(super) depth: u8,
}

impl Event {
    pub(super) fn counter(target: SlotTarget, id: CounterId, depth: u8) -> Self {
        Self {
            bucket: Some(Bucket::Counter(id)),
            subject: target,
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
}

#[derive(Clone, Copy)]
pub(super) struct PendingWrite {
    target: SlotTarget,
    field: Field,
    value: i128,
    rule: EventId,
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
    fn actor_target(&self, event: Event, actor: ActorSelector) -> Option<SlotTarget> {
        match actor {
            ActorSelector::Self_ => event.entity().map(SlotTarget::Entity),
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

    fn matches(&self, event: Event, condition: Condition) -> bool {
        match condition {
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
        for &index in indexes {
            let rule: &RuleDef = &self.rules.rules()[index];
            if !rule.conditions.iter().all(|&c| self.matches(event, c)) {
                continue;
            }
            for effect in &rule.effects {
                let (actor, field, value) = match *effect {
                    Effect::SetTag {
                        actor,
                        tag,
                        present,
                    } => (actor, Field::Tag(tag), i128::from(present)),
                    Effect::AddCounter {
                        actor,
                        counter,
                        delta,
                    } => (actor, Field::Counter(counter), i128::from(delta)),
                    Effect::SignalAfter(actor, signal, delay) => {
                        (actor, Field::Signal(signal), i128::from(delay))
                    }
                    Effect::SignalAfterIf(actor, signal, delay, condition) => {
                        let Some(subject) = self.actor_target(event, actor) else {
                            continue;
                        };
                        let condition = self.rules.conditions[condition.0 as usize]
                            .op
                            .expect("supported condition");
                        if !self.matches(Event { subject, ..event }, condition) {
                            continue;
                        }
                        (actor, Field::Signal(signal), i128::from(delay))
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
                        rule: EventId(index as u32),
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
    ) -> Result<usize, (EventId, DiagnosticKind)> {
        writes.sort_unstable_by_key(|write| (write.target, write.field));
        let mut read = 0;
        let mut kept = 0;
        let mut new_events = 0;
        while read < writes.len() {
            let mut merged = writes[read];
            read += 1;
            while let Some(next) = writes.get(read)
                && (next.target, next.field) == (merged.target, merged.field)
            {
                match merged.field {
                    Field::Tag(_) | Field::Signal(_) => merged.value = merged.value.min(next.value),
                    Field::Counter(_) => merged.value += next.value,
                }
                merged.rule = merged.rule.min(next.rule);
                read += 1;
            }
            if let Field::Counter(id) = merged.field {
                let Some(value) = self.counter_candidate(merged.target, id, merged.value) else {
                    continue;
                };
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
                merged.value = i128::from(value);
            }
            writes[kept] = merged;
            kept += 1;
        }
        writes.truncate(kept);
        Ok(new_events)
    }

    fn commit_write(&mut self, write: PendingWrite, depth: u8, queue: &mut Vec<Event>) {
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
                queue.push(Event::counter(write.target, id, depth + 1));
            }
            Field::Signal(id) => {
                if let Some(due) = self.frame.checked_add(write.value as u64) {
                    let target =
                        TimerTarget::from_subject(write.target).expect("valid timer target");
                    self.timers.set(target, TimerKind::Signal(id), due);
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
        let mut derived = 0;
        while cursor < queue.len() {
            let event = queue[cursor];
            cursor += 1;
            writes.clear();
            self.event_writes(event, elapsed, &mut writes);
            // Reserve all derived slots before publishing any write from this bucket.
            match self.prepare_writes(&mut writes, event.depth, derived, *frame_derived) {
                Ok(count) => {
                    derived += count;
                    *frame_derived += count;
                    for &write in &writes {
                        self.commit_write(write, event.depth, &mut queue);
                    }
                }
                Err((rule, kind)) => {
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
                depth: 0,
            };
            self.drain(root, occurrences, &mut frame_derived, &mut frame_fused);
        }
        elapsed.clear();
        self.elapsed_timers = elapsed;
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
                Component::Transform | Component::Counters | Component::EcaHost
            ) && !(has_map && matches!(c, Component::LocomotorTrack | Component::CommandQueue))
        }) || !e.counters.is_empty()
            || e.max_hp.is_some()
            || (e.components.contains(&Component::LocomotorTrack) && e.locomotor.is_none())
            || e.locomotor.is_some_and(|id| {
                !has_map
                    || rules.locomotors.get(id.0 as usize).is_none_or(|locomotor| {
                        locomotor.mode != Some(engine_schema::LocomotorMode::GroundTrack)
                            || !valid_speed(locomotor.speed)
                    })
            })
            || !e.weapon_slots.is_empty()
            || !e.abilities.is_empty()
            || !e.ui_bindings.is_empty()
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
        )
    };
    let scope_ok = |actor, counter: CounterId| {
        rules.counters().get(counter.0 as usize).is_some_and(|c| {
            matches!(
                (actor, c.scope),
                (ActorSelector::Self_, Scope::Entity)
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
        let event_ok = matches!(
            e.event,
            EventKind::Spawn | EventKind::CounterChanged(_) | EventKind::CustomSignal(_)
        ) || matches!(e.event, EventKind::PeriodicTick(interval) if interval > 0);
        let supported_condition = |condition| match condition {
            Condition::Always => true,
            Condition::HasTag { actor, .. } => actor_ok(actor),
            Condition::CompareCounter { actor, counter, .. } => scope_ok(actor, counter),
            _ => false,
        };
        let conditions_ok = e.conditions.iter().copied().all(supported_condition);
        let entity_subject = match e.event {
            EventKind::Spawn => true,
            EventKind::CounterChanged(id) => scope_ok(ActorSelector::Self_, id),
            EventKind::CustomSignal(_) | EventKind::PeriodicTick(_) => !e.global,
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
            Effect::AddCounter { actor, counter, .. } => scope_ok(actor, counter),
            Effect::SignalAfter(actor, signal, delay) => timer_ok(actor, signal, delay),
            Effect::SignalAfterIf(actor, signal, delay, id) => {
                timer_ok(actor, signal, delay)
                    && rules.conditions[id.0 as usize]
                        .op
                        .is_some_and(supported_condition)
            }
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
    use super::valid_speed;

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
}
