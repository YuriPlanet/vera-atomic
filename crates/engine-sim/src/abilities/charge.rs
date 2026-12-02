// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{storage::BitSet, work_clock::WORK_PER_FRAME};
use engine_schema::ModifierKind;

type ChargeFunds = ((HouseId, CounterId), Vec<SlotHandle>);

#[derive(Default)]
pub(crate) struct ChargeSchedule {
    frequent: BitSet,
    frequent_count: usize,
    deadlines: SlotDeadlineHeap<Ready>,
    funds: Vec<ChargeFunds>,
    batch: Vec<Ready>,
}

impl ChargeSchedule {
    pub(super) fn len(&self) -> usize {
        self.frequent_count + self.deadlines.len()
    }

    pub(crate) fn remove(&mut self, caster: SlotHandle) {
        let slot = caster.slot as usize;
        if self.frequent.contains(slot) {
            self.frequent.set(slot, false);
            self.frequent_count -= 1;
        }
        self.deadlines.remove(caster);
    }

    pub(crate) fn block(&mut self, key: (HouseId, CounterId), caster: SlotHandle) {
        let row = match self.funds.binary_search_by_key(&key, |entry| entry.0) {
            Ok(row) => &mut self.funds[row].1,
            Err(index) => {
                self.funds.insert(index, (key, Vec::new()));
                &mut self.funds[index].1
            }
        };
        if let Err(index) = row.binary_search(&caster) {
            row.insert(index, caster);
        }
    }

    pub(crate) fn unblock(&mut self, key: (HouseId, CounterId), caster: SlotHandle) {
        let Ok(index) = self.funds.binary_search_by_key(&key, |entry| entry.0) else {
            return;
        };
        let row = &mut self.funds[index].1;
        if let Ok(index) = row.binary_search(&caster) {
            row.remove(index);
        }
        if row.is_empty() {
            self.funds.remove(index);
        }
    }

    pub(crate) fn set_due(&mut self, ready: Ready, frame: u64) {
        self.remove(ready.caster);
        if ready.due <= frame.saturating_add(1) {
            self.frequent.set(ready.caster.slot as usize, true);
            self.frequent_count += 1;
        } else {
            self.deadlines.set(ready);
        }
    }

    pub(crate) fn take_funds(&mut self, key: (HouseId, CounterId)) -> Vec<SlotHandle> {
        match self.funds.binary_search_by_key(&key, |entry| entry.0) {
            Ok(index) => self.funds.remove(index).1,
            Err(_) => Vec::new(),
        }
    }

    pub(crate) fn collect_due(
        &mut self,
        frame: u64,
        due_for_slot: impl Fn(usize) -> Option<Ready>,
    ) -> Vec<Ready> {
        let mut batch = std::mem::take(&mut self.batch);
        while let Some(ready) = self.deadlines.pop_due(frame) {
            batch.push(ready);
        }
        for slot in self.frequent.iter_from(0) {
            if let Some(ready) = due_for_slot(slot)
                && ready.due <= frame
            {
                batch.push(ready);
            }
        }
        batch.sort_unstable();
        batch
    }

    pub(crate) fn reuse_batch(&mut self, batch: Vec<Ready>) {
        self.batch = batch;
    }
}

impl Session {
    fn next_charge_work(&self) -> u128 {
        if let Some((_, total)) = self.cost
            && self.mode == CostMode::DuringCharge
            && self.paid < total
        {
            return self.clock.next_payment_work(total, self.paid);
        }
        self.clock.duration_units()
    }

    fn payment_due(&self, frame: u64) -> i64 {
        let Some((_, total)) = self.cost.filter(|_| self.mode == CostMode::DuringCharge) else {
            return 0;
        };
        self.clock.payment_due(frame, total, self.paid)
    }
}

impl Sim {
    pub(crate) fn schedule_charge(&mut self, caster: SlotHandle) {
        self.abilities.charge_schedule.remove(caster);
        let spatial = self.is_spatial(caster);
        let Some(session) = self.abilities.session_mut(caster) else {
            return;
        };
        let due = if session.charging()
            && spatial
            && !session.waiting_for_charge_funds
            && (session.clock.duration() == 0 || session.clock.running())
        {
            session.clock.deadline(session.next_charge_work())
        } else {
            None
        };
        session.charge_due = due;
        if let Some(due) = due {
            self.abilities
                .charge_schedule
                .set_due(Ready { due, caster }, self.frame);
        }
    }

