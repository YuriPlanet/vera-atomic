// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Manual orders cross only explicitly authorized, active, one-hop edges.
//! The original order goes through its own complete validation first.

use super::*;
use engine_schema::LinkOrders;

impl DataLinks {
    pub(crate) fn observe_orders(&mut self, entities: &[SlotHandle]) {
        if self.collecting_orders {
            self.order_sources
                .extend(entities.iter().copied().filter(|id| {
                    self.sources
                        .get(id.slot)
                        .is_some_and(|members| !members.is_empty())
                }));
        }
    }
}

impl Sim {
    /// Generation and ownership are checked on both ends. Reverse lists can
    /// have multiple edges to one receiver and are swap-removed on loss.
    pub(crate) fn order_children(
        &self,
        house: HouseId,
        kind: LinkOrders,
        sources: impl Iterator<Item = SlotHandle>,
        work: &mut usize,
    ) -> Result<Vec<EntityId>, ()> {
        let links = &self.entities.data_links;
        let mut result = Vec::new();
        for source in sources {
            if self.owner_slot(source) != Some(house) || !self.is_spatial(source) {
                continue;
            }
            let Some(refs) = links.sources.get(source.slot) else {
                continue;
            };
            if *work < refs.len() {
                *work = 0;
                return Err(());
            }
            *work -= refs.len();
            for &(child, index) in refs {
                let Some(link) = links
                    .children
                    .get(child.slot)
                    .and_then(|c| c.links.get(index))
                else {
                    continue;
                };
                if link.source == source
                    && link.active
                    && link.reverse_index.is_some()
                    && self.rules.data_links[link.id.0 as usize]
                        .forward
                        .permits(kind)
                    && self.owner_slot(child) == Some(house)
                    && self.is_spatial(child)
                    && !self.is_attachment(child)
                    && self.check_link_conditions(source, child, link.id, work)?
                    && let Some(id) = self.registry.id(child)
                {
                    result.push(id);
                }
            }
        }
        result.sort_unstable();
        result.dedup();
        Ok(result)
    }

    pub(crate) fn manual_order(
        &mut self,
        house: HouseId,
        ids: &[EntityId],
        kind: LinkOrders,
        issue: impl Fn(&mut Self, &[SlotHandle]),
    ) {
        let mut entities = self.movement_entities(ids);
        if !self.event_rules.forwarded_orders.permits(kind) {
            issue(self, &entities);
            return;
        }
        self.entities.data_links.collecting_orders = true;
        issue(self, &entities);
        self.entities.data_links.collecting_orders = false;
        let mut sources = std::mem::take(&mut self.entities.data_links.order_sources);
        if sources.is_empty() {
            self.entities.data_links.order_sources = sources;
            return;
        }
        sources.sort_unstable();
        sources.dedup();
        let mut work = self.operation_store.admission_work[house.0 as usize];
        let children = self.order_children(house, kind, sources.iter().copied(), &mut work);
        self.operation_store.admission_work[house.0 as usize] = work;
        sources.clear();
        self.entities.data_links.order_sources = sources;
        let Ok(children) = children else {
            self.reject_ability(AbilityDiagnosticKind::AdmissionWorkLimit);
            return;
        };
        if children.is_empty() {
            return;
        }
        entities.sort_unstable();
        for child in children {
            if let Some(receiver) = self.registry.get(child)
                && !self.orders_blocked(receiver)
                && entities.binary_search(&receiver).is_err()
            {
                issue(self, &[receiver]);
            }
        }
    }
}
