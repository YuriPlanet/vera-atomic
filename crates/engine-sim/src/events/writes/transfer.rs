// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

type CounterKey = (SlotTarget, CounterId);

struct ProjectedCounter {
    key: CounterKey,
    before: i64,
    value: i64,
    origin: PendingWrite,
}

fn preferred(event: Event) -> (bool, Option<HouseId>, bool, Option<SlotHandle>) {
    (
        event.caster_house.is_none(),
        event.caster_house,
        event.source.is_none(),
        event.source,
    )
}

impl Sim {
    /// Resolve ordinary counter writes first, then allocate transfers in canonical
    /// key order against one private ledger. No world state is changed here.
    pub(in crate::events) fn prepare_transfers(
        &self,
        writes: &mut Vec<PendingWrite>,
        budget: &mut DerivedBudget,
        firepower: Option<i64>,
    ) -> BucketResult {
        let mut candidates: Vec<(CounterKey, PendingWrite)> = Vec::new();
        let mut transfers = Vec::new();
        let mut counters = Vec::new();
        writes.retain(|write| match write.op {
            Write::Counter(id, _) => {
                candidates.push(((write.target, id), *write));
                counters.push(*write);
                false
            }
            Write::Transfer(source, target, destination, _, _) => {
                candidates.push(((write.target, source), *write));
                candidates.push(((target, destination), *write));
                transfers.push(*write);
                false
            }
            _ => true,
        });
        candidates.sort_unstable_by_key(|(key, write)| (*key, preferred(write.event)));
        candidates.dedup_by_key(|(key, _)| *key);
        let mut ledger: Vec<_> = candidates
            .into_iter()
            .map(|(key, origin)| {
                let before = self
                    .damage
                    .stage_counter(key.0, key.1)
                    .or_else(|| self.counter_slot(key.0, key.1))
                    .expect("validated transfer counter target");
                ProjectedCounter {
                    key,
                    before,
                    value: before,
                    origin,
                }
            })
            .collect();
        let index = |ledger: &[ProjectedCounter], key| {
            ledger
                .binary_search_by_key(&key, |entry| entry.key)
                .expect("ledger key exists")
        };
        for write in counters {
            let Write::Counter(id, counter) = write.op else {
                unreachable!()
            };
            let at = index(&ledger, (write.target, id));
            ledger[at].value = counter.amount as i64;
        }
        transfers
            .sort_unstable_by_key(|write| (write.target, write.op.field(), preferred(write.event)));
        for write in transfers {
            let Write::Transfer(source, target, destination, factor, limit) = write.op else {
                unreachable!()
            };
            let from = index(&ledger, (write.target, source));
            let to = index(&ledger, (target, destination));
            if from == to {
                continue;
            }
            let source_min = self.rules.counters()[source.0 as usize].min;
            let destination_max = self.rules.counters()[destination.0 as usize].max;
            let available = i128::from(ledger[from].value) - i128::from(source_min);
            let space = i128::from(destination_max) - i128::from(ledger[to].value);
            let amount = available
                .min(space / i128::from(factor))
                .min(limit.map_or(i128::MAX, i128::from));
            debug_assert!(amount >= 0 && factor > 0);
            ledger[from].value = (i128::from(ledger[from].value) - amount) as i64;
            ledger[to].value = (i128::from(ledger[to].value) + amount * i128::from(factor)) as i64;
        }
        for entry in ledger {
            if entry.before == entry.value {
                continue;
            }
            budget.reserve(entry.origin.rule)?;
            writes.push(PendingWrite {
                target: entry.key.0,
                op: Write::Counter(
                    entry.key.1,
                    CounterWrite {
                        amount: i128::from(entry.value),
                        set: None,
                    },
                ),
                ..entry.origin
            });
        }
        writes.sort_unstable_by_key(|write| {
            (
                write.target,
                write.op.field(),
                if matches!(write.op, Write::Damage(..)) {
                    damage_group(write, firepower)
                } else {
                    (None, None, None)
                },
            )
        });
        Ok(())
    }
}
