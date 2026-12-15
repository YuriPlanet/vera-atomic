// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl DataLinks {
    pub(crate) fn hash_pending(&self, h: &mut hash::Fnv) {
        h.u64(self.source_work.len() as u64);
        for source in &self.source_work {
            h.u32(source.slot);
            h.u32(source.generation);
            match self.source_cursors.get(source.slot) {
                Some(cursor) if cursor.source == *source => {
                    h.u8(1);
                    h.u64(cursor.next as u64);
                    h.u8(cursor.rescan as u8);
                }
                _ => h.u8(0),
            }
        }
        h.u64(self.child_work.len() as u64);
        for (child, source) in &self.child_work {
            h.u32(child.slot);
            h.u32(child.generation);
            h.u32(source.slot);
            h.u32(source.generation);
            h.u8((self.child_pending.get(child.slot) == Some(&(*child, *source))) as u8);
        }
    }

    pub(crate) fn hash_slot(&self, slot: u32, h: &mut hash::Fnv) {
        self.retention.hash(slot, h);
        let refs = self.sources.get(slot).map_or(&[][..], Vec::as_slice);
        h.u64(refs.len() as u64);
        for (child, index) in refs {
            h.u32(child.slot);
            h.u32(child.generation);
            h.u64(*index as u64);
        }
        let Some(links) = self.children.get(slot) else {
            h.u8(0);
            return;
        };
        h.u8(1);
        h.u64(links.links.len() as u64);
        for link in &links.links {
            h.u32(link.source.slot);
            h.u32(link.source.generation);
            h.u32(link.id.0);
            h.u8(link.keep as u8);
            h.u8(link.active as u8);
        }
    }
}
