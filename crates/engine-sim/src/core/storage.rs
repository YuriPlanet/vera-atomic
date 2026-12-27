// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    CellCoord, HouseId, Layer, MAX_ENTITIES, Position, SimFixed, SlotHandle, SpatialPose,
    StepError, TemplateId, effective_modifiers::EffectiveModifiers,
};

/// Owns entity allocation and all slot-indexed component lifecycle data.
pub(crate) struct EntityStore {
    pub(crate) generations: Vec<u32>,
    pub(crate) live: Vec<bool>,
    pub(crate) positions: Vec<Position>,
    pub(crate) heights: Vec<SimFixed>,
    pub(crate) layers: Vec<Layer>,
    pub(crate) surfaces: Vec<u16>,
    pub(crate) owners: Vec<HouseId>,
    pub(crate) templates: Vec<TemplateId>,
    pub(crate) free: Vec<u32>,
    pub(crate) entity_tags: Vec<Option<PagedBitSet>>,
    pub(crate) entity_counters: Vec<Option<DenseSparseSet<i64>>>,
    pub(crate) entity_components: Vec<Components>,
    pub(crate) health: DenseSparseSet<i64>,
    pub(crate) vector_bodies: DenseSparseSet<super::vector_body::VectorBody>,
    // Derived reverse edges only. Queue, pad and phase belong to VectorBody.
    pub(crate) service_clients: DenseSparseSet<Vec<SlotHandle>>,
    /// Rebuildable deadline index. The waiting assignment lives on the client.
    pub(crate) service_retries:
        crate::slot_deadline::SlotDeadlineHeap<crate::slot_deadline::EntityDeadline>,
    pub(crate) surface_visits: DenseSparseSet<crate::motion::service::SurfaceVisit>,
    // Per-host replayable manager timers and slot rebuild deadlines.
    pub(crate) service_hosts: DenseSparseSet<super::air_flight::ServiceHostState>,
    // Transient lease-release notifications drained by the simulation.
    pub(crate) service_releases: Vec<(SlotHandle, u16)>,
    pub(crate) vector_events: DenseSparseSet<super::vector_body::notifications::PendingEvents>,
    pub(crate) network: super::weapons::Network,
    pub(crate) rides: DenseSparseSet<super::movement::RideState>,
    pub(crate) recovery: DenseSparseSet<u64>,
    pub(crate) aim_axes: DenseSparseSet<super::weapons::AxisState>,
    pub(crate) force_attack: DenseSparseSet<super::weapons::ForceTarget>,
    pub(crate) rally_points: DenseSparseSet<CellCoord>,
    pub(crate) topology: DenseSparseSet<super::topology::TopologyState>,
    // Derived reverse index. The authoritative relationship is on each child.
    pub(crate) container_children: DenseSparseSet<super::topology::TopologyChildren>,
    pub(crate) attachment_children: DenseSparseSet<super::topology::TopologyChildren>,
    pub(crate) ownership: DenseSparseSet<crate::world::owner::Ownership>,
    pub(crate) dependents: DenseSparseSet<Vec<SlotHandle>>,
    pub(crate) appearances: DenseSparseSet<crate::ObservedIdentity>,
    pub(crate) recorded_owner: DenseSparseSet<HouseId>,
    pub(crate) modifiers: super::modifiers::Modifiers,
    pub(crate) data_links: super::data_link::DataLinks,
    pub(crate) statuses: super::status::Statuses,
    pub(crate) effective_modifiers: DenseSparseSet<EffectiveModifiers>,
}

