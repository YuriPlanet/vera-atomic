// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceOp {
    EntityCounter(CounterId),
    PublicTimer(EventId, CounterId),
}
impl UiBindingDef {
    pub fn valid_clock(&self, tables: &TypedTables) -> bool {
        let Some(SourceOp::PublicTimer(id, stock)) = self.source else {
            return true;
        };
        self.visual_slot.is_none()
            && tables
                .events
                .get(id.0 as usize)
                .is_some_and(|e| e.global && e.event == EventOp::CustomSignal(id))
            && tables
                .counters
                .get(stock.0 as usize)
                .is_some_and(|c| c.scope == crate::Scope::House && c.max > 0 && c.min == 0)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct UiBindingDef {
    pub source: Option<SourceOp>,
    pub visual_slot: Option<UiSlotId>,
}
