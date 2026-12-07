// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::SlotHandle;

type Request = (u64, SlotHandle);
const ABSENT: usize = usize::MAX;

/// A bounded min-heap with one entry per entity slot. Replacement and deletion
/// remove their old entries immediately, including several orders in one frame.
#[derive(Default)]
pub(crate) struct PathQueue {
    heap: Vec<Request>,
    positions: Vec<usize>,
}

impl PathQueue {
    pub(crate) fn len(&self) -> usize {
        self.heap.len()
    }

    pub(crate) fn peek_first(&self) -> Option<Request> {
        self.heap.first().copied()
    }

    pub(crate) fn insert(&mut self, request: Request) {
        let slot = request.1.slot as usize;
        if self.positions.len() <= slot {
            self.positions.resize(slot + 1, ABSENT);
        }
        assert_eq!(self.positions[slot], ABSENT, "duplicate path request");
        let index = self.heap.len();
        self.heap.push(request);
        self.positions[slot] = index;
        self.move_up(index);
    }

    pub(crate) fn remove(&mut self, request: &Request) {
        let slot = request.1.slot as usize;
        if let Some(&index) = self.positions.get(slot)
            && self.heap.get(index) == Some(request)
        {
            self.remove_at(index);
        }
    }

    pub(crate) fn pop_first(&mut self) -> Option<Request> {
        (!self.heap.is_empty()).then(|| self.remove_at(0))
    }

    fn remove_at(&mut self, index: usize) -> Request {
        let removed = self.heap.swap_remove(index);
        self.positions[removed.1.slot as usize] = ABSENT;
        if let Some(request) = self.heap.get(index) {
            self.positions[request.1.slot as usize] = index;
            if index > 0 && *request < self.heap[(index - 1) / 2] {
                self.move_up(index);
            } else {
                self.move_down(index);
            }
        }
        removed
    }

    fn swap(&mut self, a: usize, b: usize) {
        self.heap.swap(a, b);
        self.positions[self.heap[a].1.slot as usize] = a;
        self.positions[self.heap[b].1.slot as usize] = b;
    }

    fn move_up(&mut self, mut index: usize) {
        while index > 0 {
            let parent = (index - 1) / 2;
            if self.heap[parent] <= self.heap[index] {
                break;
            }
            self.swap(parent, index);
            index = parent;
        }
    }

    fn move_down(&mut self, mut index: usize) {
        loop {
            let left = index * 2 + 1;
            if left >= self.heap.len() {
                break;
            }
            let right = left + 1;
            let child = if right < self.heap.len() && self.heap[right] < self.heap[left] {
                right
            } else {
                left
            };
            if self.heap[index] <= self.heap[child] {
                break;
            }
            self.swap(index, child);
            index = child;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removals_and_slot_reuse_preserve_fifo_and_ties() {
        let mut queue = PathQueue::default();
        let request = |frame, slot, generation| (frame, SlotHandle { slot, generation });
        let initial = [
            request(1, 4, 0),
            request(5, 2, 0),
            request(2, 6, 0),
            request(3, 1, 0),
        ];
        for item in initial {
            queue.insert(item);
        }
        queue.remove(&initial[1]);
        let replacement = request(2, 2, 1);
        queue.insert(replacement);
        queue.remove(&initial[1]);
        assert_eq!(queue.len(), 4);
        for expected in [initial[0], replacement, initial[2], initial[3]] {
            assert_eq!(queue.pop_first(), Some(expected));
        }
        assert_eq!(queue.pop_first(), None);
    }
}
