// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    CastActor,
    operation_store::{OperationRecord, PayerAccount, TriggerContext},
    production::{ProductionCandidate, QueueKey},
};

#[derive(Clone, Copy)]
pub(in crate::events_domain::events) enum Request {
    Queue,
    Admitted(ProductionCandidate),
    Direct(HouseId, Option<PayerAccount>, u64),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Capacity {
    Lane(QueueKey),
    Direct(CastActor, AbilityId),
}

#[derive(Clone, Copy)]
struct Claim {
    request: Request,
    initiator_house: HouseId,
    debit: Option<PayerAccount>,
}
impl Sim {
    pub(super) fn commit_request(
        &mut self,
        target: SlotTarget,
        id: AbilityId,
        request: Request,
        bucket: Option<Bucket>,
    ) {
        let operation = match request {
            Request::Admitted(candidate) => {
                let SlotTarget::Entity(factory) = target else {
                    unreachable!()
                };
                self.enqueue_prepaid(factory, id, candidate)
                    .expect("admitted production")
                    .1
            }
            Request::Direct(house, payer, duration) => {
                let actor = CastActor::from_target(target).expect("checked direct subject");
                self.begin_direct_cast(actor, house, id, payer, TriggerContext::Enqueue, duration)
                    .1
            }
            Request::Queue => unreachable!("unprepared queue"),
        };
        if let Some(Bucket::Watch(origin, Some(watch))) = bucket {
            let house = self.operation_store.record(operation).initiator_house;
            let source = CastActor::from_target(target).and_then(CastActor::entity);
            self.watches
                .as_mut()
                .expect("active watch")
                .receipts
                .accept(operation, watch, origin, house, source);
        }
    }

