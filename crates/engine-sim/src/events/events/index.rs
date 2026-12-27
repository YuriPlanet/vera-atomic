// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Event subscription buckets and periodic timer indexing.

use super::*;

/// Rule names are IDs, never priorities within a commit.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Bucket {
    Spawn,
    ProducedFromFactory,
    EnterContainer,
    ExitContainer,
    ReachTarget,
    Landed,
    LandingBlocked,
    MotionTimeout,
    OrderAccepted,
    Contact,
    CellContact,
    CellEntered,
    Fire(Option<HouseId>),
    Sustain(engine_schema::AbilityId),
    Counter(CounterId),
    HouseDefeated,
    Watch(EventId, Option<crate::watch::WatchHandle>),
    Receipt(EventId, engine_schema::ReceiptStage),
    HouseTagChanged(TagId, engine_schema::HouseTagEdge, i32),
    Timer(TimerKind),
    TilePulse(EventId),
    StatusPulse,
    StatusExpired(engine_schema::StatusId),
    PostHeal(i64),
    Damage(Phase),
    OwnerChanged(Option<(HouseId, HouseId)>),
}

#[derive(Default)]
pub(super) struct Buckets(Vec<(Bucket, Vec<usize>)>);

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

    pub(super) fn get(&self, bucket: Bucket) -> &[usize] {
        let bucket = match bucket {
            Bucket::Fire(_) => Bucket::Fire(None),
            Bucket::Watch(id, _) => Bucket::Watch(id, None),
            Bucket::PostHeal(_) => Bucket::PostHeal(0),
            Bucket::HouseTagChanged(tag, edge, _) => Bucket::HouseTagChanged(tag, edge, 0),
            Bucket::OwnerChanged(_) => Bucket::OwnerChanged(None),
            other => other,
        };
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

pub(crate) struct EventRules {
    pub(super) global: Buckets,
    pub(super) templates: Vec<Buckets>,
    pub(crate) tracks_orders: bool,
    pub(crate) forwarded_orders: engine_schema::LinkOrders,
    pub(crate) tracks_cell_entries: bool,
    pub(crate) tracks_cell_contacts: bool,
}

impl EventRules {
    pub(crate) fn new(rules: &Rules) -> Self {
        let mut result = Self {
            global: Buckets::default(),
            templates: (0..rules.templates().len())
                .map(|_| Buckets::default())
                .collect(),
            tracks_orders: false,
            forwarded_orders: rules
                .data_links
                .iter()
                .fold(engine_schema::LinkOrders::default(), |all, link| {
                    all.union(link.forward)
                }),
            tracks_cell_entries: false,
            tracks_cell_contacts: false,
        };
        for (index, rule) in rules.rules().iter().enumerate() {
            let bucket = match rule.event {
                EventKind::Spawn => Bucket::Spawn,
                EventKind::ProducedFromFactory => Bucket::ProducedFromFactory,
                EventKind::EnterContainer => Bucket::EnterContainer,
                EventKind::ExitContainer => Bucket::ExitContainer,
                EventKind::ReachTarget => Bucket::ReachTarget,
                EventKind::Landed => Bucket::Landed,
                EventKind::LandingBlocked => Bucket::LandingBlocked,
                EventKind::MotionTimeout => Bucket::MotionTimeout,
                EventKind::OrderAccepted => {
                    result.tracks_orders |= rule.global || !rule.templates.is_empty();
                    Bucket::OrderAccepted
                }
                EventKind::Contact => Bucket::Contact,
                EventKind::CellContact => {
                    result.tracks_cell_contacts |= rule.global || !rule.templates.is_empty();
                    Bucket::CellContact
                }
                EventKind::OwnerChanged => Bucket::OwnerChanged(None),
                EventKind::CellEntered => {
                    result.tracks_cell_entries |= rule.global || !rule.templates.is_empty();
                    Bucket::CellEntered
                }
                EventKind::Fire => Bucket::Fire(None),
                EventKind::Sustain(id) => Bucket::Sustain(id),
                EventKind::StatusExpired(status) => Bucket::StatusExpired(status),
                EventKind::CounterChanged(id) => Bucket::Counter(id),
                EventKind::Watch(_) => Bucket::Watch(EventId(index as u32), None),
                EventKind::Receipt(id, stage) => Bucket::Receipt(id, stage),
                EventKind::HouseDefeated => Bucket::HouseDefeated,
                EventKind::HouseTagChanged(tag, edge) => {
                    // Last loss is also a count change. Index both subscriptions
                    // into one bucket so both see the same pre-commit state.
                    if rule.global && edge == engine_schema::HouseTagEdge::Any {
                        result.global.add(
                            Bucket::HouseTagChanged(tag, engine_schema::HouseTagEdge::Lost, 0),
                            index,
                        );
                    }
                    Bucket::HouseTagChanged(tag, edge, 0)
                }
                EventKind::PeriodicTick(interval) if interval > 0 => {
                    Bucket::Timer(TimerKind::Periodic(interval as u64))
                }
                EventKind::CustomSignal(id) => Bucket::Timer(TimerKind::Signal(id)),
                EventKind::PreArmorDamage => Bucket::Damage(Phase::PreArmor),
                EventKind::PreTakeDamage => Bucket::Damage(Phase::PreTake),
                EventKind::PreFatalDamage => Bucket::Damage(Phase::PreFatal),
                EventKind::PostHeal => Bucket::PostHeal(0),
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

    pub(crate) fn arm_global(&self, timers: &mut timers::Timers) {
        self.global.arm_periodic(timers, TimerTarget::Global, 0);
    }

    pub(crate) fn arm_entity(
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

    pub(super) fn accepts_signal(&self, template: Option<TemplateId>, signal: EventId) -> bool {
        let buckets = template.map_or(&self.global, |id| &self.templates[id.0 as usize]);
        !buckets
            .get(Bucket::Timer(TimerKind::Signal(signal)))
            .is_empty()
    }

    pub(crate) fn listens(&self, bucket: Bucket, template: TemplateId) -> bool {
        !self.global.get(bucket).is_empty()
            || !self.templates[template.0 as usize].get(bucket).is_empty()
    }

    pub(crate) fn contact_rule_indices(
        &self,
        template: TemplateId,
    ) -> impl Iterator<Item = usize> + '_ {
        self.global
            .get(Bucket::Contact)
            .iter()
            .chain(self.templates[template.0 as usize].get(Bucket::Contact))
            .copied()
    }

    pub(crate) fn accepts_fire(&self, template: TemplateId) -> bool {
        self.listens(Bucket::Fire(None), template)
    }
}
