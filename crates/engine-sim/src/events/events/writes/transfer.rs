// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

type CounterKey = (SlotTarget, CounterId);

enum Debit {
    Counter(usize),
    Tile(usize),
}

struct ProjectedCounter {
    attributable: bool,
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
        retired: &[SlotHandle],
        owner_changes: &[Event],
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
            Write::Transfer(source, target, destination, _, terms) => {
                if let Some((_, id)) = terms.scale {
                    candidates.push(((target, id), *write));
                }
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
        // Add each potential stock cell once. Deposits share the same shadow
        // balances, work cap and rollback boundary as every other transfer.
        let mut accounts = Vec::new();
        for write in &transfers {
            if let Write::Transfer(input, SlotTarget::House(h), id, _, _) = write.op
                && let Some(r) = self.rules.counters()[id.0 as usize].reserve.as_ref()
                && r.items
                    .iter()
                    .any(|item| item.inputs.contains(&input) || item.stock == input)
                && let Err(at) = accounts.binary_search_by_key(&(h, id), |&(key, _)| key)
            {
                let stores: Vec<_> = self
                    .reserve_stores(h, r)
                    .filter(|store| retired.binary_search(store).is_err())
                    .collect();
                for &store in &stores {
                    budget.spend_topology(r.items.len(), write.rule)?;
                    if owner_changes
                        .iter()
                        .any(|e| e.subject == SlotTarget::Entity(store))
                    {
                        return Err((write.rule, DiagnosticKind::InvalidTopology));
                    }
                    for item in &r.items {
                        candidates.push(((SlotTarget::Entity(store), item.stock), *write));
                    }
                }
                accounts.insert(at, ((h, id), stores));
            }
        }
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
                    attributable: true,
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
            ledger[at].attributable = false;
            ledger[at].value = counter.amount as i64;
        }
        transfers.sort_unstable_by_key(|write| {
            (write.target, write.op.field(), preferred_event(write.event))
        });
        for write in transfers {
            let (from, target, destination, factor, terms) = match write.op {
                Write::Transfer(source, target, destination, factor, limit) => (
                    Debit::Counter(index(&ledger, (write.target, source))),
                    target,
                    destination,
                    factor,
                    limit,
                ),
                Write::TileTransfer(resource, cell, destination, factor, limit) => (
                    Debit::Tile(
                        tile_ledger
                            .binary_search_by_key(&(cell, resource), |entry| entry.key)
                            .expect("ledger resource exists"),
                    ),
                    write.target,
                    destination,
                    factor,
                    TransferTerms {
                        limit,
                        share: None,
                        scale: None,
                    },
                ),
                _ => unreachable!("only transfer writes are retained"),
            };
            let to = index(&ledger, (target, destination));
            let (available, debited) = match from {
                Debit::Counter(i) => {
                    if i == to {
                        continue;
                    }
                    let (owner, source) = ledger[i].key;
                    (
                        i128::from(ledger[i].value)
                            - i128::from(self.rules.counters()[source.0 as usize].min),
                        (owner == target).then_some(source),
                    )
                }
                Debit::Tile(i) => (i128::from(tile_ledger[i].value), None),
            };
            let factor = i128::from(factor);
            let shared = self.route_cargo_space(target, destination, debited, factor, |id| {
                ledger
                    .binary_search_by_key(&(target, id), |entry| entry.key)
                    .ok()
                    .map(|i| ledger[i].value)
                    .or_else(|| self.damage.stage_counter(target, id))
            });
            let origin = ledger[to].origin;
            ledger[to].attributable &= origin.rule == write.rule
                && origin.event.subject == write.event.subject
                && matches!(write.op, Write::Transfer(..));
            if let Debit::Counter(i) = from {
                ledger[i].attributable = false;
            }
            let free = i128::from(self.rules.counters()[destination.0 as usize].max)
                - i128::from(ledger[to].value);
            // Share applies to still spendable units before conversion, never to the recipient credit.
            let portion = terms
                .share
                .map_or(available, |q| (available * i128::from(q)) >> 32);
            let offered = portion.min(terms.limit.map_or(i128::MAX, i128::from));
            // Carry belongs to the destination account, never to a vehicle. Only
            // the integral credit must fit. Bound quantity BEFORE multiplying.
            let carry = terms.scale.map(|(scale, id)| {
                let at = index(&ledger, (target, id));
                (at, i128::from(ledger[at].value), factor * i128::from(scale))
            });
            let capacity = match carry {
                Some(_) if free <= 0 => 0,
                Some((_, prior, unit)) => (((free + 1) << 32) - 1 - prior) / unit,
                None => free / factor,
            };
            let mut amount = offered.min(capacity).min(shared);
            let mut loss = 0;
            let mut prepaid = false;
            if let (Debit::Counter(i), SlotTarget::House(house)) = (&from, target)
                && let Some(r) = self.rules.counters()[destination.0 as usize]
                    .reserve
                    .as_ref()
                && let Some(item) = r.items.iter().find(|item| {
                    item.inputs.contains(&ledger[*i].key.1) || item.stock == ledger[*i].key.1
                })
            {
                let at = accounts
                    .binary_search_by_key(&(house, destination), |&(key, _)| key)
                    .expect("planned stores");
                let stores = &accounts[at].1;
                if stores.is_empty() {
                    continue;
                }
                // Relocating backing within one account releases no new funds.
                // Its previous slot may retire after this transaction.
                prepaid = item.stock == ledger[*i].key.1;
                if prepaid {
                    let SlotTarget::Entity(source) = write.target else {
                        unreachable!()
                    };
                    if self.owner_slot(source) != Some(house)
                        || !r
                            .stores
                            .iter()
                            .any(|&tag| self.has_tag_slot(write.target, tag))
                    {
                        continue;
                    }
                    amount = offered;
                }
                let mut space = 0;
                let mut remaining = amount;
                for &store in stores {
                    budget.spend_topology(r.items.len(), write.rule)?;
                    let target = SlotTarget::Entity(store);
                    if prepaid && write.target == target {
                        continue;
                    }
                    let used: i128 = r
                        .items
                        .iter()
                        .map(|item| i128::from(ledger[index(&ledger, (target, item.stock))].value))
                        .sum();
                    let available = (i128::from(r.capacity) - used).max(0);
                    space += available;
                    let units = remaining.min(available);
                    let stock = index(&ledger, (target, item.stock));
                    ledger[stock].attributable = false;
                    ledger[stock].value += units as i64;
                    remaining -= units;
                    if space >= offered {
                        break;
                    }
                }
                amount -= remaining;
                // Never discard because of a monetary ceiling or a transfer limit.
                if !prepaid && r.overflow == engine_schema::Overflow::Discard {
                    loss = (offered - space).max(0);
                }
            }
            let debit = match from {
                Debit::Counter(i) => &mut ledger[i].value,
                Debit::Tile(i) => &mut tile_ledger[i].value,
            };
            *debit = (i128::from(*debit) - amount - loss) as i64;
            if !prepaid {
                let credit = if let Some((at, prior, unit)) = carry {
                    let bits = prior + amount * unit;
                    ledger[at].value = (bits & i128::from(u32::MAX)) as i64;
                    ledger[at].attributable = false;
                    bits >> 32
                } else {
                    amount * factor
                };
                ledger[to].value = (i128::from(ledger[to].value) + credit) as i64;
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
                        prior: Some(entry.before),
                        attributable: entry.attributable,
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
