// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceOp {
    EntityCounter(CounterId),
    /// One reset of a mounted or house-wide ability. The stock authorizes
    /// visibility and reports readiness. Entity clocks use an indexed tag.
    PublicTimer(AbilityId, u8, CounterId, Option<TagId>),
}

impl UiBindingDef {
    pub fn valid_clock(&self, tables: &TypedTables) -> bool {
        let Some(SourceOp::PublicTimer(ability, ordinal, stock, tag)) = self.source else {
            return true;
        };
        let Some(def) = tables.abilities.get(ability.0 as usize) else {
            return false;
        };
        let Some((actor, signal, total)) = std::num::NonZeroU8::new(ordinal)
            .and_then(|n| def.observable_reset(&tables.cast_steps, n))
        else {
            return false;
        };
        let Some(counter) = tables.counters.get(stock.0 as usize) else {
            return false;
        };
        let Some(event) = tables.events.get(signal.0 as usize) else {
            return false;
        };
        if self.visual_slot.is_some()
            || total == 0
            || counter.min != 0
            || counter.max <= 0
            || event.event != EventOp::CustomSignal(signal)
            || !def.costs().iter().any(|c| c.counter == stock)
        {
            return false;
        }
        match (actor, counter.scope, tag) {
            (ActorSelector::OwnerHouse, Scope::House, None) => event.global,
            (ActorSelector::Self_, Scope::Entity, Some(tag)) => {
                !event.global && (tag.0 as usize)<tables.tag_count
                // Placement and events can grant or revoke the index tag at runtime.
                && tables.entities.iter().any(|e|
                    e.counters.contains(&stock)&&e.events.contains(&signal)&&e.abilities.contains(&ability))
            }
            _ => false,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct UiBindingDef {
    pub source: Option<SourceOp>,
    pub visual_slot: Option<UiSlotId>,
}
