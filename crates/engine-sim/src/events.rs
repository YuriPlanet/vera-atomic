// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use damage::{ChainProgress, Hit, Phase};
use engine_schema::{EffectId, RuleDef};
use writes::DerivedBudget;
pub(super) use writes::{BucketWrites, derived_limit};
mod sequence;
mod writes;
pub(super) use sequence::Sequences;
use timers::{TimerKind, TimerOccurrence, TimerTarget};

/// Rule names are IDs, never priorities within a commit.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Bucket {
    Spawn,
    ReachTarget,
    Counter(CounterId),
    Timer(TimerKind),
    TilePulse(EventId),
    StatusPulse,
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
                EventKind::PreArmorDamage => Bucket::Damage(Phase::PreArmor),
                EventKind::PreTakeDamage => Bucket::Damage(Phase::PreTake),
                EventKind::PreFatalDamage => Bucket::Damage(Phase::PreFatal),
                EventKind::PostTakeDamage => Bucket::Damage(Phase::PostTake),
                EventKind::PostDealDamage => Bucket::Damage(Phase::PostDeal),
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
    pub(super) caster_house: Option<HouseId>,
    pub(super) target: Option<SlotHandle>,
    pub(super) depth: u8,
    pub(super) sequence_parent: Option<usize>,
}

