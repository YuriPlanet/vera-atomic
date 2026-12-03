// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Abilities {
    pub(crate) fn hash(&self, h: &mut crate::hash::Fnv) {
        h.u64(self.next_id);
        h.u8(self.exhausted as u8);
        h.u64(self.sessions.len() as u64);
        for session in &self.sessions {
            let Some(s) = session else {
                h.u8(0);
                continue;
            };
            h.u8(1);
            h.u64(s.id.0);
            h.u32(s.caster.slot);
            h.u32(s.caster.generation);
            h.u32(s.house.0);
            h.u32(s.ability.0);
            h.u32(u32::from(s.stage));
            s.clock.hash(h);
            h.u8(s.charge_complete as u8);
            h.u8(s.held as u8);
            if let Some(queued) = s.queued {
                h.u8(1);
                h.u64(queued.lane as u64);
                h.u64(queued.order.0);
            } else {
                h.u8(0);
            }
            h.u64(s.charge_due.unwrap_or(u64::MAX));
            h.u8(s.waiting_for_charge_funds as u8);
            h.i64(s.paid);
            h.u8(s.refund_committed as u8);
            if let Some((counter, amount)) = s.cost {
                h.u8(1);
                h.u32(counter.0);
                h.i64(amount);
            } else {
                h.u8(0);
            }
            h.u8(match s.mode {
                CostMode::Prepay => 0,
                CostMode::DuringCharge => 1,
                CostMode::PayOnCast => 2,
            });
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
                match selection.public {
                    AbilityTarget::Entity(id) => {
                        h.u8(1);
                        h.u64(id.to_wire());
                    }
                    AbilityTarget::Cell(_) => h.u8(0),
                }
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
        }
        h.u64(self.cooldowns.len() as u64);
        for cooldown in &self.cooldowns {
            if let Some(c) = cooldown {
                h.u8(1);
                h.u32(c.generation);
                h.u64(c.entries.len() as u64);
                for &(id, due) in &c.entries {
                    h.u32(id.0);
                    h.u64(due);
                }
            } else {
                h.u8(0);
            }
        }
        // Heap layout is derived; encode deadlines by stable caster slot.
        h.u64(self.ready.len() as u64);
        for item in self.ready.by_slot() {
            h.u32(item.caster.slot);
            h.u32(item.caster.generation);
            h.u64(item.due);
        }
    }
}
