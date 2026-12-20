// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! An account is liquid balance plus the redeemable value of its owner's
//! active stores. Stock uses ordinary sparse entity counters, so identity,
//! ownership, destruction and state hashing all have a single authority.
use crate::*;
use engine_schema::Reserve;

impl Sim {
    pub(crate) fn reserve_stores<'a>(
        &'a self,
        house: HouseId,
        r: &'a Reserve,
    ) -> impl Iterator<Item = SlotHandle> + 'a {
        r.stores.iter().enumerate().flat_map(move |(at, tag)| {
            self.entities.entity_tags[tag.0 as usize]
                .iter()
                .flat_map(|bits| bits.iter())
                .filter_map(move |slot| {
                    let e = SlotHandle {
                        slot: slot as u32,
                        generation: self.entities.generations[slot],
                    };
                    (self.owner_slot(e) == Some(house)
                        && !self.topology_blueprint_pending(e)
                        && !r.stores[..at]
                            .iter()
                            .any(|&prev| self.has_tag_slot(SlotTarget::Entity(e), prev)))
                    .then_some(e)
                })
        })
    }

    pub(crate) fn reserve_value(&self, house: HouseId, r: &Reserve) -> i128 {
        self.reserve_stores(house, r)
            .map(|store| {
                r.items
                    .iter()
                    .map(|item| {
                        let units = self
                            .counter_slot(SlotTarget::Entity(store), item.stock)
                            .unwrap_or_default();
                        i128::from(units) * i128::from(item.price)
                    })
                    .sum::<i128>()
            })
            .sum()
    }

    /// A debit uses liquid funds before redeeming whole units. The remaining
    /// difference between the requested balance and backing is cash change.
    pub(crate) fn settle_account(&mut self, house: HouseId, id: CounterId, value: i64) -> i64 {
        let rules = self.rules.clone();
        let Some(r) = rules.counters()[id.0 as usize].reserve.as_ref() else {
            return value;
        };
        let mut need = self.reserve_value(house, r) - i128::from(value);
        if need > 0 {
            let stores: Vec<_> = self.reserve_stores(house, r).collect();
            for store in stores {
                let target = SlotTarget::Entity(store);
                for item in &r.items {
                    let price = i128::from(item.price);
                    let have = self.counter_slot(target, item.stock).unwrap_or_default();
                    let units = i128::from(have).min((need + price - 1) / price);
                    if units == 0 {
                        continue;
                    }
                    self.set_counter(target, item.stock, have - units as i64);
                    need -= units * price;
                    if need <= 0 {
                        return (-need) as i64;
                    }
                }
            }
        }
        (-need) as i64
    }
}
