// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! One quota row per limited product. Reservations always count. Live totals
//! are derived, lifetime totals survive product destruction and are hashed.

use super::*;

#[derive(Default)]
pub(super) struct ProductCounts {
    rows: Vec<Option<Box<[u32]>>>,
    cumulative: Vec<usize>,
}

impl ProductCounts {
    pub(super) fn hash(&self, h: &mut hash::Fnv) {
        // Rules fix both dimensions and order. O(cumulative products × houses).
        for &i in &self.cumulative {
            for &count in self.rows[i].as_deref().expect("limited product") {
                h.u32(count);
            }
        }
    }
}

impl Production {
    pub(crate) fn new(rules: &engine_schema::Rules, houses: usize) -> Self {
        let mut production = Self::default();
        if rules
            .templates()
            .iter()
            .any(|t| t.production_limit.is_some())
        {
            production.limits.cumulative = rules
                .templates()
                .iter()
                .enumerate()
                .filter_map(|(i, t)| t.production_limit.is_some_and(|n| n < 0).then_some(i))
                .collect();
            production.limits.rows = rules
                .templates()
                .iter()
                .map(|t| {
                    t.production_limit
                        .map(|_| vec![0; houses].into_boxed_slice())
                })
                .collect();
        }
        production
    }
}

impl Sim {
    pub(crate) fn change_product_count(&mut self, house: HouseId, product: TemplateId, delta: i32) {
        if self.rules.templates()[product.0 as usize]
            .production_limit
            .is_some_and(|n| n > 0)
        {
            self.adjust_quota(house, product, delta);
        }
    }

    pub(super) fn record_production(&mut self, house: HouseId, product: TemplateId) {
        if self.rules.templates()[product.0 as usize]
            .production_limit
            .is_some_and(|n| n < 0)
        {
            self.adjust_quota(house, product, 1);
        }
    }

    fn adjust_quota(&mut self, house: HouseId, product: TemplateId, delta: i32) {
        if let Some(Some(counts)) = self.production.limits.rows.get_mut(product.0 as usize) {
            let count = &mut counts[house.0 as usize];
            *count = count
                .checked_add_signed(delta)
                .expect("unbalanced product index");
            if delta < 0 {
                self.auto_production.wake(house);
            }
        }
    }

    pub(crate) fn change_reserved_products(
        &mut self,
        house: HouseId,
        ability: AbilityId,
        delta: i32,
    ) {
        if self.production.limits.rows.is_empty() {
            return;
        }
        if let Some(product) = self.rules.abilities[ability.0 as usize].produce_entity {
            self.adjust_quota(house, product, delta);
        }
    }

    /// Slots are products, not requests. Different factories, skills and queues
    /// may share a product, including bursts of different sizes.
    pub(crate) fn product_quota(
        &self,
        house: HouseId,
        ability: AbilityId,
    ) -> Option<(TemplateId, u32, u32)> {
        if self.production.limits.rows.is_empty() {
            return None;
        }
        let def = &self.rules.abilities[ability.0 as usize];
        let product = def.produce_entity?;
        let free = self.template_product_free(house, product)?;
        Some((product, free, u32::from(def.burst)))
    }

    pub(crate) fn template_product_free(
        &self,
        house: HouseId,
        template: TemplateId,
    ) -> Option<u32> {
        let limit = self.rules.templates()[template.0 as usize].production_limit?;
        let counts = self.production.limits.rows[template.0 as usize].as_ref()?;
        Some(u32::from(limit.unsigned_abs()).saturating_sub(counts[house.0 as usize]))
    }

    pub(crate) fn product_order_capacity(&self, house: HouseId, ability: AbilityId) -> usize {
        self.product_quota(house, ability)
            .map_or(MAX_ENTITIES, |(_, free, units)| (free / units) as usize)
    }
}
