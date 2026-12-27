// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Hash future decisions and allocator order. Dependency lists, spatial
//! memberships and deadline lookups are derived from these and the world.
use super::*;
use progress::Quota;

fn quota(h: &mut Fnv, q: Quota) {
    h.u32(q.count);
    h.u32(q.pending);
    h.u64(q.opens);
}

fn deadline(h: &mut Fnv, value: Option<u64>) {
    h.u8(u8::from(value.is_some()));
    if let Some(frame) = value {
        h.u64(frame)
    }
}

impl WatchState {
    pub(crate) fn hash(&self, h: &mut Fnv) {
        h.u8(u8::from(self.inputs.initial));
        h.u64(self.ledger.slots.len() as u64);
        for slot in &self.ledger.slots {
            h.u32(slot.generation);
            h.u8(u8::from(slot.progress.is_some()));
            let Some(p) = slot.progress else { continue };
            h.u64(p.key.rule as u64);
            h.u32(p.key.house().map_or(u32::MAX, |v| v.0));
            h.u32(p.owner.map_or(u32::MAX, |v| v.0));
            h.u8(u8::from(p.key.entity().is_some()));
            if let Some(e) = p.key.entity() {
                h.u32(e.slot);
                h.u32(e.generation)
            }
            h.u8(u8::from(p.matched));
            h.u8(u8::from(p.last.is_some()));
            if let Some(last) = p.last {
                h.u32(last.cell.x as u32);
                h.u32(last.cell.y as u32);
                h.u16(last.surface);
                h.u8(last.layer as u8);
            }
            deadline(h, p.due);
            deadline(h, p.remaining);
            h.u16(p.attempts);
            h.u8(u8::from(p.waiting));
            h.u8(u8::from(p.retired));
            quota(h, p.local);
        }
        h.u64(self.ledger.free.len() as u64);
        for &id in &self.ledger.free {
            h.u32(id)
        }
        for row in &self.ledger.shared {
            h.u64(row.len() as u64);
            for &q in row {
                quota(h, q)
            }
        }
        self.receipts.hash(h);
    }
}
