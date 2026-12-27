// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse observations layered on the normal ECA commit path. This module
//! owns edges and deadlines, never production, visibility or movement.
use crate::{
    Condition, CounterId, Diagnostic, DiagnosticKind, EventId, EventKind, HouseId, InitError,
    Layer, Rules, RuntimeUnsupported, RuntimeUnsupportedReason, Sim, SlotHandle, SlotTarget,
    SpatialPose, TagId, TemplateId,
    events::{Bucket, Event},
    hash::Fnv,
    slot_deadline::{DirectSlot, InlineDeadline, SlotDeadline, SlotDeadlineHeap},
    storage::ScopedTags,
};
use engine_map::{CellCoord, StaticMap};
use engine_schema::{
    ReceiptStage, WatchDef, WatchDisable, WatchEdge, WatchInitial, WatchQuota, WatchScope,
    WatchUntil,
};

mod drive;
mod facts;
mod hash;
mod positions;
mod progress;
pub(crate) mod receipts;
mod subscriptions;

use progress::{Ledger, Progress};
pub(crate) use subscriptions::dirty_page;
use subscriptions::{Inputs, Subscriptions};

// A global ceiling, not a preallocation. Map declarations are checked before
// allocating their chunk links. Overflow never substitutes a negative sample.
const MAX_KEYS: usize = crate::MAX_FRAME_EFFECT_WORK;
const MAX_WORK: usize = crate::MAX_FRAME_AREA_WORK;

/// Per-tick diagnostics, excluded from the deterministic state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WatchStats {
    pub samples: usize,
    pub actions: usize,
    pub receipts: usize,
    pub live_keys: usize,
    pub deadlines: usize,
    pub work: usize,
    pub dropped: usize,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct WatchHandle {
    pub(crate) slot: u32,
    pub(crate) generation: u32,
}

impl DirectSlot for WatchHandle {
    fn slot(self) -> usize {
        self.slot as usize
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Key {
    // Within a compilation this is the semantic rank, not the declaration ID.
    rule: usize,
    subject: SlotTarget,
    contact: Option<SlotHandle>,
}

impl Key {
    fn entity(self) -> Option<SlotHandle> {
        if let SlotTarget::Entity(e) = self.subject {
            Some(e)
        } else {
            self.contact
        }
    }
    fn house(self) -> Option<HouseId> {
        if let SlotTarget::House(h) = self.subject {
            Some(h)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    cell: CellCoord,
    surface: u16,
    layer: Layer,
}

impl From<SpatialPose> for Place {
    fn from(pose: SpatialPose) -> Self {
        Self {
            cell: pose.position.cell_floor(),
            surface: pose.surface_id,
            layer: pose.layer,
        }
    }
}

#[derive(Clone, Copy)]
struct Rule {
    id: EventId,
    spec: WatchDef,
}

impl Rule {
    fn contains(self, p: Place) -> bool {
        self.spec
            .surface
            .is_none_or(|id| p.layer == Layer::Ground && id == p.surface)
            && self.spec.rect.is_none_or(|[x0, y0, x1, y1]| {
                (x0..=x1).contains(&p.cell.x) && (y0..=y1).contains(&p.cell.y)
            })
    }
}

#[derive(Clone, Copy)]
struct Crossing {
    key: Key,
    place: Place,
}

pub(crate) struct WatchState {
    index: Subscriptions,
    ledger: Ledger,
    inputs: Inputs,
    pub(crate) receipts: receipts::Receipts,
    work: usize,
    stats: WatchStats,
}

impl WatchState {
    pub(crate) fn new(
        rules: &Rules,
        map: Option<&StaticMap>,
        houses: u32,
    ) -> Result<Option<Box<Self>>, InitError> {
        let Some(index) = Subscriptions::compile(rules, map, houses)? else {
            return Ok(None);
        };
        Ok(Some(Box::new(Self {
            ledger: Ledger::new(index.rules.len()),
            index,
            inputs: Inputs::default(),
            receipts: receipts::Receipts::default(),
            work: MAX_WORK,
            stats: WatchStats::default(),
        })))
    }
    fn spend(&mut self, rule: usize) -> bool {
        if self.work > 0 {
            self.work -= 1;
            return true;
        }
        self.inputs
            .overflow
            .get_or_insert(self.index.rules[rule].id);
        false
    }
}

impl Sim {
    pub fn watch_stats(&self) -> WatchStats {
        self.watches
            .as_ref()
            .map_or_else(WatchStats::default, |s| s.stats)
    }
}

#[cfg(test)]
mod tests;