    pub(crate) fn ability_speed_changed(&mut self, caster: SlotHandle) {
        if !self.is_spatial(caster)
            || !self
                .abilities
                .session(caster)
                .is_some_and(|s| s.charging() && !s.waiting_for_charge_funds)
        {
            return;
        }
        let rate = self.combined_modifier(caster, ModifierKind::RechargeSpeed);
        self.abilities
            .session_mut(caster)
            .unwrap()
            .clock
            .change_rate(self.frame, rate);
        self.schedule_charge(caster);
    }

    pub(crate) fn suspend_ability(&mut self, caster: SlotHandle) {
        if let Some(session) = self.abilities.session_mut(caster) {
            session.clock.change_rate(self.frame, 0);
            session.charge_due = None;
            self.abilities.ready.remove(caster);
            self.abilities.charge_schedule.remove(caster);
        }
    }

    pub(crate) fn resume_ability(&mut self, caster: SlotHandle) {
        let Some(session) = self.abilities.session(caster) else {
            return;
        };
        if session.charging() {
            self.ability_speed_changed(caster);
        } else {
            self.abilities.ready.set(Ready {
                due: self.frame,
                caster,
            });
        }
    }

    pub(crate) fn wake_ability_funds(&mut self, house: HouseId, counter: CounterId) {
        let resume_at = self
            .frame
            .saturating_sub(u64::from(!self.abilities.charge_started));
        let casters = self.abilities.charge_schedule.take_funds((house, counter));
        for caster in casters {
            let Some(session) = self.abilities.session_mut(caster) else {
                continue;
            };
            session.waiting_for_charge_funds = false;
            if self.is_spatial(caster) {
                let rate = self.combined_modifier(caster, ModifierKind::RechargeSpeed);
                self.abilities
                    .session_mut(caster)
                    .unwrap()
                    .clock
                    .change_rate(resume_at, rate);
                self.schedule_charge(caster);
            }
        }
    }

    pub(super) fn advance_charges<const TRACE: bool>(
        &mut self,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        self.abilities.charge_started = true;
        if *fused {
            return;
        }
        let sessions = &self.abilities.sessions;
        let mut batch = self
            .abilities
            .charge_schedule
            .collect_due(self.frame, |slot| {
                let session = sessions.get(slot)?.as_ref()?;
                Some(Ready {
                    due: session.charge_due?,
                    caster: session.caster,
                })
            });
        for ready in batch.drain(..) {
            if *fused {
                if self
                    .abilities
                    .session(ready.caster)
                    .is_some_and(|s| s.charge_due == Some(ready.due))
                {
                    self.schedule_charge(ready.caster);
                }
                continue;
            }
            if !self.is_spatial(ready.caster)
                || !self
                    .abilities
                    .session(ready.caster)
                    .is_some_and(|s| s.charge_due == Some(ready.due))
            {
                continue;
            }
            self.abilities.work.charge_updates += 1;
            self.advance_charge::<TRACE>(ready.caster);
            self.drain_operation_counters::<TRACE>(derived, fused);
        }
        self.abilities.charge_schedule.reuse_batch(batch);
    }

    fn advance_charge<const TRACE: bool>(&mut self, caster: SlotHandle) {
        let session = self.abilities.session(caster).unwrap();
        let installment = session.payment_due(self.frame);
        if installment > 0 {
            let counter = session.cost.unwrap().0;
            let house = session.house;
            if !self.can_pay_ability(house, counter, installment) {
                if TRACE {
                    self.trace_entity(
                        self.registry.id(caster),
                        RuleTraceEvent::AbilityDiagnostic {
                            ability: Some(session.ability),
                            kind: AbilityDiagnosticKind::InsufficientFunds,
                        },
                    );
                }
                let payable = session.next_charge_work().saturating_sub(WORK_PER_FRAME);
                let session = self.abilities.session_mut(caster).unwrap();
                session.clock.pause_at(self.frame, payable);
                session.charge_due = None;
                session.waiting_for_charge_funds = true;
                self.abilities.charge_schedule.remove(caster);
                self.abilities
                    .charge_schedule
                    .block((house, counter), caster);
                self.abilities
                    .reject(AbilityDiagnosticKind::InsufficientFunds);
                return;
            }
            self.ability_counter_delta(house, counter, -installment);
            self.abilities.session_mut(caster).unwrap().paid += installment;
        }
        let session = self.abilities.session_mut(caster).unwrap();
        if session.clock.is_complete(self.frame) {
            session.charge_complete = true;
            session.charge_due = None;
            self.abilities.charge_schedule.remove(caster);
            self.abilities.ready.set(Ready {
                due: self.frame,
                caster,
            });
        } else {
            self.schedule_charge(caster);
        }
    }
}
