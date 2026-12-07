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

struct ProjectedTile {
    key: (CellCoord, TileResourceId),
    before: i64,
    value: i64,
    origin: PendingWrite,
}

impl Sim {
    /// Resolve ordinary counter writes first, then allocate transfers in canonical
    /// key order against one private ledger. No world state is changed here.
    pub(in crate::events_domain::events) fn prepare_transfers(
        &self,
        writes: &mut Vec<PendingWrite>,
        budget: &mut DerivedBudget,
        firepower: Option<i64>,
    ) -> BucketResult {
        let mut candidates: Vec<(CounterKey, PendingWrite)> = Vec::new();
        let mut transfers = Vec::new();
        let mut counters = Vec::new();
        let mut tiles = Vec::new();
        let mut tile_adds = Vec::new();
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
            Write::TileTransfer(resource, cell, destination, _, _) => {
                candidates.push(((write.target, destination), *write));
                tiles.push(((cell, resource), *write));
                transfers.push(*write);
                false
            }
            Write::TileAdd(resource, cell, _) => {
                tiles.push(((cell, resource), *write));
                tile_adds.push(*write);
                false
            }
            _ => true,
        });
        candidates.sort_unstable_by_key(|(key, write)| (*key, preferred_event(write.event)));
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
        tiles.sort_unstable_by_key(|(key, write)| (*key, preferred_event(write.event)));
        tiles.dedup_by_key(|(key, _)| *key);
        let mut tile_ledger: Vec<_> = tiles
            .into_iter()
            .map(|(key, origin)| {
                let before = self.tile_resources.amount(key.0, key.1).unwrap_or(0);
                ProjectedTile {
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
        transfers.sort_unstable_by_key(|write| {
            (write.target, write.op.field(), preferred_event(write.event))
        });
        for write in transfers {
            match write.op {
                Write::Transfer(source, target, destination, factor, limit) => {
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
                    ledger[to].value =
                        (i128::from(ledger[to].value) + amount * i128::from(factor)) as i64;
                }
                Write::TileTransfer(resource, cell, destination, factor, limit) => {
                    let from = tile_ledger
                        .binary_search_by_key(&(cell, resource), |entry| entry.key)
                        .expect("ledger resource exists");
                    let to = index(&ledger, (write.target, destination));
                    let destination_max = self.rules.counters()[destination.0 as usize].max;
                    let available = i128::from(tile_ledger[from].value);
                    let space = i128::from(destination_max) - i128::from(ledger[to].value);
                    let amount = available
                        .min(space / i128::from(factor))
                        .min(limit.map_or(i128::MAX, i128::from));
                    debug_assert!(amount >= 0 && factor > 0);
                    tile_ledger[from].value = (available - amount) as i64;
                    ledger[to].value =
                        (i128::from(ledger[to].value) + amount * i128::from(factor)) as i64;
                }
                _ => unreachable!("only transfer writes are retained"),
            }
        }
        // Transfers use the shared pre-state; additions cannot be harvested
        // until a later event. Additions to a key are merged before clamping.
        for write in tile_adds {
            let Write::TileAdd(resource, cell, amount) = write.op else {
                unreachable!()
            };
            let at = tile_ledger
                .binary_search_by_key(&(cell, resource), |entry| entry.key)
                .expect("ledger resource exists");
            let capacity = self.rules.tile_resources[resource.0 as usize].capacity;
            tile_ledger[at].value = i128::from(tile_ledger[at].value)
                .saturating_add(amount)
                .min(i128::from(capacity)) as i64;
        }
        let removed = tile_ledger
            .iter()
            .filter(|entry| entry.before > 0 && entry.value == 0)
            .count();
        let added = tile_ledger
            .iter()
            .filter(|entry| entry.before == 0 && entry.value > 0)
            .count();
        if self.tile_resources.len() - removed + added > crate::MAX_ACTIVE_TILE_RESOURCES {
            let origin = tile_ledger
                .iter()
                .filter(|entry| entry.before == 0 && entry.value > 0)
                .map(|entry| entry.origin.rule)
                .min()
                .expect("new resource exceeds quota");
            return Err((origin, DiagnosticKind::TileCapacityLimit));
        }
        for entry in &tile_ledger {
            if entry.before == 0
                && entry.value > 0
                && self
                    .frame
                    .checked_add(self.rules.tile_resources[entry.key.1.0 as usize].interval)
                    .is_none()
            {
                return Err((entry.origin.rule, DiagnosticKind::InvalidTopology));
            }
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
        for entry in tile_ledger {
            if entry.before != entry.value {
                budget.reserve(entry.origin.rule)?;
                writes.push(PendingWrite {
                    op: Write::TileSet(entry.key.1, entry.key.0, entry.value),
                    ..entry.origin
                });
            }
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
