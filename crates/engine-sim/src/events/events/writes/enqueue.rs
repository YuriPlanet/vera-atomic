// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    /// Reserve queue and escrow capacity using the shared bucket pre-state.
    /// Append accepted costs as ordinary counter deltas before write merging.
    pub(in crate::events_domain::events) fn prepare_enqueues(
        &self,
        writes: &mut Vec<PendingWrite>,
        blocked: &[SlotHandle],
    ) -> BucketResult {
        let mut candidates = Vec::new();
        let mut conflict = None;
        writes.retain(|write| {
            let (SlotTarget::Entity(factory), Write::Enqueue(ability, _)) =
                (write.target, write.op)
            else {
                return true;
            };
            if blocked.binary_search(&factory).is_ok() {
                conflict = Some(conflict.map_or(write.rule, |previous: EffectOrigin| {
                    previous.min(write.rule)
                }));
            } else if let (Some(candidate), Some((key, used, capacity))) = (
                self.queue_candidate(
                    factory,
                    ability,
                    crate::operation_store::TriggerContext::Enqueue,
                ),
                self.production_slots(factory, ability),
            ) {
                candidates.push((key, factory, ability, candidate, used, capacity, *write));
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
            .filter_map(|entry| {
                entry
                    .3
                    .cost
                    .and_then(|cost| entry.3.payer.map(|payer| (payer.target(), cost.counter)))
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
        let mut lane = None;
        let mut reserved = 0usize;
        for (key, factory, ability, candidate, used, capacity, write) in candidates {
            if lane != Some(key) {
                lane = Some(key);
                reserved = 0;
            }
            if global == 0 || used.saturating_add(reserved) >= capacity {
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
            if let Some(cost) = candidate.cost {
                let target = candidate.payer.expect("validated paid operation").target();
                let i = keys
                    .binary_search(&(target, cost.counter))
                    .expect("cost key exists");
                if !self.operation_balance_allows(cost.counter, balances[i].1, cost.amount) {
                    continue;
                }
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
            writes.push(PendingWrite {
                target: SlotTarget::Entity(factory),
                op: Write::Enqueue(ability, Some(candidate)),
                ..write
            });
            if let Some((i, units)) = claim {
                claims[i] += units;
            }
            reserved += 1;
            global -= 1;
        }
        Ok(())
    }
}