impl EntityStore {
    pub(crate) fn new(tags: usize, counters: usize) -> Self {
        Self {
            generations: Vec::new(),
            live: Vec::new(),
            positions: Vec::new(),
            heights: Vec::new(),
            layers: Vec::new(),
            surfaces: Vec::new(),
            owners: Vec::new(),
            templates: Vec::new(),
            free: Vec::new(),
            entity_tags: (0..tags).map(|_| None).collect(),
            entity_counters: (0..counters).map(|_| None).collect(),
            entity_components: Vec::new(),
            health: DenseSparseSet::default(),
            vector_bodies: DenseSparseSet::default(),
            service_clients: DenseSparseSet::default(),
            service_retries: Default::default(),
            surface_visits: DenseSparseSet::default(),
            service_hosts: DenseSparseSet::default(),
            service_releases: Vec::new(),
            vector_events: DenseSparseSet::default(),
            network: Default::default(),
            rides: DenseSparseSet::default(),
            recovery: DenseSparseSet::default(),
            aim_axes: DenseSparseSet::default(),
            force_attack: DenseSparseSet::default(),
            rally_points: DenseSparseSet::default(),
            topology: DenseSparseSet::default(),
            container_children: DenseSparseSet::default(),
            attachment_children: DenseSparseSet::default(),
            ownership: DenseSparseSet::default(),
            dependents: DenseSparseSet::default(),
            recorded_owner: DenseSparseSet::default(),
            appearances: DenseSparseSet::default(),
            modifiers: super::modifiers::Modifiers::default(),
            data_links: super::data_link::DataLinks::default(),
            statuses: super::status::Statuses::default(),
            effective_modifiers: DenseSparseSet::default(),
        }
    }

    pub(crate) fn available(&self) -> usize {
        MAX_ENTITIES - self.live.len() + self.free.len()
    }

    pub(crate) fn allocate(
        &mut self,
        template: TemplateId,
        house: HouseId,
        pose: SpatialPose,
    ) -> Result<SlotHandle, StepError> {
        let slot = if let Some(slot) = self.free.pop() {
            slot
        } else {
            if self.live.len() >= MAX_ENTITIES {
                return Err(StepError::EntityCapacity);
            }
            let slot = self.live.len() as u32;
            self.live.push(false);
            self.generations.push(0);
            self.positions.push(pose.position);
            self.heights.push(pose.z);
            self.layers.push(pose.layer);
            self.surfaces.push(pose.surface_id);
            self.owners.push(house);
            self.templates.push(template);
            self.entity_components.push(Components::default());
            slot
        };
        let i = slot as usize;
        self.live[i] = true;
        self.positions[i] = pose.position;
        self.heights[i] = pose.z;
        self.layers[i] = pose.layer;
        self.surfaces[i] = pose.surface_id;
        self.owners[i] = house;
        self.templates[i] = template;
        Ok(SlotHandle {
            slot,
            generation: self.generations[i],
        })
    }

    pub(crate) fn invalidate_effective_modifiers(&mut self, entity: SlotHandle) {
        EffectiveModifiers::invalidate(
            &mut self.effective_modifiers,
            entity,
            self.modifiers.has_entries(entity)
                || self.data_links.has_entries(entity)
                || self.statuses.count(entity) != 0,
        );
    }

    pub(crate) fn despawn(&mut self, entity: SlotHandle) {
        self.modifiers.clear_entity(entity, |modifiers, target| {
            EffectiveModifiers::invalidate(
                &mut self.effective_modifiers,
                target,
                modifiers.has_entries(target)
                    || self.data_links.has_entries(target)
                    || self.statuses.count(target) != 0,
            );
        });
        self.statuses.clear_entity(entity);
        self.effective_modifiers.remove(entity.slot);
        let i = entity.slot as usize;
        self.live[i] = false;
        self.health.remove(entity.slot);
        self.retire_vector_body(entity);
        self.retire_visit(entity);
        self.service_hosts.remove(entity.slot);
        self.vector_events.remove(entity.slot);
        self.network.retire(entity);
        self.aim_axes.remove(entity.slot);
        self.rides.remove(entity.slot);
        self.recovery.remove(entity.slot);
        self.force_attack.remove(entity.slot);
        self.rally_points.remove(entity.slot);
        self.topology.remove(entity.slot);
        self.appearances.remove(entity.slot);
        self.recorded_owner.remove(entity.slot);
        for tag in self.entity_components[i].tags.drain(..) {
            self.entity_tags[tag as usize]
                .as_mut()
                .unwrap()
                .set(i, false);
        }
        for counter in self.entity_components[i].counters.drain(..) {
            self.entity_counters[counter as usize]
                .as_mut()
                .unwrap()
                .remove(entity.slot);
        }
        if let Some(next) = self.generations[i].checked_add(1) {
            self.generations[i] = next;
            self.free.push(entity.slot);
        }
    }

    pub(crate) fn set_tag(&mut self, slot: u32, id: u32, present: bool) {
        if present {
            self.entity_tags[id as usize]
                .get_or_insert_with(Default::default)
                .set(slot as usize, true);
        } else if let Some(set) = &mut self.entity_tags[id as usize] {
            set.set(slot as usize, false);
        }
        track(&mut self.entity_components[slot as usize].tags, id, present);
    }

