// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[derive(Default)]
pub(super) struct ReadyQueue {
    pub(super) heap: Vec<Ready>,
    pub(super) indices: Vec<Option<usize>>,
}
impl ReadyQueue {
    fn swap(&mut self, a: usize, b: usize) {
        self.heap.swap(a, b);
        self.indices[self.heap[a].caster.slot as usize] = Some(a);
        self.indices[self.heap[b].caster.slot as usize] = Some(b);
    }
    fn up(&mut self, mut i: usize) -> usize {
        while i > 0 {
            let p = (i - 1) / 2;
            if self.heap[p] <= self.heap[i] {
                break;
            }
            self.swap(i, p);
            i = p;
        }
        i
    }
    fn down(&mut self, mut i: usize) {
        loop {
            let l = i * 2 + 1;
            if l >= self.heap.len() {
                break;
            }
            let r = l + 1;
            let c = if r < self.heap.len() && self.heap[r] < self.heap[l] {
                r
            } else {
                l
            };
            if self.heap[i] <= self.heap[c] {
                break;
            }
            self.swap(i, c);
            i = c;
        }
    }
    pub(super) fn remove(&mut self, caster: SlotHandle) {
        let Some(i) = self.indices.get(caster.slot as usize).copied().flatten() else {
            return;
        };
        if self.heap[i].caster != caster {
            return;
        }
        self.indices[caster.slot as usize] = None;
        self.heap.swap_remove(i);
        if i < self.heap.len() {
            self.indices[self.heap[i].caster.slot as usize] = Some(i);
            let i = self.up(i);
            self.down(i);
        }
    }
    pub(super) fn set(&mut self, ready: Ready) {
        self.remove(ready.caster);
        let slot = ready.caster.slot as usize;
        if self.indices.len() <= slot {
            self.indices.resize(slot + 1, None);
        }
        let i = self.heap.len();
        self.heap.push(ready);
        self.indices[slot] = Some(i);
        self.up(i);
    }
    pub(super) fn pop_due(&mut self, frame: u64) -> Option<Ready> {
        let node = *self.heap.first()?;
        if node.due > frame {
            return None;
        }
        self.remove(node.caster);
        Some(node)
    }
}
