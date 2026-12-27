// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

// A single cached state per (rule, subject generation, observed contact).
// Queue ownership and currency are exclusively held by OperationStore.
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Quota {
    pub count: u32,
    pub pending: u32,
    pub opens: u64,
}

#[derive(Clone, Copy)]
pub(super) struct Progress {
    pub key: Key,
    pub owner: Option<HouseId>,
    pub matched: bool,
    pub last: Option<Place>,
    pub due: Option<u64>,
    pub remaining: Option<u64>,
    pub attempts: u16,
    pub waiting: bool,
    pub retired: bool,
    pub local: Quota,
}

impl Progress {
    // A key that exists only for a local cooldown can be forgotten when
    // it expires. This shares the same indexed deadline as a pending action.
    fn deadline(self) -> Option<u64> {
        self.due.or_else(|| {
            (!self.matched
                && self.local.opens != 0
                && self.local.count == 0
                && self.remaining.is_none()
                && !self.waiting)
                .then_some(self.local.opens)
        })
    }
    pub fn new(key: Key, owner: Option<HouseId>) -> Self {
        Self {
            key,
            owner,
            matched: false,
            last: None,
            due: None,
            remaining: None,
            attempts: 0,
            waiting: false,
            retired: false,
            local: Quota::default(),
        }
    }
}

pub(super) struct Slot {
    pub generation: u32,
    pub progress: Option<Progress>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Due {
    frame: u64,
    key: Key,
    handle: WatchHandle,
}

impl SlotDeadline for Due {
    type Owner = WatchHandle;
    fn owner(self) -> Self::Owner {
        self.handle
    }
}

impl InlineDeadline for Due {
    fn frame(self) -> u64 {
        self.frame
    }
}

#[derive(Default)]
pub(super) struct Ledger {
    pub slots: Vec<Slot>,
    pub free: Vec<u32>,
    pub shared: Vec<Vec<Quota>>,
    // Both the reverse index and the heap can be rebuilt from slots.
    rows: Vec<Vec<(Key, WatchHandle)>>,
    deadlines: SlotDeadlineHeap<Due>,
    pub len: usize,
}

fn row(key: Key) -> usize {
    key.entity().map_or_else(
        || key.house().map_or(0, |h| 1 + h.0 as usize),
        |e| crate::MAX_PLAYERS as usize + 1 + e.slot as usize,
    )
}

fn shared(key: Key, quota: WatchQuota) -> Option<usize> {
    match quota {
        WatchQuota::Instance => None,
        WatchQuota::Global => Some(0),
        WatchQuota::House => Some(1 + key.house().expect("checked player scope").0 as usize),
    }
}

impl Ledger {
    pub fn new(rules: usize) -> Self {
        Self {
            shared: vec![Vec::new(); rules],
            ..Self::default()
        }
    }

    pub fn deadline_count(&self) -> usize {
        self.deadlines.len()
    }

    pub fn find(&self, key: Key) -> Option<WatchHandle> {
        let items = self.rows.get(row(key))?;
        let i = items.binary_search_by_key(&key, |p| p.0).ok()?;
        Some(items[i].1)
    }

    pub fn for_slot(&self, slot: u32) -> &[(Key, WatchHandle)] {
        self.rows
            .get(crate::MAX_PLAYERS as usize + 1 + slot as usize)
            .map_or(&[], |r| r.as_slice())
    }

    pub fn get(&self, h: WatchHandle) -> Option<Progress> {
        let slot = self.slots.get(h.slot())?;
        (slot.generation == h.generation)
            .then_some(slot.progress)
            .flatten()
    }

    pub fn insert(&mut self, p: Progress) -> Option<WatchHandle> {
        let index = row(p.key);
        if index >= self.rows.len() {
            self.rows.resize_with(index + 1, Vec::new);
        }
        let items = &mut self.rows[index];
        let i = match items.binary_search_by_key(&p.key, |p| p.0) {
            Ok(i) => return Some(items[i].1),
            Err(i) => i,
        };
        let slot = if let Some(id) = self.free.pop() {
            id
        } else if self.slots.len() < MAX_KEYS {
            self.slots.push(Slot {
                generation: 0,
                progress: None,
            });
            (self.slots.len() - 1) as u32
        } else {
            return None;
        };
        let h = WatchHandle {
            slot,
            generation: self.slots[slot as usize].generation,
        };
        items.insert(i, (p.key, h));
        self.slots[h.slot()].progress = Some(p);
        self.len += 1;
        Some(h)
    }

