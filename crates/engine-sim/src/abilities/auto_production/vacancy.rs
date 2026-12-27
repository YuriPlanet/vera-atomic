// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Service deadlines wake existing automatic mounts. An occupied slot is never a job.
use super::*;
use crate::operation_store::TriggerContext;
use engine_schema::QueueManagerId;

impl Sim {
    /// One heap key per host, derived only from its future vacancies.
    pub(crate) fn index_vacancy_deadline(&mut self, host: SlotHandle) {
        let next = self
            .entities
            .service_hosts
            .get(host.slot)
            .into_iter()
            .flat_map(|s| &s.slots)
            .filter_map(|s| s.rebuild_due)
            .filter(|&due| due > self.frame)
            .min();
        if let Some(due) = next {
            self.auto_production
                .vacancies
                .set(EntityDeadline { owner: host, due });
        } else {
            self.auto_production.vacancies.remove(host);
        }
    }

    pub(crate) fn pending_vacancy(
        &self,
        host: SlotHandle,
        queue: QueueManagerId,
        index: u16,
        due: u64,
    ) -> bool {
        self.is_alive_slot(host)
            && due <= self.frame
            && self
                .entities
                .service_hosts
                .get(host.slot)
                .filter(|s| s.queue == queue.0)
                .and_then(|s| s.slots.get(usize::from(index)))
                .is_some_and(|slot| slot.rebuild_due == Some(due))
    }

    pub(super) fn fill_due_vacancies<const TRACE: bool>(
        &mut self,
        mount: Mount,
        budget: &mut usize,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        let host = mount.factory;
        let Some(owner) = self.owner_slot(host) else {
            return;
        };
        let Some((queue, rule)) = self.controlled_service(host) else {
            return;
        };
        if self.entities.service_hosts.get(host.slot).is_none() {
            let state = self.take_service_state(host, queue);
            self.entities.service_hosts.insert(host.slot, state);
        }
        let count = self.rules.queue_managers[queue.0 as usize]
            .exit_offsets
            .len();
        for i in 0..count {
            if self.owner_slot(host) != Some(owner) || !self.is_spatial(host) {
                break;
            }
            if *fused {
                self.auto_production.wake_local(host);
                break;
            }
            let Some(due) = self
                .entities
                .service_hosts
                .get(host.slot)
                .and_then(|s| s.slots.get(i))
                .filter(|slot| slot.in_flight.is_none())
                .and_then(|slot| slot.rebuild_due)
                .filter(|&d| d <= self.frame)
            else {
                continue;
            };
            let trigger = TriggerContext::Vacancy {
                host,
                index: i as u16,
                due,
            };
            let Some(candidate) = self.queue_candidate(host, mount.ability, trigger) else {
                continue;
            };
            // The last birth may have changed both the condition and wallet.
            let payment = self.rules.abilities[mount.ability.0 as usize]
                .costs()
                .first()
                .map(|cost| (candidate.payer, *cost));
            match self.auto_gate(mount, owner, payment, budget) {
                Ok(true) => {}
                Ok(false) => break,
                Err(()) => {
                    self.auto_production.wake_local(host);
                    *budget = 0;
                    break;
                }
            }
            let operation = if rule.queue_vacancies {
                let Some(ticket) = self.admit_candidate(host, mount.ability, candidate) else {
                    continue;
                };
                ticket.operation
            } else {
                if self.cast_ids_left() == 0 {
                    break;
                }
                let (_, op) = self.begin_direct_cast(
                    host.into(),
                    owner,
                    mount.ability,
                    candidate.payer,
                    trigger,
                    // Queue-free service vacancies are instantaneous by contract.
                    0,
                );
                if let Some(cost) = candidate.cost {
                    self.debit_installments(*self.operation_store.record(op), 0, cost.amount);
                }
                op
            };
            self.entities
                .service_hosts
                .get_mut(host.slot)
                .expect("live host")
                .slots[i]
                .in_flight = Some(operation);
            if !rule.queue_vacancies {
                self.run_instant_cast::<TRACE>(operation, derived, fused);
            }
            self.drain_operation_counters::<TRACE>(derived, fused);
        }
    }
}
