// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Atomic directed surface links share the ordinary movement lease authority.
use super::*;
use crate::search::SurfacePathStep;

impl Sim {
    pub(super) fn walks_link(
        &self,
        from: engine_map::SurfaceNode,
        to: engine_map::SurfaceNode,
    ) -> bool {
        from.cell.x.abs_diff(to.cell.x) + from.cell.y.abs_diff(to.cell.y) == 1
            && self.map.as_ref().is_some_and(|map| {
                map.surface_links(from)
                    .iter()
                    .any(|l| l.to == to && l.transit_ticks == 0)
            })
    }

    pub(super) fn surface_link_valid(
        &self,
        entity: SlotHandle,
        from: CellLease,
        to: CellLease,
    ) -> bool {
        let Some(map) = self.map.as_deref() else {
            return false;
        };
        if !self.surface_enabled(from.node())
            || !self.surface_enabled(to.node())
            || (map.has_outside_playable_cells() && !self.path_cell_playable(entity, to.node()))
        {
            return false;
        }
        let heading = self
            .movement
            .units
            .get(entity.slot)
            .and_then(|unit| unit.entry_heading);
        let links = map.surface_links(from.node());
        let Ok(index) = links.binary_search_by_key(&to.node(), |link| link.to) else {
            return false;
        };
        if links[index].transit_ticks != 0
            && (!self.can_relocate_topology(entity) || self.nonexclusive_entity(entity))
        {
            return false;
        }
        let entry_mask = links[index].entry_mask;
        if !heading.map_or(entry_mask == u8::MAX, |heading| {
            entry_mask & (1 << heading) != 0
        }) {
            return false;
        }
        let Some(profile) = self
            .effective_ground_locomotor(entity)
            .ok()
            .flatten()
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
        else {
            return false;
        };
        map.surface_cell(to.node())
            .is_some_and(|terrain| terrain_allows(Some(profile), terrain))
            && (profile.nav_clearance <= 1 || map.clearance(to.node()) >= profile.nav_clearance)
    }

    pub(super) fn plan_surface_link(
        &mut self,
        entity: SlotHandle,
        from: CellLease,
        access: GroundAccess,
        step: SurfacePathStep,
        contact_budget: &mut usize,
    ) -> MotionAction {
        if self
            .effective_ground_locomotor(entity)
            .ok()
            .flatten()
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
            .and_then(|locomotor| locomotor.speed)
            .unwrap_or(0)
            == 0
            || self.combined_modifier(entity, engine_schema::ModifierKind::MoveSpeed) <= 0
        {
            return MotionAction::Blocked(None);
        }
        let candidate = CellLease {
            surface: step.node.surface,
            cell: step.node.cell,
            slot: SubSlot::Whole,
        };
        if !self.surface_link_valid(entity, from, candidate) {
            return MotionAction::Blocked(None);
        }
        let Some(to) = self.movement.reservations.select_lease_node(
            &self.movement.occupancy,
            step.node,
            access,
            entity,
            Some(from.slot),
        ) else {
            if self.map.as_ref().is_some_and(|m| {
                m.surface_links(from.node())
                    .iter()
                    .any(|l| l.to == step.node && l.transit_ticks > 0)
            }) {
                return MotionAction::Blocked(None);
            }
            return match self.contact_candidates_node(entity, step.node, contact_budget) {
                Ok(Some(targets)) => MotionAction::Contact {
                    targets,
                    node: step.node,
                    via_link: true,
                },
                Ok(None) => MotionAction::Blocked(None),
                Err(()) => MotionAction::ContactDeferred,
            };
        };
        let Some(position) = slot_center(to, access.slots) else {
            return MotionAction::Blocked(None);
        };
        let Some(terrain) = self
            .map
            .as_deref()
            .and_then(|map| map.surface_cell(to.node()))
        else {
            return MotionAction::Blocked(None);
        };
        let Some(mut pose) = self.spatial_pose_slot(entity) else {
            return MotionAction::Blocked(None);
        };
        pose.position = position;
        pose.z = crate::world::entity_view::terrain_height(terrain, position);
        pose.surface_id = to.surface.0;
        let facing = self.movement.anchors[entity.slot as usize]
            .as_ref()
            .expect("active anchor")
            .facing;
        if !topology::attachment_positions_representable(
            &self.rules,
            &self.entities,
            entity,
            pose,
            facing,
        ) || !self.surface_link_valid(entity, from, to)
            || !self.movement.reservations.reserve_lease(
                &self.movement.occupancy,
                to,
                access,
                entity,
            )
        {
            return MotionAction::Blocked(None);
        }
        if !self
            .movement
            .reservations
            .release_lease(&self.movement.occupancy, from, entity)
        {
            self.movement
                .reservations
                .release_lease(&self.movement.occupancy, to, entity);
            return MotionAction::Blocked(None);
        }
        MotionAction::SurfaceLink { from, to }
    }

