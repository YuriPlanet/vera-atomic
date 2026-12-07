// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Derived cell membership and bounded receiver-oriented contact collection.
use super::*;
use crate::sparse_cell::SparseCellGrid;
use engine_schema::CellOccupancy;

pub(crate) const CONTACT_WORK_PER_FRAME: usize = 65_536;

pub(crate) struct Nonexclusive {
    cells: SparseCellGrid<SlotHandle>,
    map: Option<std::sync::Arc<StaticMap>>,
}

impl Nonexclusive {
    pub(crate) fn new(map: Option<std::sync::Arc<StaticMap>>) -> Self {
        let bounds = map.as_deref().and_then(StaticMap::bounds);
        let capacity = map.as_deref().map_or(0, StaticMap::node_slots);
        Self {
            cells: SparseCellGrid::with_capacity(bounds, capacity),
            map,
        }
    }

    fn index(&self, node: engine_map::SurfaceNode) -> Option<usize> {
        if node.surface.0 == 0 {
            self.cells.index(node.cell)
        } else {
            self.map
                .as_deref()?
                .node_index(node)
                .map(|index| index.as_usize())
        }
    }

    fn insert(&mut self, node: engine_map::SurfaceNode, entity: SlotHandle) {
        let Some(index) = self.index(node) else {
            return;
        };
        self.cells
            .get_or_insert_with(index, entity, |handle| *handle, || entity);
    }

    fn remove(&mut self, node: engine_map::SurfaceNode, entity: SlotHandle) {
        if let Some(index) = self.index(node) {
            self.cells.remove(index, entity, |handle| *handle);
        }
    }

    pub(crate) fn entries(&self, node: engine_map::SurfaceNode) -> &[SlotHandle] {
        self.index(node)
            .map_or(&[], |index| self.cells.entries(index))
    }
}

