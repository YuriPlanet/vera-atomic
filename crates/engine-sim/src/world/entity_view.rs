// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// Sample the validated surface at the entity's exact position.
pub(crate) fn terrain_height(terrain: engine_map::TerrainCell, position: Position) -> SimFixed {
    let local = |bits: i64| bits.rem_euclid(1_i64 << 32);
    SimFixed::from_bits(
        engine_map::sample_ramp(
            terrain.height,
            terrain.ramp,
            local(position.x.to_bits()),
            local(position.y.to_bits()),
            engine_math::TERRAIN_LEVEL_Q32,
        )
        .expect("validated ramp and fixed-point position")
        .height,
    )
}

/// Already committed target intent, exposed only for presentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderAimTarget {
    Entity(EntityId),
    Cell(CellCoord),
    Surface(SurfaceTarget),
}

/// Borrowed render projection of a live, spatial entity. The internal slot is
/// never exposed and stays valid for the duration of the immutable visit.
pub struct RenderEntityView<'a> {
    pub entity: EntityId,
    pub pose: SpatialPose,
    pub facing: u16,
    pub aim_facing: Option<u16>,
    pub owner: HouseId,
    pub template: TemplateId,
    pub blueprint_pending: bool,
    pub health: Option<(i64, i64)>,
    pub teleport_seq: Option<u64>,
    /// A visible position discontinuity, without the count of prior jumps.
    pub teleported_this_frame: bool,
    sim: &'a Sim,
    slot: SlotHandle,
}

impl RenderEntityView<'_> {
    /// One sensor-authorized graphic, independent of the entity visibility check.
    /// No target identifier, queue or intermediate route is returned.
    pub fn observed_intent(
        &self,
        observer: HouseId,
        budget: &mut usize,
    ) -> Result<Option<crate::ObservedIntent>, crate::VisibilityError> {
        self.sim
            .observed_intent_slot(observer, self.slot, self, budget)
    }

    pub fn aim_target(&self) -> Option<RenderAimTarget> {
        let target = self.sim.force_attack_target(self.slot).or_else(|| {
            self.sim
                .live_combat_target(self.slot)
                .map(weapons::ForceTarget::HostileEntity)
        })?;
        match target {
            weapons::ForceTarget::Cell(cell) => Some(RenderAimTarget::Cell(cell)),
            weapons::ForceTarget::Surface(target) => Some(RenderAimTarget::Surface(target)),
            weapons::ForceTarget::Entity(slot) | weapons::ForceTarget::HostileEntity(slot) => self
                .sim
                .is_alive_slot(slot)
                .then(|| self.sim.registry.id(slot))
                .flatten()
                .map(RenderAimTarget::Entity),
        }
    }
    /// Visit authored bindings with the same shared budget and diagnostics as
    /// `Sim::visit_entity_bindings`, without resolving the external ID again.
    pub fn visit_bindings(
        &self,
        remaining: &mut usize,
        visitor: impl FnMut(Result<crate::EntityBindingValue, crate::EntityBindingError>),
    ) -> Result<(), crate::UiObservationError> {
        self.sim
            .visit_entity_bindings_slot(self.slot, remaining, visitor)
    }
}

impl Sim {
    /// Visit spatial live entities in stable slot order with one opaque-ID
    /// lookup per entity. This does not perform visibility or map filtering.
    pub fn visit_render_entities(&self, mut visitor: impl FnMut(RenderEntityView<'_>)) {
        for slot in self.slot_handles() {
            if !self.is_spatial(slot) {
                continue;
            }
            let i = slot.slot as usize;
            let template = self.entities.templates[i];
            let health = self.rules.templates()[template.0 as usize]
                .max_hp
                .and_then(|max| self.entities.health.get(slot.slot).map(|&hp| (hp, max)));
            let (teleport_seq, teleported_this_frame) = self.teleport_snapshot(slot);
            visitor(RenderEntityView {
                entity: self.registry.id(slot).expect("registered live entity"),
                pose: self.stored_spatial_pose(i),
                facing: self.facing_slot(slot).expect("live entity"),
                aim_facing: self.entities.aim_axes.get(slot.slot).and_then(|a| a.facing),
                owner: self.entities.owners[i],
                template,
                blueprint_pending: self.topology_blueprint_pending(slot),
                health,
                teleport_seq,
                teleported_this_frame,
                sim: self,
                slot,
            });
        }
    }

    /// Occupants in container order, excluding attachments. The caller must
    /// authorize observation of the host before reading its private cargo.
    pub fn container_templates(&self, id: EntityId) -> impl Iterator<Item = TemplateId> + '_ {
        self.registry
            .get(id)
            .filter(|&slot| self.is_alive_slot(slot))
            .into_iter()
            .flat_map(|host| self.container_children(host))
            .filter_map(|&child| self.template_slot(child))
    }

