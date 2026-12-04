// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse cast payloads indexed by the owning operation's generation.

use super::OperationHandle;
use crate::SlotHandle;
use crate::abilities::{CastId, Session};
use crate::storage::DenseSparseSet;

#[derive(Default)]
pub(crate) struct CastStore {
    slots: DenseSparseSet<Session>,
    by_caster: Vec<Vec<OperationHandle>>,
}

impl CastStore {
    pub(crate) fn get(&self, operation: OperationHandle) -> Option<&Session> {
        self.slots
            .get(operation.slot)
            .filter(|session| session.operation == operation)
    }

    pub(crate) fn get_mut(&mut self, operation: OperationHandle) -> Option<&mut Session> {
        self.slots
            .get_mut(operation.slot)
            .filter(|session| session.operation == operation)
    }

    pub(crate) fn insert(&mut self, operation: OperationHandle, mut session: Session) {
        assert!(
            self.slots.get(operation.slot).is_none(),
            "occupied cast operation slot"
        );
        assert_eq!(session.operation, operation);
        let caster = session.caster.slot as usize;
        if self.by_caster.len() <= caster {
            self.by_caster.resize_with(caster + 1, Vec::new);
        }
        session.caster_index = self.by_caster[caster].len();
        self.by_caster[caster].push(operation);
        self.slots.insert(operation.slot, session);
    }

    pub(crate) fn remove(&mut self, operation: OperationHandle) -> Option<Session> {
        self.get(operation)?;
        let session = self.slots.remove(operation.slot)?;
        let casters = &mut self.by_caster[session.caster.slot as usize];
        assert_eq!(casters.swap_remove(session.caster_index), operation);
        if let Some(&moved) = casters.get(session.caster_index) {
            self.slots
                .get_mut(moved.slot)
                .expect("indexed cast")
                .caster_index = session.caster_index;
        }
        Some(session)
    }

    pub(crate) fn find(&self, caster: SlotHandle, id: CastId) -> Option<OperationHandle> {
        self.iter_caster(caster)
            .find(|&operation| self.get(operation).is_some_and(|s| s.id == id))
    }

    pub(crate) fn iter_caster(
        &self,
        caster: SlotHandle,
    ) -> impl Iterator<Item = OperationHandle> + '_ {
        self.by_caster
            .get(caster.slot as usize)
            .into_iter()
            .flatten()
            .copied()
            .filter(move |&operation| self.get(operation).is_some_and(|s| s.caster == caster))
    }

    pub(crate) fn for_caster(&self, caster: SlotHandle) -> Vec<OperationHandle> {
        let mut handles: Vec<_> = self.iter_caster(caster).collect();
        handles.sort_unstable_by_key(|&handle| self.get(handle).expect("indexed cast").id);
        handles
    }

    pub(crate) fn by_slot(&self) -> impl Iterator<Item = &Session> {
        self.slots.sparse.iter().flatten().flat_map(|page| {
            page.iter()
                .filter(|&&index| index != u32::MAX)
                .map(|&index| &self.slots.values[index as usize])
        })
    }

    pub(crate) fn len(&self) -> usize {
        self.slots.values.len()
    }

    pub(crate) fn at_slot(&self, slot: usize) -> Option<OperationHandle> {
        let slot = u32::try_from(slot).ok()?;
        Some(self.slots.get(slot)?.operation)
    }
}