    /// Reserve queue and escrow capacity using the shared bucket pre-state.
    /// Append accepted costs as ordinary counter deltas before write merging.
    pub(in crate::events_domain::events) fn prepare_enqueues(
        &self,
        writes: &mut Vec<PendingWrite>,
        blocked: &[SlotHandle],
    ) -> BucketResult {
        let mut candidates = Vec::new();
        let mut conflict = None;
        let mut withdrawn = Vec::new();
        if writes
            .iter()
            .any(|w| matches!(w.op, Write::Enqueue(_, Request::Direct(..))))
        {
            withdrawn.extend(writes.iter().filter_map(|w| match (w.target, w.op) {
                (SlotTarget::House(h), Write::Tag(t, false)) => Some((h, t)),
                _ => None,
            }));
            withdrawn.sort_unstable();
        }
        writes.retain(|write| {
            let Write::Enqueue(ability, request) = write.op else {
                return true;
            };
            if let SlotTarget::Entity(e) = write.target
                && blocked.binary_search(&e).is_ok()
            {
                conflict = Some(conflict.map_or(write.rule, |previous: EffectOrigin| {
                    previous.min(write.rule)
                }));
                return false;
            }
            match (write.target, request) {
                (SlotTarget::Entity(factory), Request::Queue) => {
                    if let (Some(candidate), Some((key, used, capacity))) = (
                        self.queue_candidate(factory, ability, TriggerContext::Enqueue),
                        self.production_slots(factory, ability),
                    ) {
                        let claim = Claim {
                            request: Request::Admitted(candidate),
                            initiator_house: candidate.initiator_house,
                            debit: candidate.cost.and(candidate.payer),
                        };
                        candidates.push((
                            Capacity::Lane(key),
                            CastActor::Entity(factory),
                            ability,
                            claim,
                            used,
                            capacity,
                            *write,
                        ));
                    }
                }
                (target, Request::Direct(house, payer, _)) => {
                    let def = &self.rules.abilities[ability.0 as usize];
                    if def
                        .activation
                        .grant_tag
                        .is_some_and(|t| withdrawn.binary_search(&(house, t)).is_ok())
                    {
                        return false;
                    }
                    let actor = CastActor::from_target(target).expect("checked direct subject");
                    let claim = Claim {
                        request,
                        initiator_house: house,
                        debit: OperationRecord::upfront_cost(def.payment.first()).and(payer),
                    };
                    candidates.push((
                        Capacity::Direct(actor, ability),
                        actor,
                        ability,
                        claim,
                        0,
                        1,
                        *write,
                    ));
                }
                _ => unreachable!(),
            }
            false
        });
        if let Some(origin) = conflict {
            return Err((origin, DiagnosticKind::InvalidTopology));
        }
        if candidates.is_empty() {
            return Ok(());
        }
        // IDs of event rules never decide which request wins.
        candidates.sort_unstable_by_key(|entry| {
            (entry.0, entry.1, entry.2, preferred_event(entry.6.event))
        });
        let mut keys: Vec<_> = candidates
            .iter()
            .flat_map(|entry| {
                entry.3.debit.into_iter().flat_map(|payer| {
                    self.bill(entry.2, entry.3.initiator_house, payer)
                        .map(|(p, c)| (p.target(), c.counter))
                })
            })
            .collect();
        keys.sort_unstable();
        keys.dedup();
        let mut balances: Vec<_> = keys
            .iter()
            .map(|&(target, counter)| {
                let old = self
                    .damage
                    .stage_counter(target, counter)
                    .or_else(|| self.counter_slot(target, counter))
                    .expect("validated production counter");
                (i128::from(old), i128::from(old), None::<i64>)
            })
            .collect();
        for write in writes.iter() {
            if let Write::Counter(counter, delta) = write.op
                && let Ok(i) = keys.binary_search(&(write.target, counter))
            {
                balances[i].1 += delta.amount;
                if let Some(value) = delta.set {
                    balances[i].2 = Some(value);
                }
            }
        }
        for (i, balance) in balances.iter_mut().enumerate() {
            let def = &self.rules.counters()[keys[i].1.0 as usize];
            let projected =
                balance.1 - balance.0 + i128::from(balance.2.unwrap_or(balance.0 as i64));
            balance.1 = balance
                .0
                .min(projected.clamp(i128::from(def.min), i128::from(def.max)));
        }
        // Different lanes can compete for the same house product in this bucket.
        // Only accepted requests reserve slots, in the same order as escrow.
        let mut products: Vec<_> = candidates
            .iter()
            .filter_map(|entry| {
                let house = entry.3.initiator_house;
                self.product_quota(house, entry.2)
                    .map(|(product, _, _)| (house, product))
            })
            .collect();
        products.sort_unstable();
        products.dedup();
        let mut claims = vec![0u32; products.len()];
        let mut global = self.production_global_slots();
        let mut cast_ids = self.cast_ids_left();
        let mut lane = None;
        let mut reserved = 0usize;
        for (key, actor, ability, candidate, used, capacity, write) in candidates {
            if lane != Some(key) {
                lane = Some(key);
                reserved = 0;
            }
            let queued = matches!(key, Capacity::Lane(_));
            if (if queued { global == 0 } else { cast_ids == 0 })
                || used.saturating_add(reserved) >= capacity
            {
                continue;
            }
            let house = candidate.initiator_house;
            let claim = if let Some((product, free, units)) = self.product_quota(house, ability) {
                let i = products
                    .binary_search(&(house, product))
                    .expect("quota candidate");
                if claims[i] + units > free {
                    continue;
                }
                Some((i, units))
            } else {
                None
            };
            if let Some(payer) = candidate.debit {
                let debits = || {
                    self.bill(ability, house, payer).map(|(p, c)| {
                        let target = p.target();
                        let i = keys
                            .binary_search(&(target, c.counter))
                            .expect("cost key exists");
                        (i, target, c)
                    })
                };
                if debits().any(|(i, _, c)| {
                    !self.operation_balance_allows(c.counter, balances[i].1, c.amount)
                }) {
                    continue;
                }
                for (i, target, cost) in debits() {
                    balances[i].1 -= i128::from(cost.amount);
                    writes.push(PendingWrite {
                        target,
                        op: Write::Counter(
                            cost.counter,
                            CounterWrite {
                                prior: None,
                                attributable: false,
                                amount: -i128::from(cost.amount),
                                set: None,
                            },
                        ),
                        ..write
                    });
                }
            }
            writes.push(PendingWrite {
                target: actor.target(),
                op: Write::Enqueue(ability, candidate.request),
                ..write
            });
            if let Some((i, units)) = claim {
                claims[i] += units;
            }
            reserved += 1;
            if queued {
                global -= 1;
            } else {
                cast_ids -= 1;
            }
            // A tracked root has one request. VisitOwned supplies alternative
            // executors in canonical order. Only a fully admitted one wins.
            if matches!(write.event.bucket, Some(Bucket::Watch(_, Some(_)))) {
                break;
            }
        }
        Ok(())
    }
}