    pub(crate) fn set_counter(&mut self, slot: u32, id: u32, value: i64, nondefault: bool) {
        if nondefault {
            self.entity_counters[id as usize]
                .get_or_insert_with(Default::default)
                .insert(slot, value);
        } else if let Some(set) = &mut self.entity_counters[id as usize] {
            set.remove(slot);
        }
        track(
            &mut self.entity_components[slot as usize].counters,
            id,
            nondefault,
        );
    }
}

// Sparse-set swap removal is intentionally not observable: iteration and hash
// always follow slot order, and components are cleared on despawn.
#[derive(Clone, Debug)]
pub(crate) struct DenseSparseSet<T> {
    pub(crate) sparse: Vec<Option<Box<[u32; 256]>>>,
    pub(crate) slots: Vec<u32>,
    pub(crate) values: Vec<T>,
}
impl<T> Default for DenseSparseSet<T> {
    fn default() -> Self {
        Self {
            sparse: Vec::new(),
            slots: Vec::new(),
            values: Vec::new(),
        }
    }
}
impl<T> DenseSparseSet<T> {
    pub(crate) fn get(&self, slot: u32) -> Option<&T> {
        let page = self.sparse.get(slot as usize / 256)?.as_ref()?;
        let i = page[slot as usize % 256];
        (i != u32::MAX).then(|| &self.values[i as usize])
    }
    pub(crate) fn get_mut(&mut self, slot: u32) -> Option<&mut T> {
        let page = self.sparse.get(slot as usize / 256)?.as_ref()?;
        let i = page[slot as usize % 256];
        (i != u32::MAX).then(|| &mut self.values[i as usize])
    }
    pub(crate) fn insert(&mut self, slot: u32, value: T) {
        let slot = slot as usize;
        let page_index = slot / 256;
        if self.sparse.len() <= page_index {
            self.sparse.resize_with(page_index + 1, || None);
        }
        let page = self.sparse[page_index].get_or_insert_with(|| Box::new([u32::MAX; 256]));
        let index = &mut page[slot % 256];
        if *index != u32::MAX {
            self.values[*index as usize] = value;
        } else {
            *index = u32::try_from(self.slots.len()).expect("entity index fits u32");
            self.slots.push(slot as u32);
            self.values.push(value);
        }
    }
    pub(crate) fn remove(&mut self, slot: u32) -> Option<T> {
        let page = self
            .sparse
            .get_mut(slot as usize / 256)
            .and_then(Option::as_mut)?;
        let index = std::mem::replace(&mut page[slot as usize % 256], u32::MAX);
        if index == u32::MAX {
            return None;
        }
        let i = index as usize;
        self.slots.swap_remove(i);
        let value = self.values.swap_remove(i);
        if i < self.slots.len() {
            let moved = self.slots[i] as usize;
            self.sparse[moved / 256].as_mut().unwrap()[moved % 256] = index;
        }
        Some(value)
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct BitSet(pub(crate) Vec<u64>);
impl BitSet {
    pub(crate) fn iter_from(&self, first: usize) -> impl Iterator<Item = usize> + '_ {
        self.0
            .iter()
            .enumerate()
            .skip(first / 64)
            .flat_map(move |(word, &bits)| {
                let base = word * 64;
                let mut remaining = bits & (u64::MAX << first.saturating_sub(base));
                std::iter::from_fn(move || {
                    if remaining == 0 {
                        return None;
                    }
                    let bit = remaining.trailing_zeros() as usize;
                    remaining &= remaining - 1;
                    Some(base + bit)
                })
            })
    }

    pub(crate) fn contains(&self, index: usize) -> bool {
        self.0
            .get(index / 64)
            .is_some_and(|word| word & (1u64 << (index % 64)) != 0)
    }
    pub(crate) fn set(&mut self, index: usize, present: bool) {
        if present && self.0.len() <= index / 64 {
            self.0.resize(index / 64 + 1, 0);
        }
        if let Some(word) = self.0.get_mut(index / 64) {
            let mask = 1u64 << (index % 64);
            if present {
                *word |= mask;
            } else {
                *word &= !mask;
            }
        }
    }
}

/// Retained scopes grow with their mounted tags, even for large tag IDs.
#[derive(Clone, Debug, Default)]
pub(crate) struct ScopedTags(Vec<(usize, u64)>);

impl ScopedTags {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn len(&self) -> usize {
        self.0
            .iter()
            .map(|(_, word)| word.count_ones() as usize)
            .sum()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.0.iter().flat_map(|&(block, mut remaining)| {
            std::iter::from_fn(move || {
                if remaining == 0 {
                    return None;
                }
                let bit = remaining.trailing_zeros() as usize;
                remaining &= remaining - 1;
                Some(block * 64 + bit)
            })
        })
    }

