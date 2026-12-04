// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Sparse modifier components and their reverse source index.
use super::{SlotHandle, hash::Fnv, storage::DenseSparseSet};
use engine_schema::ModifierKind;

#[derive(Clone, Copy)]
struct Entry {
    kind: ModifierKind,
    source: SlotHandle,
    factor: i64,
}

#[derive(Default)]
pub(super) struct Modifiers {
    targets: DenseSparseSet<Vec<Entry>>,
    sources: DenseSparseSet<Vec<(SlotHandle, ModifierKind)>>,
}

impl Modifiers {
    /// Read the independent contribution for one target/source/kind key.
    pub(super) fn get(
        &self,
        target: SlotHandle,
        source: SlotHandle,
        kind: ModifierKind,
    ) -> Option<i64> {
        let entries = self.targets.get(target.slot)?;
        let index = entries
            .binary_search_by_key(&(kind, source), |entry| (entry.kind, entry.source))
            .ok()?;
        Some(entries[index].factor)
    }

    pub(super) fn set(
        &mut self,
        target: SlotHandle,
        source: SlotHandle,
        kind: ModifierKind,
        factor: Option<i64>,
    ) -> bool {
        if self.targets.get(target.slot).is_none() {
            if factor.is_none() {
                return false;
            }
            self.targets.insert(target.slot, Vec::new());
        }
        let entries = self.targets.get_mut(target.slot).expect("target component");
        let key = (kind, source);
        let found = entries.binary_search_by_key(&key, |entry| (entry.kind, entry.source));
        let added = found.is_err() && factor.is_some();
        let removed = found.is_ok() && factor.is_none();
        match (found, factor) {
            (Ok(i), Some(factor)) => {
                if entries[i].factor == factor {
                    return false;
                }
                entries[i].factor = factor;
            }
            (Ok(i), None) => {
                entries.remove(i);
            }
            (Err(i), Some(factor)) => entries.insert(
                i,
                Entry {
                    kind,
                    source,
                    factor,
                },
            ),
            (Err(_), None) => return false,
        }
        if entries.is_empty() {
            self.targets.remove(target.slot);
        }
        if added {
            if self.sources.get(source.slot).is_none() {
                self.sources.insert(source.slot, Vec::new());
            }
            let refs = self.sources.get_mut(source.slot).expect("source component");
            let index = refs.binary_search(&(target, kind)).unwrap_err();
            refs.insert(index, (target, kind));
        } else if removed {
            let refs = self.sources.get_mut(source.slot).expect("source component");
            let index = refs
                .binary_search(&(target, kind))
                .expect("reverse modifier");
            refs.remove(index);
            if refs.is_empty() {
                self.sources.remove(source.slot);
            }
        }
        true
    }

    pub(super) fn clear_entity(
        &mut self,
        entity: SlotHandle,
        mut modified: impl FnMut(&Self, SlotHandle),
    ) {
        while let Some(&(target, kind)) = self.sources.get(entity.slot).and_then(|refs| refs.last())
        {
            self.set(target, entity, kind, None);
            if target != entity
                && self
                    .sources
                    .get(entity.slot)
                    .and_then(|refs| refs.last())
                    .is_none_or(|&(next, _)| next != target)
            {
                modified(self, target);
            }
        }
        while let Some(entry) = self
            .targets
            .get(entity.slot)
            .and_then(|entries| entries.last())
            .copied()
        {
            self.set(entity, entry.source, entry.kind, None);
        }
    }

    pub(super) fn speed_targets(&self, source: SlotHandle) -> Vec<SlotHandle> {
        let mut previous = None;
        self.sources
            .get(source.slot)
            .into_iter()
            .flatten()
            .filter_map(|&(target, kind)| {
                if target == source || previous == Some(target) || !is_operation_speed(kind) {
                    return None;
                }
                previous = Some(target);
                Some(target)
            })
            .collect()
    }

    pub(super) fn factor_bounded(
        &self,
        entity: SlotHandle,
        kind: ModifierKind,
        budget: &mut usize,
    ) -> Result<i64, ()> {
        let Some(entries) = self.targets.get(entity.slot) else {
            return Ok(1_i64 << 32);
        };
        let first = entries.partition_point(|entry| entry.kind < kind);
        entries[first..]
            .iter()
            .take_while(|entry| entry.kind == kind)
            .try_fold(1_i64 << 32, |result, entry| {
                *budget = budget.checked_sub(1).ok_or(())?;
                Ok(
                    ((i128::from(result) * i128::from(entry.factor)) >> 32)
                        .min(i128::from(i64::MAX)) as i64,
                )
            })
    }

    pub(super) fn has_entries(&self, entity: SlotHandle) -> bool {
        self.targets.get(entity.slot).is_some()
    }

    #[cfg(test)]
    pub(super) fn factor(&self, entity: SlotHandle, kind: ModifierKind) -> i64 {
        let mut budget = usize::MAX;
        self.factor_bounded(entity, kind, &mut budget).unwrap()
    }

    pub(super) fn hash_slot(&self, slot: u32, h: &mut Fnv) {
        let entries = self.targets.get(slot).map_or(&[][..], Vec::as_slice);
        h.u64(entries.len() as u64);
        for entry in entries {
            h.u8(entry.kind as u8);
            h.u32(entry.source.slot);
            h.u32(entry.source.generation);
            h.i64(entry.factor);
        }
    }
}

pub(super) fn is_operation_speed(kind: ModifierKind) -> bool {
    matches!(
        kind,
        ModifierKind::BuildSpeed | ModifierKind::RechargeSpeed | ModifierKind::AttackSpeed
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_stack_and_removal_clears_the_reverse_index() {
        let source_a = SlotHandle {
            slot: 2,
            generation: 1,
        };
        let source_b = SlotHandle {
            slot: 3,
            generation: 1,
        };
        let target = SlotHandle {
            slot: 8,
            generation: 1,
        };
        let mut modifiers = Modifiers::default();
        modifiers.set(
            target,
            source_b,
            ModifierKind::DamageTaken,
            Some(1_i64 << 31),
        );
        modifiers.set(
            target,
            source_a,
            ModifierKind::DamageTaken,
            Some(3_i64 << 31),
        );
        assert_eq!(
            modifiers.factor(target, ModifierKind::DamageTaken),
            3_i64 << 30
        );
        modifiers.clear_entity(source_a, |_, _| {});
        assert_eq!(
            modifiers.factor(target, ModifierKind::DamageTaken),
            1_i64 << 31
        );
        modifiers.clear_entity(target, |_, _| {});
        assert!(modifiers.targets.slots.is_empty());
        assert!(modifiers.sources.slots.is_empty());
    }
}
