// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::work_clock::WORK_PER_FRAME;
use engine_schema::ModifierKind;

pub(crate) use crate::operation_charge::ChargeSchedule;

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
            && !session.held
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
                .is_some_and(|s| s.charging() && !s.waiting_for_charge_funds && !s.held)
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
        if self.cast_is_held(session) {
            return;
        }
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
            if self.is_spatial(caster) && self.abilities.session(caster).is_some_and(|s| !s.held) {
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