impl Event {
    pub(super) fn counter(target: SlotTarget, id: CounterId, depth: u8) -> Self {
        Self {
            bucket: Some(Bucket::Counter(id)),
            subject: target,
            source: None,
            caster_house: None,
            target: None,
            depth,
            sequence_parent: None,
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

type BucketResult<T = ()> = Result<T, (EventId, DiagnosticKind)>;
#[derive(Clone, Copy)]
struct EventContext {
    event: Event,
    firepower: Option<i64>,
}
struct WriteBudget {
    splash: usize,
    tile_placements: usize,
    effects: usize,
    area: usize,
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
            ActorSelector::CasterHouse => event.caster_house.map(SlotTarget::House),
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
            Condition::CompareValue {
                left,
                right,
                comparison,
            } => self.compare_values(event, left, right, comparison),
            Condition::Always => true,
            _ => false,
        }
    }

    fn event_context(&self, event: Event) -> EventContext {
        let firepower = if event.bucket == Some(Bucket::ReachTarget) {
            event
                .entity()
                .and_then(|entity| self.impact_firepower(entity))
        } else {
            None
        };
        EventContext { event, firepower }
    }

    pub(super) fn has_post_deal_response(&self, source: SlotHandle) -> bool {
        self.template_slot(source).is_some_and(|template| {
            !self.event_rules.templates[template.0 as usize]
                .get(Bucket::Damage(Phase::PostDeal))
                .is_empty()
        })
    }
    fn collect_effects(
        &self,
        event: Event,
        indexes: &[usize],
        leaves: &mut Vec<(EventId, Effect, Event)>,
        lanes: &mut Vec<sequence::Lane>,
        effects_remaining: &mut usize,
    ) -> BucketResult {
        for &index in indexes {
            let rule: &RuleDef = &self.rules.rules()[index];
            if !rule.conditions.iter().all(|&c| self.matches(event, c)) {
                continue;
            }
            let rule_id = EventId(index as u32);
            for &effect in &rule.effects {
                match effects::resolve_event(&self.rules, effect, effects_remaining)
                    .map_err(|()| (rule_id, DiagnosticKind::EffectWorkLimit))?
                {
                    effects::ResolvedEffect::Leaf(effect) => leaves.push((rule_id, effect, event)),
                    effects::ResolvedEffect::Set(id) => {
                        leaves.push((rule_id, Effect::Ref(id), event))
                    }
                    effects::ResolvedEffect::Sequence(id) => {
                        lanes.push(sequence::Lane::new(id, rule_id, event))
                    }
                }
            }
        }
        Ok(())
    }
    fn event_writes(
        &self,
        event: Event,
        elapsed: &[TimerOccurrence],
        writes: &mut BucketWrites,
        lanes: &mut Vec<sequence::Lane>,
        budget: &mut WriteBudget,
    ) -> BucketResult {
        let template = event
            .entity()
            .and_then(|entity| self.template_slot(entity))
            .map(|id| &self.event_rules.templates[id.0 as usize]);
        if event.bucket == Some(Bucket::StatusPulse) {
            for occurrence in elapsed {
                let TimerKind::Signal(id) = occurrence.kind else {
                    unreachable!("status pulses select event IDs");
                };
                self.collect_effects(
                    event,
                    &[id.0 as usize],
                    &mut writes.leaves,
                    lanes,
                    &mut budget.effects,
                )?;
            }
        } else if let Some(bucket) = event.bucket {
            if let (Bucket::Damage(phase), Some(entity)) = (bucket, event.entity())
                && phase != Phase::PostDeal
            {
                let ids = self
                    .entities
                    .statuses
                    .responses(&self.rules, entity, phase, &mut budget.effects)
                    .map_err(|id| (id, DiagnosticKind::EffectWorkLimit))?;
                self.collect_effects(event, &ids, &mut writes.leaves, lanes, &mut budget.effects)?;
            }
            let bucket = match bucket {
                Bucket::TilePulse(id) => Bucket::Timer(TimerKind::Signal(id)),
                bucket => bucket,
            };
            if bucket != Bucket::Damage(Phase::PostDeal) {
                self.collect_effects(
                    event,
                    self.event_rules.global.get(bucket),
                    &mut writes.leaves,
                    lanes,
                    &mut budget.effects,
                )?;
            }
            if let Some(template) = template {
                self.collect_effects(
                    event,
                    template.get(bucket),
                    &mut writes.leaves,
                    lanes,
                    &mut budget.effects,
                )?;
            }
        } else {
            let buckets = template.unwrap_or(&self.event_rules.global);
            for occurrence in elapsed {
                self.collect_effects(
                    Event {
                        source: occurrence.source,
                        caster_house: occurrence.caster_house.or_else(|| match occurrence.kind {
                            TimerKind::Periodic(_) => {
                                event.entity().and_then(|entity| self.owner_slot(entity))
                            }
                            _ => None,
                        }),
                        ..event
                    },
                    buckets.get(Bucket::Timer(occurrence.kind)),
                    &mut writes.leaves,
                    lanes,
                    &mut budget.effects,
                )?;
            }
        }
        self.collect_leaves(event, writes, budget)
    }
    fn write_budget(&self) -> WriteBudget {
        WriteBudget {
            splash: self.splash_work_remaining,
            tile_placements: self.tile_placements_remaining,
            effects: self.effect_work_remaining,
            area: self.area_work_remaining,
        }
    }
    fn save_write_budget(&mut self, budget: WriteBudget) {
        self.splash_work_remaining = budget.splash;
        self.tile_placements_remaining = budget.tile_placements;
        self.effect_work_remaining = budget.effects;
        self.area_work_remaining = budget.area;
    }
    fn fail_bucket(
        &mut self,
        error: (EventId, DiagnosticKind),
        chain: &mut ChainProgress,
        fused: &mut bool,
    ) {
        chain.status.stopped = true;
        *fused |= error.1 == DiagnosticKind::FrameEventLimit;
        self.diagnostics.push(Diagnostic {
            frame: self.frame,
            rule: error.0,
            kind: error.1,
        });
    }
    fn commit_bucket(
        &mut self,
        context: EventContext,
        writes: &mut BucketWrites,
        lanes: Vec<sequence::Lane>,
        queue: &mut Vec<Event>,
        chain: &mut ChainProgress,
        frame_derived: &mut usize,
    ) -> BucketResult {
        let mut budget =
            DerivedBudget::new(context.event.depth, chain.status.derived, *frame_derived);
        if let Some(lane) = lanes.first() {
            budget.reserve(lane.rule)?;
        }
        let remaining = self.prepare_writes(&mut writes.pending, &mut budget, context.firepower)?;
        chain.status.derived += budget.reserved;
        *frame_derived += budget.reserved;
        self.damage.remaining = remaining;
        let mut commit_context = context;
        if !lanes.is_empty() {
            let token = chain.token(&mut self.damage);
            let parent = context.event.sequence_parent;
            let id = self
                .sequences
                .push(sequence::Group::new(context, lanes, token), parent);
            commit_context.event.sequence_parent = Some(id);
        }
        self.commit_writes(&writes.pending, commit_context, queue, chain);
        Ok(())
    }
    pub(super) fn drain(
        &mut self,
        root: Event,
        elapsed: &[TimerOccurrence],
        frame_derived: &mut usize,
        frame_fused: &mut bool,
    ) {
        // A sequence is a barrier for this root's writes, not for hits accepted
        // by earlier roots which are still waiting for the normal frame phase.
        let pending_before = self.damage.pending.len();
        let chains_before = self.damage.chains.len();
        self.drain_chain(
            root,
            elapsed,
            frame_derived,
            frame_fused,
            &mut ChainProgress::default(),
        );
        if !self.sequences.is_empty() {
            self.damage
                .root_hits
                .extend(self.damage.pending.drain(pending_before..));
            std::mem::swap(&mut self.damage.pending, &mut self.damage.root_hits);
            self.settle_root_effects(frame_derived, frame_fused);
            debug_assert!(self.damage.pending.is_empty());
            std::mem::swap(&mut self.damage.pending, &mut self.damage.root_hits);
            self.damage.chains.truncate(chains_before);
        }
    }
    pub(super) fn drain_chain(
        &mut self,
        root: Event,
        elapsed: &[TimerOccurrence],
        frame_derived: &mut usize,
        frame_fused: &mut bool,
        chain: &mut ChainProgress,
    ) {
        let mut queue = std::mem::take(&mut self.chain);
        queue.push(root);
        self.drain_queue(&mut queue, elapsed, frame_derived, frame_fused, chain);
        queue.clear();
        self.chain = queue;
    }
    fn drain_queue(
        &mut self,
        queue: &mut Vec<Event>,
        elapsed: &[TimerOccurrence],
        frame_derived: &mut usize,
        frame_fused: &mut bool,
        chain: &mut ChainProgress,
    ) {
        let mut writes = std::mem::take(&mut self.event_writes);
        let mut cursor = 0;
        while cursor < queue.len() && !*frame_fused && !chain.status.stopped {
            let event = queue[cursor];
            cursor += 1;
            if event
                .entity()
                .is_some_and(|entity| !self.is_alive_slot(entity))
            {
                continue;
            }
            writes.clear();
            let mut lanes = Vec::new();
            let mut budget = self.write_budget();
            let collected = self.event_writes(event, elapsed, &mut writes, &mut lanes, &mut budget);
            self.save_write_budget(budget);
            let result = collected.and_then(|()| {
                self.commit_bucket(
                    self.event_context(event),
                    &mut writes,
                    lanes,
                    queue,
                    chain,
                    frame_derived,
                )
            });
            if let Err(error) = result {
                self.fail_bucket(error, chain, frame_fused);
            }
        }
        writes.clear();
        self.event_writes = writes;
        if let Some(token) = chain.token {
            self.damage.chains[token] = chain.status;
        }
    }

    pub(super) fn drain_due_events(&mut self, frame_derived: &mut usize, frame_fused: &mut bool) {
        let mut elapsed = std::mem::take(&mut self.elapsed_timers);
        self.timers.take_due(self.frame, &mut elapsed);
        for occurrences in elapsed.chunk_by(|first, next| first.target == next.target) {
            if *frame_fused {
                break;
            }
            let root = Event {
                bucket: None,
                subject: occurrences[0].target.subject(),
                source: None,
                caster_house: None,
                target: None,
                depth: 0,
                sequence_parent: None,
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
            self.drain(root, occurrences, frame_derived, frame_fused);
        }
        elapsed.clear();
        self.elapsed_timers = elapsed;
    }

    pub(super) fn dispatch_tile_signal(
        &mut self,
        target: SlotHandle,
        source: Option<SlotHandle>,
        caster_house: Option<HouseId>,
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
                bucket: Some(Bucket::TilePulse(signal)),
                subject: SlotTarget::Entity(target),
                source,
                caster_house,
                target: Some(target),
                depth: 0,
                sequence_parent: None,
            },
            &[],
            frame_derived,
            frame_fused,
        );
    }
}

mod validation;
pub(crate) use validation::compute_unsupported;

#[cfg(test)]
mod tests;
