// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{CellCoord, CellLease, Movement, SubSlot};

impl Movement {
    pub(crate) fn hash(&self, h: &mut crate::hash::Fnv, threat_sources_fingerprint: u64) {
        h.u64(self.anchors.len() as u64);
        for (slot, anchor) in self.anchors.iter().enumerate() {
            let Some(anchor) = anchor else {
                h.u8(0);
                continue;
            };
            h.u8(1);
            hash_lease_option(h, anchor.placement);
            h.u32(u32::from(anchor.facing));
            self.contact_track.hash_slot(slot as u32, h);
            let Some(unit) = self.units.get(slot as u32) else {
                h.u8(0);
                continue;
            };
            h.u8(1);
            h.u64(unit.order_revision);
            if let Some(guide) = &unit.guide {
                guide.hash(h);
            }
            hash_lease_option(h, unit.reserved());
            h.i64(unit.speed_fraction);
            h.u8(unit.entry_heading.unwrap_or(8));
            h.u8(unit.straight() as u8);
            if let Some(progress) = unit.arc() {
                if let Some(t) = progress.cut {
                    h.u8(2);
                    h.u64(t);
                } else {
                    h.u8(1);
                }
                for position in [
                    progress.curve.start,
                    progress.curve.control,
                    progress.curve.end,
                ] {
                    h.i64(position.x.to_bits());
                    h.i64(position.y.to_bits());
                }
                h.u64(progress.t);
                h.i64(progress.credit);
                hash_cell(h, progress.cell);
            } else {
                h.u8(0);
            }
            if let Some(goal) = unit.projected_goal {
                h.u8(1);
                hash_cell(h, goal.requested);
                hash_cell(h, goal.effective);
            } else {
                h.u8(0);
            }
            h.u8(unit.retreat() as u8);
            h.u8(unit.surface_paused() as u8);
            h.u32(u32::from(unit.retries));
            h.u8(unit.replans);
            h.u64(unit.arrivals);
            h.u64(unit.cycles);
            match unit.combat_target {
                Some(target) => {
                    h.u8(1);
                    h.u32(target.slot);
                    h.u32(target.generation);
                }
                None => h.u8(0),
            }
            hash_cell_option(h, unit.chase_destination);
            if unit.chase_destination.is_some() {
                match unit.chase_candidate_target {
                    Some((target, include_center)) => {
                        h.u8(1);
                        hash_cell(h, target);
                        h.u8(include_center as u8);
                    }
                    None => h.u8(0),
                }
                h.u8(unit.chase_attempt);
            }
            h.u8(unit.combat_paused() as u8);
            h.u8(unit.force_movement as u8);
            match unit.guard_retry_at {
                Some(frame) => {
                    h.u8(1);
                    h.u64(frame);
                }
                None => h.u8(0),
            }
            match unit.request {
                Some((frame, entity)) => {
                    h.u8(1);
                    h.u64(frame);
                    h.u32(entity.slot);
                    h.u32(entity.generation);
                }
                None => h.u8(0),
            }
            h.u64(unit.path.len() as u64);
            match &unit.path {
                super::route::Route::Flat(path) => {
                    h.u8(0);
                    for &cell in path {
                        hash_cell(h, cell);
                    }
                }
                super::route::Route::Surface(path) => {
                    h.u8(1);
                    for step in path {
                        hash_cell(h, step.node.cell);
                        h.u32(u32::from(step.node.surface.0));
                        h.u8(u8::from(step.via_link));
                    }
                }
            }
            h.u64(unit.orders.len() as u64);
            for order in &unit.orders {
                h.u8(order.kind as u8);
                match order.surface {
                    Some(surface) => {
                        h.u8(1);
                        h.u32(u32::from(surface.0));
                    }
                    None => h.u8(0),
                }
                h.u8(order.forward_yield_used as u8);
                h.u64(order.near_yielded.len() as u64);
                for target in &order.near_yielded {
                    h.u32(target.slot);
                    h.u32(target.generation);
                }
                h.u64(order.index as u64);
                h.u64(order.points.len() as u64);
                for &cell in &order.points {
                    hash_cell(h, cell);
                }
            }
            // Preserve existing bytes when every order uses its template default.
            let overrides = unit
                .orders
                .iter()
                .filter(|order| order.threat_avoidance.is_some())
                .count();
            if overrides != 0 {
                h.u8(0xff);
                h.u8(1); // Threat override hash extension, version 1.
                h.u64(threat_sources_fingerprint);
                h.u64(overrides as u64);
                for (index, order) in unit.orders.iter().enumerate() {
                    if let Some(coefficient) = order.threat_avoidance {
                        h.u64(index as u64);
                        h.u32(coefficient.get());
                    }
                }
            }
        }
        h.u64(self.waiting_yields.len() as u64);
        for wait in &self.waiting_yields {
            h.u32(wait.entity.slot);
            h.u32(wait.entity.generation);
            h.u32(wait.requester.slot);
            h.u32(wait.requester.generation);
            hash_cell(h, wait.source.cell);
            h.u32(u32::from(wait.source.surface.0));
            hash_cell(h, wait.destination.cell);
            h.u32(u32::from(wait.destination.surface.0));
            hash_cell(h, wait.requester_source.cell);
            h.u32(u32::from(wait.requester_source.surface.0));
            h.u64(wait.requester_revision);
            h.u8(wait.requester_kind as u8);
            hash_cell(h, wait.requester_goal);
            h.u64(wait.requester_index as u64);
            h.u64(wait.requester_arrivals);
            h.u64(wait.requester_cycles);
            hash_cell(h, wait.requester_to.cell);
            h.u32(u32::from(wait.requester_to.surface.0));
            for predecessor in wait.predecessors {
                if let Some(predecessor) = predecessor {
                    h.u8(1);
                    h.u32(predecessor.entity.slot);
                    h.u32(predecessor.entity.generation);
                    h.u64(predecessor.revision);
                    h.i64(predecessor.position.x.to_bits());
                    h.i64(predecessor.position.y.to_bits());
                    h.u32(u32::from(predecessor.facing));
                    h.i64(predecessor.speed_fraction);
                    h.u8(predecessor.stalled);
                } else {
                    h.u8(0);
                }
            }
        }
        self.zones.hash(h);
        match self.combat_cursor {
            Some(slot) => {
                h.u8(1);
                h.u32(slot);
            }
            None => h.u8(0),
        }
    }
}
fn hash_lease_option(h: &mut crate::hash::Fnv, lease: Option<CellLease>) {
    match lease {
        Some(lease) => {
            h.u8(1);
            hash_cell(h, lease.cell);
            h.u32(u32::from(lease.surface.0));
            match lease.slot {
                SubSlot::Whole => h.u8(0),
                SubSlot::Shared(index) => {
                    h.u8(1);
                    h.u8(index);
                }
            }
        }
        None => h.u8(0),
    }
}
fn hash_cell(h: &mut crate::hash::Fnv, cell: CellCoord) {
    h.i64(i64::from(cell.x));
    h.i64(i64::from(cell.y));
}
fn hash_cell_option(h: &mut crate::hash::Fnv, cell: Option<CellCoord>) {
    match cell {
        Some(cell) => {
            h.u8(1);
            hash_cell(h, cell);
        }
        None => h.u8(0),
    }
}