    pub(super) fn commit_surface_link(
        &mut self,
        entity: SlotHandle,
        from: CellLease,
        to: CellLease,
    ) -> bool {
        let index = entity.slot as usize;
        let Some(anchor) = self.movement.anchors.get(index).and_then(Option::as_ref) else {
            return false;
        };
        let exclusive = !anchor.nonexclusive;
        let access = if exclusive {
            self.ground_access(entity)
        } else {
            GroundAccess {
                house: self.entities.owners[index],
                slots: engine_schema::SubCellSlots::One,
            }
        };
        let valid_path = self
            .movement
            .units
            .get(entity.slot)
            .and_then(|unit| unit.path.front_step())
            .is_some_and(|step| step.via_link && step.node == to.node());
        if anchor.placement != Some(from)
            || !valid_path
            || !self.surface_link_valid(entity, from, to)
        {
            return false;
        }
        if exclusive && self.movement.occupancy.lease_for_node(from.node(), entity) != Some(from) {
            return false;
        }
        let Some(position) = slot_center(to, access.slots) else {
            return false;
        };
        let Some(terrain) = self
            .map
            .as_deref()
            .and_then(|map| map.surface_cell(to.node()))
        else {
            return false;
        };
        if exclusive {
            if !self.movement.occupancy.occupy_lease(entity, access, to) {
                return false;
            }
            assert!(
                self.movement.occupancy.release_lease(entity, from),
                "validated source lease"
            );
        }
        let mut pose = self.spatial_pose_slot(entity).expect("live movement actor");
        pose.position = position;
        pose.z = crate::world::entity_view::terrain_height(terrain, position);
        pose.surface_id = to.surface.0;
        let ticks = self
            .map
            .as_ref()
            .unwrap()
            .surface_links(from.node())
            .iter()
            .find(|link| link.to == to.node())
            .unwrap()
            .transit_ticks;
        if ticks == 0 {
            self.commit_spatial_pose(entity, pose);
        } else {
            // The only lease is now at the exit. Store its pose, but do not
            // briefly grant exit sight, contacts or spatial membership.
            self.remove_spatial_membership(entity);
            self.entities.positions[index] = pose.position;
            self.entities.heights[index] = pose.z;
            self.entities.surfaces[index] = pose.surface_id;
            self.surface_passability.crossings.insert(
                entity.slot,
                Crossing {
                    entity,
                    due: self.frame.saturating_add(u64::from(ticks)),
                    order: None,
                },
            );
            self.movement.active.set(index, false);
        }
        self.movement.anchors[index]
            .as_mut()
            .expect("validated anchor")
            .placement = Some(to);
        let unit = self
            .movement
            .units
            .get_mut(entity.slot)
            .expect("validated active unit");
        unit.entry_heading =
            crate::search::heading_index(from.cell, to.cell).or(unit.entry_heading);
        unit.path.pop_front();
        unit.set_straight(false);
        unit.retries = 0;
        unit.replans = 0;
        self.movement.moved_this_frame.set(index, true);
        if ticks > 0 {
            return true;
        }
        if (i64::from(from.cell.x) - i64::from(to.cell.x)).abs() > 1
            || (i64::from(from.cell.y) - i64::from(to.cell.y)).abs() > 1
        {
            self.presentation_teleport(entity);
        }
        self.note_cell_entry(entity, to.cell);
        true
    }
}

pub(crate) struct Crossing {
    pub(crate) entity: SlotHandle,
    due: u64,
    order: Option<(HouseId, Option<CellCoord>, bool)>,
}

impl Crossing {
    pub(crate) fn hash(&self, h: &mut crate::hash::Fnv) {
        h.u64(self.due);
        if let Some((house, goal, append)) = self.order {
            h.u8(1);
            h.u32(house.0);
            h.u8(u8::from(append));
            h.u8(u8::from(goal.is_some()));
            if let Some(cell) = goal {
                h.u32(cell.x as u32);
                h.u32(cell.y as u32);
            }
        } else {
            h.u8(0);
        }
    }
}

impl Sim {
    pub(crate) fn in_transit(&self, entity: SlotHandle) -> bool {
        self.surface_passability
            .crossings
            .get(entity.slot)
            .is_some_and(|t| t.entity == entity)
    }

    pub(super) fn redirect_transits(
        &mut self,
        units: &mut Vec<SlotHandle>,
        house: HouseId,
        goal: Option<CellCoord>,
        append: bool,
    ) {
        if self.surface_passability.crossings.slots.is_empty() {
            return;
        }
        units.retain(|unit| {
            if let Some(trip) = self
                .surface_passability
                .crossings
                .get_mut(unit.slot)
                .filter(|t| t.entity == *unit)
            {
                trip.order = Some((house, goal, append));
                false
            } else {
                true
            }
        });
    }

    pub(crate) fn finish_transits(&mut self) {
        if self.surface_passability.crossings.slots.is_empty() {
            return;
        }
        let mut ready: Vec<_> = self
            .surface_passability
            .crossings
            .values
            .iter()
            .filter_map(|trip| (trip.due <= self.frame).then_some(trip.entity))
            .collect();
        ready.sort_unstable();
        for entity in ready {
            let trip = self
                .surface_passability
                .crossings
                .remove(entity.slot)
                .unwrap();
            if !self.is_alive_slot(entity) {
                continue;
            }
            self.insert_spatial_membership(entity);
            self.presentation_teleport(entity);
            self.movement.active.set(entity.slot as usize, true);
            self.note_cell_entry(
                entity,
                self.entities.positions[entity.slot as usize].cell_floor(),
            );
            if let Some((house, goal, append)) = trip.order
                && self.owner_slot(entity) == Some(house)
            {
                if let Some(cell) = goal {
                    self.issue_combined_movement(house, &[entity], &[cell], append, false);
                } else {
                    self.issue_combined_stop(house, &[entity]);
                }
            }
        }
    }
}