    pub(crate) fn contains(&self, index: usize) -> bool {
        self.0
            .binary_search_by_key(&(index / 64), |entry| entry.0)
            .is_ok_and(|i| self.0[i].1 & (1u64 << (index % 64)) != 0)
    }

    pub(crate) fn set(&mut self, index: usize, present: bool) {
        let block = index / 64;
        let mask = 1u64 << (index % 64);
        match self.0.binary_search_by_key(&block, |entry| entry.0) {
            Ok(i) if present => self.0[i].1 |= mask,
            Ok(i) => {
                self.0[i].1 &= !mask;
                if self.0[i].1 == 0 {
                    self.0.remove(i);
                }
            }
            Err(i) if present => self.0.insert(i, (block, mask)),
            Err(_) => {}
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct PagedBitSet(pub(crate) Vec<Option<Box<[u64; 4]>>>);
impl PagedBitSet {
    pub(crate) fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.0
            .iter()
            .enumerate()
            .filter_map(|(page, words)| Some((page, words.as_ref()?)))
            .flat_map(|(page, words)| {
                words.iter().enumerate().flat_map(move |(i, &word)| {
                    let mut bits = word;
                    std::iter::from_fn(move || {
                        if bits == 0 {
                            return None;
                        }
                        let bit = bits.trailing_zeros() as usize;
                        bits &= bits - 1;
                        Some(page * 256 + i * 64 + bit)
                    })
                })
            })
    }
    pub(crate) fn contains(&self, index: usize) -> bool {
        self.0
            .get(index / 256)
            .and_then(Option::as_ref)
            .is_some_and(|page| page[(index % 256) / 64] & (1u64 << (index % 64)) != 0)
    }
    pub(crate) fn set(&mut self, index: usize, present: bool) {
        let page = index / 256;
        if present && self.0.len() <= page {
            self.0.resize_with(page + 1, || None);
        }
        if present && self.0[page].is_none() {
            self.0[page] = Some(Box::new([0; 4]));
        }
        if let Some(words) = self.0.get_mut(page).and_then(Option::as_mut) {
            let word = &mut words[(index % 256) / 64];
            let mask = 1u64 << (index % 64);
            if present {
                *word |= mask;
            } else {
                *word &= !mask;
            }
            if !present && words.iter().all(|word| *word == 0) {
                self.0[page] = None;
            }
        }
    }
}
pub(crate) fn track(ids: &mut Vec<u32>, id: u32, present: bool) {
    match (ids.binary_search(&id), present) {
        (Err(i), true) => ids.insert(i, id),
        (Ok(i), false) => {
            ids.remove(i);
        }
        _ => {}
    }
}
#[derive(Default)]
pub(crate) struct Components {
    pub(crate) tags: Vec<u32>,
    pub(crate) counters: Vec<u32>,
}
#[derive(Default)]
pub(crate) struct House {
    pub(crate) tags: ScopedTags,
    pub(crate) counters: Vec<i64>,
    pub(crate) changed_counters: Vec<u32>,
}

#[cfg(test)]
mod tests {
    use super::ScopedTags;

    #[test]
    fn wide_tag_id_retains_only_the_touched_word() {
        let mut tags = ScopedTags::default();
        tags.set(1_048_575, true);
        assert_eq!(tags.0.len(), 1);
        tags.set(2, true);
        tags.set(65, true);
        assert!(tags.contains(1_048_575));
        assert_eq!(tags.iter().collect::<Vec<_>>(), [2, 65, 1_048_575]);
        tags.set(65, false);
        assert_eq!(tags.0.len(), 2);
        assert_eq!(tags.len(), 2);
        tags.set(2, false);
        tags.set(1_048_575, false);
        assert!(tags.is_empty());
    }
}