    /// Render a seat explicitly exposed by the host's appearance. The projection
    /// deliberately excludes the occupant's ID, orders, load and private state.
    pub fn seat_pose(&self, id: EntityId, index: usize) -> Option<(TemplateId, u16, Option<u16>)> {
        let host = self.registry.get(id)?;
        let child = *self.container_children(host).get(index)?;
        let child_id = self.registry.id(child)?;
        Some((
            self.template_slot(child)?,
            self.facing(child_id)?,
            self.aim_facing(child_id),
        ))
    }

    /// Presentation handoff for an explicitly visible seat. The last world
    /// position stays in the spatial store while the occupant is off-map.
    pub fn seat_origin(&self, id: EntityId, index: usize) -> Option<SpatialPose> {
        let host = self.registry.get(id)?;
        let child = *self.container_children(host).get(index)?;
        Some(self.stored_spatial_pose(child.slot as usize))
    }

    /// Match a seat to a reappearing world object by generation, never template.
    pub fn seat_handle(&self, id: EntityId, index: usize) -> Option<EntityId> {
        let host = self.registry.get(id)?;
        self.registry.id(*self.container_children(host).get(index)?)
    }

    /// Owner-authorized capacity projection. Keep one entry per occupied Pip.
    pub fn container_slots(&self, id: EntityId) -> impl Iterator<Item = TemplateId> + '_ {
        let host = self
            .template(id)
            .map(|t| &self.rules.templates()[t.0 as usize]);
        self.container_templates(id).flat_map(move |id| {
            std::iter::repeat_n(
                id,
                host.map_or(0, |def| {
                    def.slot_cost(self.rules.templates()[id.0 as usize].cargo_size)
                }),
            )
        })
    }

    pub fn entities(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.slot_handles()
            .map(|handle| self.registry.id(handle).expect("registered live entity"))
    }
    pub fn is_alive(&self, id: EntityId) -> bool {
        self.registry.get(id).is_some_and(|e| self.is_alive_slot(e))
    }
    /// Committed ground bay only. A reservation in transit or a blocked exit
    /// is not a parked guest. Callers must authorize both visible identities.
    pub fn parked_service_site(&self, guest: EntityId) -> Option<EntityId> {
        let visits = &self.entities.surface_visits;
        if visits.values.is_empty() {
            return None;
        }
        let visit = visits.get(self.registry.get(guest)?.slot)?;
        if visit.assignment.pending.is_some()
            || visit.phase != crate::motion::service::ServicePhase::Parked
        {
            return None;
        }
        self.registry.id(visit.host)
    }
    pub fn position(&self, id: EntityId) -> Option<Position> {
        self.position_slot(self.registry.get(id)?)
    }
    /// Logical age of a released cargo body. Falls out of scope at landing.
    pub fn delivery_age(&self, id: EntityId) -> Option<u32> {
        let body = self
            .entities
            .vector_bodies
            .get(self.registry.get(id)?.slot)?;
        body.resume_on_landing.then_some(body.age)
    }
    /// The same spatial anchor that an effect reads through FootprintCenter.
    pub fn footprint_center_position(&self, id: EntityId) -> Option<Position> {
        let entity = self.registry.get(id)?;
        Some(
            self.spatial
                .center(
                    self.template_slot(entity)?.0 as usize,
                    self.spatial_pose_slot(entity)?,
                )?
                .position,
        )
    }
    pub fn spatial_pose(&self, id: EntityId) -> Option<SpatialPose> {
        self.spatial_pose_slot(self.registry.get(id)?)
    }
    pub fn owner(&self, id: EntityId) -> Option<HouseId> {
        self.owner_slot(self.registry.get(id)?)
    }
    /// Read the current alliance of both Houses, including in-frame changes.
    pub fn houses_are_allied(&self, first: HouseId, second: HouseId) -> Option<bool> {
        let first = self.house_setup.get(first.0 as usize)?;
        let second = self.house_setup.get(second.0 as usize)?;
        Some(first.alliance == second.alliance)
    }
    pub fn template(&self, id: EntityId) -> Option<TemplateId> {
        self.template_slot(self.registry.get(id)?)
    }
    /// Whether this live entity is a blueprint awaiting placement.
    pub fn is_blueprint_pending(&self, id: EntityId) -> Option<bool> {
        let entity = self.registry.get(id)?;
        if !self.is_alive_slot(entity) {
            return None;
        }
        Some(self.topology_blueprint_pending(entity))
    }
    pub fn facing(&self, id: EntityId) -> Option<u16> {
        self.facing_slot(self.registry.get(id)?)
    }
    pub fn has_tag(&self, target: ScopeTarget, tag: TagId) -> bool {
        self.resolve_target(target)
            .is_some_and(|t| self.has_tag_slot(t, tag))
    }
    pub fn counter(&self, target: ScopeTarget, id: CounterId) -> Option<i64> {
        self.counter_slot(self.resolve_target(target)?, id)
    }
    pub(crate) fn resolve_target(&self, target: ScopeTarget) -> Option<SlotTarget> {
        Some(match target {
            ScopeTarget::Entity(e) => SlotTarget::Entity(self.registry.get(e)?),
            ScopeTarget::House(h) => SlotTarget::House(h),
            ScopeTarget::Ally(a) => SlotTarget::Ally(a),
            ScopeTarget::Side(s) => SlotTarget::Side(s),
            ScopeTarget::Global => SlotTarget::Global,
        })
    }
    pub(crate) fn orders_blocked(&self, actor: SlotHandle) -> bool {
        self.on_exit_track(actor)
            || self
                .entities
                .statuses
                .active(actor)
                .any(|id| self.rules.statuses[id.0 as usize].policy.block_orders)
    }
    pub(crate) fn movement_entities(&self, entities: &[EntityId]) -> Vec<SlotHandle> {
        let invalid = SlotHandle {
            slot: MAX_ENTITIES as u32,
            generation: 0,
        };
        entities
            .iter()
            .map(|&id| self.registry.get(id).unwrap_or(invalid))
            .filter(|&actor| actor == invalid || !self.orders_blocked(actor))
            .collect()
    }
    /// Live tag members in the same slot order as slot_handles, including contained entities.
    pub(crate) fn tagged_handles(&self, tag: TagId) -> impl Iterator<Item = SlotHandle> + '_ {
        self.entities.entity_tags[tag.0 as usize]
            .iter()
            .flat_map(|bits| bits.iter())
            .map(|slot| SlotHandle {
                slot: slot as u32,
                generation: self.entities.generations[slot],
            })
    }

    pub(crate) fn slot_handles(&self) -> impl Iterator<Item = SlotHandle> + '_ {
        self.entities
            .live
            .iter()
            .enumerate()
            .filter(|(_, live)| **live)
            .map(|(slot, _)| SlotHandle {
                slot: slot as u32,
                generation: self.entities.generations[slot],
            })
    }
    #[inline]
    pub(crate) fn is_alive_slot(&self, entity: SlotHandle) -> bool {
        self.entities
            .live
            .get(entity.slot as usize)
            .copied()
            .unwrap_or(false)
            && self.entities.generations[entity.slot as usize] == entity.generation
    }
    pub(crate) fn is_parked_service_client(&self, entity: SlotHandle) -> bool {
        self.is_alive_slot(entity)
            && self
                .entities
                .vector_bodies
                .get(entity.slot)
                .and_then(|body| body.service_lease())
                .is_some_and(|lease| {
                    lease.phase == crate::air_flight::ServicePhase::Parked
                        && self
                            .rules
                            .queue_managers
                            .get(lease.assignment.0 as usize)
                            .and_then(|queue| queue.service)
                            .is_some_and(|service| service.off_map)
                })
    }
    pub(crate) fn position_slot(&self, entity: SlotHandle) -> Option<Position> {
        (self.is_alive_slot(entity) && self.is_spatial(entity))
            .then(|| self.entities.positions[entity.slot as usize])
    }
    #[inline]
    pub(crate) fn spatial_pose_slot(&self, entity: SlotHandle) -> Option<SpatialPose> {
        (self.is_alive_slot(entity) && self.is_spatial(entity))
            .then(|| self.stored_spatial_pose(entity.slot as usize))
    }
    #[inline]
    pub(crate) fn stored_spatial_pose(&self, i: usize) -> SpatialPose {
        SpatialPose {
            position: self.entities.positions[i],
            z: self.entities.heights[i],
            layer: self.entities.layers[i],
            surface_id: self.entities.surfaces[i],
        }
    }
    #[inline]
    pub(crate) fn indexed_pose(&self, slot: u32) -> Option<(SlotHandle, SpatialPose)> {
        let entity = SlotHandle {
            slot,
            generation: *self.entities.generations.get(slot as usize)?,
        };
        Some((entity, self.spatial_pose_slot(entity)?))
    }
    pub(crate) fn terrain_z(&self, position: Position) -> Option<SimFixed> {
        let cell = self.map.as_ref()?.cell(position.cell_floor())?;
        Some(terrain_height(cell, position))
    }
    /// Player input must not query the state of a hidden span. Area orders
    /// without a node retain their own target policy.
    pub(crate) fn authorized_surface(
        &self,
        observer: crate::HouseId,
        target: SurfaceTarget,
    ) -> Option<SpatialPose> {
        if self.fog_at(observer, target.node.cell) != Some(crate::FogCell::Visible) {
            return None;
        }
        self.surface_target_pose(target)
    }
    /// Terrain only. Keep a bridge deck distinct from the water underneath.
    pub(crate) fn surface_land(&self, node: engine_map::SurfaceNode) -> Option<u8> {
        self.map
            .as_ref()?
            .surface_cell(node)
            .map(|cell| cell.land_type)
    }
    /// Resolve an explicit surface point, including authored surface 0.
    pub fn surface_target_pose(&self, target: SurfaceTarget) -> Option<SpatialPose> {
        let map = self.map.as_ref()?;
        if target.position.cell_floor() != target.node.cell || !self.surface_enabled(target.node) {
            return None;
        }
        let terrain = map.surface_cell(target.node)?;
        Some(SpatialPose {
            position: target.position,
            z: terrain_height(terrain, target.position),
            layer: Layer::Ground,
            surface_id: target.node.surface.0,
        })
    }
    pub(crate) fn ground_pose_at_cell(&self, cell: CellCoord) -> Option<SpatialPose> {
        let position = Position::at_cell_center(cell);
        Some(SpatialPose {
            position,
            z: self.terrain_z(position)?,
            layer: Layer::Ground,
            surface_id: 0,
        })
    }
    pub(crate) fn commit_spatial_pose(&mut self, entity: SlotHandle, pose: SpatialPose) {
        self.commit_spatial_path(entity, pose, &[]);
    }
    pub(crate) fn commit_spatial_path(
        &mut self,
        entity: SlotHandle,
        pose: SpatialPose,
        crossed: &[Option<CellCoord>],
    ) {
        let old = self.spatial_pose_slot(entity).expect("live entity");
        if self.watches.is_some()
            && !self.topology_blueprint_pending(entity)
            && (old != pose || !crossed.is_empty())
        {
            self.watch_pose(entity, Some(old), Some(pose), crossed);
        }
        let moved = old.position != pose.position;
        if self.fog.is_some()
            && moved
            && !self.topology_blueprint_pending(entity)
            && old.position.cell_floor() != pose.position.cell_floor()
        {
            let i = entity.slot as usize;
            let owner = self.entities.owners[i];
            let template = self.entities.templates[i];
            self.fog_move_sight(
                owner,
                template,
                old.position.cell_floor(),
                pose.position.cell_floor(),
            );
        }
        let reclassified = old.layer != pose.layer || old.surface_id != pose.surface_id;
        if (moved || reclassified)
            && self.contact_spatial(entity)
            && self.nonexclusive_entity(entity)
        {
            let old_ground = old.layer == Layer::Ground;
            let new_ground = pose.layer == Layer::Ground;
            if old_ground
                && (!new_ground
                    || reclassified
                    || old.position.cell_floor() != pose.position.cell_floor())
            {
                self.remove_nonexclusive_node(
                    entity,
                    engine_map::SurfaceNode {
                        surface: engine_map::SurfaceId(old.surface_id),
                        cell: old.position.cell_floor(),
                    },
                );
            }
            if new_ground
                && (!old_ground
                    || reclassified
                    || old.position.cell_floor() != pose.position.cell_floor())
            {
                self.add_nonexclusive_node(
                    entity,
                    engine_map::SurfaceNode {
                        surface: engine_map::SurfaceId(pose.surface_id),
                        cell: pose.position.cell_floor(),
                    },
                );
            }
        }
        if moved || reclassified {
            let vitality = self.entities.health.get(entity.slot).is_some();
            let old_membership = spatial::Membership::for_pose(old, vitality);
            let new_membership = spatial::Membership::for_pose(pose, vitality);
            if old_membership == new_membership {
                self.spatial
                    .moved(entity, old.position, pose.position, old_membership);
            } else {
                self.spatial.remove(entity, old.position, old_membership);
                self.spatial.insert(entity, pose.position, new_membership);
            }
        }
        let i = entity.slot as usize;
        if moved {
            self.entities.positions[i] = pose.position;
        }
        self.entities.heights[i] = pose.z;
        if reclassified {
            self.entities.layers[i] = pose.layer;
            self.entities.surfaces[i] = pose.surface_id;
        }
    }
    pub fn frame(&self) -> u64 {
        self.frame
    }
    pub(crate) fn owner_slot(&self, entity: SlotHandle) -> Option<HouseId> {
        self.is_alive_slot(entity)
            .then(|| self.entities.owners[entity.slot as usize])
    }
    pub(crate) fn template_slot(&self, entity: SlotHandle) -> Option<TemplateId> {
        self.is_alive_slot(entity)
            .then(|| self.entities.templates[entity.slot as usize])
    }
    pub(crate) fn facing_slot(&self, entity: SlotHandle) -> Option<u16> {
        self.is_alive_slot(entity).then(|| {
            self.entities
                .vector_bodies
                .get(entity.slot)
                .map_or_else(|| self.topology_facing(entity), |body| body.facing())
        })
    }
    pub(crate) fn has_tag_slot(&self, target: SlotTarget, tag: TagId) -> bool {
        let i = tag.0 as usize;
        match target {
            SlotTarget::Entity(e) => {
                self.is_alive_slot(e)
                    && self
                        .entities
                        .entity_tags
                        .get(i)
                        .and_then(Option::as_ref)
                        .is_some_and(|s| s.contains(e.slot as usize))
            }
            SlotTarget::House(h) => self
                .houses
                .get(h.0 as usize)
                .is_some_and(|house| house.tags.contains(i)),
            target => self
                .group(target)
                .is_some_and(|group| group.tags.contains(tag.0 as usize)),
        }
    }
    pub(crate) fn counter_slot(&self, target: SlotTarget, id: CounterId) -> Option<i64> {
        let def = self.rules.counters().get(id.0 as usize)?;
        match (target, def.scope) {
            (SlotTarget::Entity(e), Scope::Entity) if self.is_alive_slot(e) => Some(
                self.entities.entity_counters[id.0 as usize]
                    .as_ref()
                    .and_then(|s| s.get(e.slot))
                    .copied()
                    .unwrap_or(def.initial),
            ),
            (SlotTarget::House(h), Scope::House) => self.houses.get(h.0 as usize).map(|house| {
                let cash = house.counters[self.house_counter_index[id.0 as usize].unwrap()];
                def.reserve.as_ref().map_or(cash, |r| {
                    (i128::from(cash) + self.reserve_value(h, r)).min(i128::from(def.max)) as i64
                })
            }),
            (target @ SlotTarget::Ally(_), Scope::Ally)
            | (target @ SlotTarget::Global, Scope::Global) => {
                Some(self.group(target).map_or(def.initial, |group| {
                    group
                        .counters
                        .binary_search_by_key(&id, |entry| entry.0)
                        .ok()
                        .map_or(def.initial, |i| group.counters[i].1)
                }))
            }
            _ => None,
        }
    }
}
