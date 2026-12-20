// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Overflow {
    #[default]
    Retain,
    Discard,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReserveItem {
    pub stock: CounterId,
    pub price: u32,
    pub inputs: Vec<CounterId>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Reserve {
    pub stores: Vec<TagId>,
    pub capacity: u32,
    pub items: Vec<ReserveItem>,
    pub overflow: Overflow,
    pub follow_transform: bool,
}

impl TypedTables {
    pub(crate) fn invalid_reserve(&self) -> Option<usize> {
        let mut stocks = BTreeSet::new();
        let mut sources = BTreeSet::new();
        let entity = |id: CounterId| {
            self.counters
                .get(id.0 as usize)
                .filter(|c| c.scope == Scope::Entity && c.min == 0)
        };
        for (i, def) in self.counters.iter().enumerate() {
            let Some(r) = &def.reserve else { continue };
            let mut tags = BTreeSet::new();
            let mut inputs = BTreeSet::new();
            if def.scope != Scope::House
                || def.min != 0
                || r.stores.is_empty()
                || r.stores
                    .iter()
                    .any(|t| t.0 as usize >= self.tag_count || !tags.insert(t))
                || r.items.is_empty()
                || r.items.iter().any(|item| {
                    item.price == 0
                        || item.inputs.is_empty()
                        || !stocks.insert(item.stock)
                        || sources.contains(&item.stock)
                        || entity(item.stock)
                            .is_none_or(|c| c.initial != 0 || c.max < i64::from(r.capacity))
                        || item.inputs.iter().any(|id| {
                            sources.insert(*id);
                            entity(*id).is_none() || !inputs.insert(*id) || stocks.contains(id)
                        })
                })
            {
                return Some(i);
            }
        }
        None
    }
}