impl Sim {
    pub(crate) fn nonexclusive_cell_empty(&self, cell: CellCoord) -> bool {
        self.nonexclusive
            .entries(engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(0),
                cell,
            })
            .is_empty()
    }
    pub(crate) fn nonexclusive_template(&self, template: TemplateId) -> bool {
        self.rules.templates()[template.0 as usize].occupancy == CellOccupancy::NonExclusive
    }

    pub(crate) fn nonexclusive_entity(&self, entity: SlotHandle) -> bool {
        self.template_slot(entity)
            .is_some_and(|template| self.nonexclusive_template(template))
    }

    pub(crate) fn add_nonexclusive_at(&mut self, entity: SlotHandle, cell: CellCoord) {
        let surface = engine_map::SurfaceId(self.entities.surfaces[entity.slot as usize]);
        self.add_nonexclusive_node(entity, engine_map::SurfaceNode { surface, cell });
    }
    pub(crate) fn add_nonexclusive_node(
        &mut self,
        entity: SlotHandle,
        node: engine_map::SurfaceNode,
    ) {
        let cell = node.cell;
        if !self.nonexclusive_entity(entity) {
            return;
        }
        let template = self.entities.templates[entity.slot as usize];
        if let Some(cells) = self.template_cells(template, cell) {
            for cell in cells {
                self.nonexclusive
                    .insert(engine_map::SurfaceNode { cell, ..node }, entity);
            }
        }
    }

    pub(crate) fn remove_nonexclusive_at(&mut self, entity: SlotHandle, cell: CellCoord) {
        let surface = engine_map::SurfaceId(self.entities.surfaces[entity.slot as usize]);
        self.remove_nonexclusive_node(entity, engine_map::SurfaceNode { surface, cell });
    }
    pub(crate) fn remove_nonexclusive_node(
        &mut self,
        entity: SlotHandle,
        node: engine_map::SurfaceNode,
    ) {
        let cell = node.cell;
        if !self.nonexclusive_entity(entity) {
            return;
        }
        let template = self.entities.templates[entity.slot as usize];
        if let Some(cells) = self.template_cells(template, cell) {
            for cell in cells {
                self.nonexclusive
                    .remove(engine_map::SurfaceNode { cell, ..node }, entity);
            }
        }
    }

    /// Return contacts from the current committed index without mutating the world.
    pub(crate) fn cell_contact_events(
        &self,
        actor: SlotHandle,
        cell: CellCoord,
        parent: Option<Event>,
        work: &mut usize,
    ) -> Result<Vec<Event>, ()> {
        if !self.event_rules.tracks_cell_contacts || !self.is_alive_slot(actor) {
            return Ok(Vec::new());
        }
        let node = engine_map::SurfaceNode {
            surface: engine_map::SurfaceId(self.entities.surfaces[actor.slot as usize]),
            cell,
        };
        let mut pairs = Vec::new();
        let mut actor_pairs = Vec::new();
        let actor_nonexclusive = self.nonexclusive_entity(actor);
        for &receiver in self.nonexclusive.entries(node) {
            self.consider_contact(receiver, actor, cell, &mut pairs, work)?;
            if actor_nonexclusive {
                self.consider_contact(actor, receiver, cell, &mut actor_pairs, work)?;
            }
        }
        if actor_nonexclusive {
            for other in self
                .actual_ground_occupants_node(node)
                .into_iter()
                .flatten()
            {
                let old_len = actor_pairs.len();
                self.consider_contact(actor, other, cell, &mut actor_pairs, work)?;
                if actor_pairs.len() != old_len {
                    let pair = actor_pairs.pop().expect("just inserted");
                    let index = actor_pairs
                        .binary_search(&pair)
                        .unwrap_or_else(|index| index);
                    actor_pairs.insert(index, pair);
                }
            }
        }
        let index = pairs.partition_point(|pair| pair.0 < actor);
        drop(pairs.splice(index..index, actor_pairs));
        Ok(self.contact_events_from_ordered_pairs(pairs, parent))
    }

    pub(crate) fn cell_contact_batch(
        &self,
        departures: &[SlotHandle],
        arrivals: &[(SlotHandle, CellCoord)],
        parent: Option<Event>,
        work: &mut usize,
    ) -> Result<Vec<Event>, ()> {
        if !self.event_rules.tracks_cell_contacts || arrivals.is_empty() {
            return Ok(Vec::new());
        }
        let count = departures.len().checked_add(arrivals.len()).ok_or(())?;
        let sort_work = count
            .checked_mul(usize::BITS as usize - count.max(2).leading_zeros() as usize + 1)
            .ok_or(())?;
        *work = work.checked_sub(sort_work).ok_or(())?;
        let mut departing = departures.to_vec();
        departing.sort_unstable();
        departing.dedup();
        let mut placed: Vec<_> = arrivals
            .iter()
            .map(|&(entity, cell)| {
                (
                    engine_map::SurfaceNode {
                        surface: engine_map::SurfaceId(
                            self.entities
                                .surfaces
                                .get(entity.slot as usize)
                                .copied()
                                .unwrap_or(0),
                        ),
                        cell,
                    },
                    entity,
                )
            })
            .collect();
        placed.sort_unstable();
        placed.dedup();
        let mut pairs = Vec::new();
        for &(node, actor) in &placed {
            let cell = node.cell;
            if !self.is_alive_slot(actor) {
                continue;
            }
            for &receiver in self.nonexclusive.entries(node) {
                *work = work.checked_sub(1).ok_or(())?;
                if departing.binary_search(&receiver).is_ok() {
                    continue;
                }
                self.consider_contact(receiver, actor, cell, &mut pairs, work)?;
                if self.nonexclusive_entity(actor) {
                    self.consider_contact(actor, receiver, cell, &mut pairs, work)?;
                }
            }
            if self.nonexclusive_entity(actor) {
                for other in self
                    .actual_ground_occupants_node(node)
                    .into_iter()
                    .flatten()
                {
                    *work = work.checked_sub(1).ok_or(())?;
                    if departing.binary_search(&other).is_err() {
                        self.consider_contact(actor, other, cell, &mut pairs, work)?;
                    }
                }
            }
            let first = placed.partition_point(|entry| entry.0 < node);
            let last = placed.partition_point(|entry| entry.0 <= node);
            for &(_, other) in &placed[first..last] {
                *work = work.checked_sub(1).ok_or(())?;
                if self.nonexclusive_entity(other) {
                    self.consider_contact(other, actor, cell, &mut pairs, work)?;
                }
                if self.nonexclusive_entity(actor) {
                    self.consider_contact(actor, other, cell, &mut pairs, work)?;
                }
            }
        }
        let count = pairs.len();
        let sort_work = count
            .checked_mul(usize::BITS as usize - count.max(2).leading_zeros() as usize + 1)
            .ok_or(())?;
        *work = work.checked_sub(sort_work).ok_or(())?;
        pairs.sort_unstable();
        pairs.dedup();
        Ok(self.contact_events_from_ordered_pairs(pairs, parent))
    }

    fn consider_contact(
        &self,
        receiver: SlotHandle,
        other: SlotHandle,
        cell: CellCoord,
        pairs: &mut Vec<(SlotHandle, SlotHandle, CellCoord)>,
        work: &mut usize,
    ) -> Result<(), ()> {
        *work = work.checked_sub(1).ok_or(())?;
        if receiver == other || !self.is_alive_slot(receiver) || !self.is_alive_slot(other) {
            return Ok(());
        }
        let Some(template) = self.template_slot(receiver) else {
            return Ok(());
        };
        if self.event_rules.listens(Bucket::CellContact, template) {
            pairs.push((receiver, other, cell));
        }
        Ok(())
    }

    fn contact_events_from_ordered_pairs(
        &self,
        pairs: Vec<(SlotHandle, SlotHandle, CellCoord)>,
        parent: Option<Event>,
    ) -> Vec<Event> {
        pairs
            .into_iter()
            .map(|(receiver, other, cell)| Event {
                bucket: Some(Bucket::CellContact),
                subject: SlotTarget::Entity(receiver),
                source: Some(other),
                target: Some(other),
                caster_house: self.owner_slot(other),
                target_cell: Some(cell),
                depth: parent.map_or(0, |event| event.depth.saturating_add(1)),
                sequence_parent: parent.and_then(|event| event.sequence_parent),
            })
            .collect()
    }

    pub fn cell_contact_budget_exhausted(&self) -> bool {
        self.cell_contact_budget_exhausted
    }
}

#[cfg(test)]
mod tests;