    pub fn write(&mut self, h: WatchHandle, p: Progress) {
        let slot = &mut self.slots[h.slot()];
        debug_assert_eq!(slot.generation, h.generation);
        debug_assert_eq!(slot.progress.unwrap().key, p.key);
        if slot.progress.unwrap().deadline() != p.deadline() {
            if let Some(frame) = p.deadline() {
                self.deadlines.set(Due {
                    frame,
                    key: p.key,
                    handle: h,
                });
            } else {
                self.deadlines.remove(h);
            }
        }
        slot.progress = Some(p);
    }

    pub fn release(&mut self, h: WatchHandle) {
        let Some(p) = self.get(h) else { return };
        debug_assert!(!p.waiting);
        self.deadlines.remove(h);
        let items = &mut self.rows[row(p.key)];
        let i = items
            .binary_search_by_key(&p.key, |p| p.0)
            .expect("indexed key");
        items.remove(i);
        let slot = &mut self.slots[h.slot()];
        slot.progress = None;
        if let Some(next) = slot.generation.checked_add(1) {
            slot.generation = next;
            self.free.push(h.slot);
        }
        self.len -= 1;
    }

    pub fn due(&mut self, frame: u64) -> Option<WatchHandle> {
        while let Some(item) = self.deadlines.pop_due(frame) {
            let p = self.slots[item.handle.slot()]
                .progress
                .as_mut()
                .expect("scheduled");
            if p.due.take().is_some() {
                return Some(item.handle);
            }
            self.release(item.handle);
        }
        None
    }

    /// A missing mandatory observation cannot count toward a continuous
    /// hold. Keep accepted operations and quota history, never guess a
    /// negative fact or turn a rejected observation into an admission.
    pub fn invalidate_pending(&mut self) {
        for i in 0..self.slots.len() {
            let slot = &self.slots[i];
            let Some(mut p) = slot.progress else { continue };
            if p.waiting || (p.due.is_none() && p.remaining.is_none()) {
                continue;
            }
            let h = WatchHandle {
                slot: i as u32,
                generation: slot.generation,
            };
            p.due = None;
            p.remaining = None;
            p.attempts = 0;
            self.write(h, p);
            if p.retired || !p.matched && p.local == Quota::default() {
                self.release(h);
            }
        }
    }

    pub fn available(&self, p: Progress, spec: WatchDef, frame: u64) -> bool {
        let q = match shared(p.key, spec.quota) {
            None => p.local,
            Some(i) => self.shared[p.key.rule].get(i).copied().unwrap_or_default(),
        };
        frame >= q.opens
            && (spec.cooldown == 0 || q.pending == 0)
            && (spec.limit == 0 || q.count.saturating_add(q.pending) < spec.limit)
    }

    fn quota<'a>(&'a mut self, p: &'a mut Progress, spec: WatchDef) -> &'a mut Quota {
        if let Some(i) = shared(p.key, spec.quota) {
            let table = &mut self.shared[p.key.rule];
            if table.len() <= i {
                table.resize(i + 1, Quota::default())
            }
            &mut table[i]
        } else {
            &mut p.local
        }
    }

    pub fn reserve(&mut self, h: WatchHandle, spec: WatchDef) {
        let mut p = self.get(h).expect("live watch");
        debug_assert!(!p.waiting);
        self.quota(&mut p, spec).pending += 1;
        p.waiting = true;
        self.write(h, p);
    }

    pub fn settle(&mut self, h: WatchHandle, spec: WatchDef, frame: u64, success: bool) {
        let Some(mut p) = self.get(h) else { return };
        if !p.waiting {
            return;
        }
        let q = self.quota(&mut p, spec);
        q.pending -= 1;
        if success {
            if spec.limit != 0 {
                q.count = q.count.saturating_add(1)
            }
            if spec.cooldown != 0 {
                q.opens = frame.saturating_add(u64::from(spec.cooldown))
            }
        }
        p.waiting = false;
        self.write(h, p);
        self.prune(h, spec, frame);
    }

    pub fn prune(&mut self, h: WatchHandle, spec: WatchDef, frame: u64) {
        let Some(p) = self.get(h) else { return };
        if p.waiting || p.due.is_some() || p.remaining.is_some() {
            return;
        }
        if p.retired
            || ((!p.matched || spec.instantaneous())
                && p.local.count == 0
                && p.local.opens <= frame)
        {
            self.release(h);
        }
    }
}
