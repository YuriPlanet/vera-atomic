// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Derived index of live entities and remaining operation births. The entities
//! and operation records themselves own the state and its canonical hash.

use super::*;

#[derive(Default)]
pub(super) struct ProductCounts(Vec<Option<Box<[u32]>>>);

impl Production {
    pub(crate) fn new(rules: &engine_schema::Rules, houses: usize) -> Self {
        let mut production = Self::default();
        if rules
            .templates()
            .iter()
            .any(|t| t.production_limit.is_some())
        {
            production.limits.0 = rules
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
        if let Some(Some(counts)) = self.production.limits.0.get_mut(product.0 as usize) {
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
        if self.production.limits.0.is_empty() {
            return;
        }
        if let Some(product) = self.rules.abilities[ability.0 as usize].produce_entity {
            self.change_product_count(house, product, delta);
        }
    }

    /// Slots are products, not requests. Different factories, skills and queues
    /// may share a product, including bursts of different sizes.
    pub(crate) fn product_quota(
        &self,
        house: HouseId,
        ability: AbilityId,
    ) -> Option<(TemplateId, u32, u32)> {
        if self.production.limits.0.is_empty() {
            return None;
        }
        let def = &self.rules.abilities[ability.0 as usize];
        let product = def.produce_entity?;
        let limit = self.rules.templates()[product.0 as usize].production_limit?;
        let counts = self.production.limits.0[product.0 as usize].as_ref()?;
        let free = u32::from(limit).saturating_sub(counts[house.0 as usize]);
        Some((product, free, u32::from(def.burst)))
    }

    pub(crate) fn template_product_free(
        &self,
        house: HouseId,
        template: TemplateId,
    ) -> Option<u32> {
        let limit = self.rules.templates()[template.0 as usize].production_limit?;
        let counts = self.production.limits.0[template.0 as usize].as_ref()?;
        Some(u32::from(limit).saturating_sub(counts[house.0 as usize]))
    }

    pub(crate) fn product_order_capacity(&self, house: HouseId, ability: AbilityId) -> usize {
        self.product_quota(house, ability)
            .map_or(MAX_ENTITIES, |(_, free, units)| (free / units) as usize)
    }
}
