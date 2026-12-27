// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn hash_target(h: &mut crate::hash::Fnv, target: AbilityTarget) {
    match target {
        AbilityTarget::Entity(id) => {
            h.u8(1);
            h.u64(id.to_wire());
        }
        AbilityTarget::Cell(_) => h.u8(0),
        AbilityTarget::Surface(target) => {
            h.u8(2);
            h.u32(u32::from(target.node.surface.0));
            h.u32(target.node.cell.x as u32);
            h.u32(target.node.cell.y as u32);
            h.u64(target.position.x.to_bits() as u64);
            h.u64(target.position.y.to_bits() as u64);
        }
    }
}

impl Abilities {
    pub(crate) fn hash(&self, h: &mut crate::hash::Fnv) {
        h.u64(self.next_id);
        h.u8(self.exhausted as u8);
    }
}

impl crate::operation_store::CastStore {
    pub(crate) fn hash(&self, h: &mut crate::hash::Fnv) {
        h.u64(self.len() as u64);
        for s in self.by_slot() {
            h.u32(s.operation.slot);
            h.u32(s.operation.generation);
            h.u64(s.id.0);
            s.caster.hash_into(h);
            h.u32(u32::from(s.stage) | (u32::from(s.attempt) << 16));
            h.u8(s.shot_committed as u8);
            match s.previous_target {
                None => h.u8(0),
                Some(AbilityTarget::Cell(cell)) => {
                    h.u8(1);
                    h.u32(cell.x as u32);
                    h.u32(cell.y as u32);
                }
                Some(target) => {
                    h.u8(2);
                    hash_target(h, target);
                }
            }
            h.u64(s.burst_inputs.len() as u64);
            for &(stage, selection) in &s.burst_inputs {
                h.u32(u32::from(stage));
                if let Some(entity) = selection.entity {
                    h.u8(1);
                    h.u32(entity.slot);
                    h.u32(entity.generation);
                } else {
                    h.u8(0);
                }
                h.u32(selection.cell.x as u32);
                h.u32(selection.cell.y as u32);
                hash_target(h, selection.public);
            }
            if let Some(Approach {
                goal: cell,
                owner,
                entering,
            }) = s.approach
            {
                h.u8(if entering { 3 } else { 2 });
                h.u32(cell.x as u32);
                h.u32(cell.y as u32);
                h.u32(owner.0);
            }
            if let Some(selection) = s.selection {
                h.u8(1);
                if let Some(entity) = selection.entity {
                    h.u8(1);
                    h.u32(entity.slot);
                    h.u32(entity.generation);
                } else {
                    h.u8(0);
                }
                h.u32(selection.cell.x as u32);
                h.u32(selection.cell.y as u32);
                h.u8(selection.prepared as u8);
                hash_target(h, selection.public);
            } else {
                h.u8(0);
            }
            h.u64(s.captured.len() as u64);
            for &(entity, dx, dy) in &s.captured {
                h.u32(entity.slot);
                h.u32(entity.generation);
                h.u32(dx as u32);
                h.u32(dy as u32);
            }
            h.u8(s.executing as u8);
            h.u8(s.invalidated as u8);
            h.u64(s.ready_due.unwrap_or(u64::MAX));
            h.u64(s.ready_after_funds.unwrap_or(u64::MAX));
        }
    }
}
