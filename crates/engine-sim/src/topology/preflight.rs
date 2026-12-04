// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, deterministic preflight for simultaneous topology changes.
use super::preview::{BlueprintPreview, BlueprintPreviewCell, BlueprintPreviewError};
use super::*;
use engine_map::CellBounds;

pub(crate) const MAX_TOPOLOGY_OPS: usize = 4096;
pub(crate) const MAX_TOPOLOGY_WORK: usize = 65_536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TopologyPreflightError {
    Invalid,
    Budget,
}

type Result<T> = std::result::Result<T, TopologyPreflightError>;

struct Work<'a> {
    remaining: &'a mut usize,
    spent: usize,
}
impl Work<'_> {
    fn charge(&mut self, amount: usize) -> Result<()> {
        if amount > *self.remaining || amount > MAX_TOPOLOGY_WORK - self.spent {
            return Err(TopologyPreflightError::Budget);
        }
        *self.remaining -= amount;
        self.spent += amount;
        Ok(())
    }
}

// At most 64 outer pointers on a 512x512 map. Pages are allocated only when claimed.
struct Reservations {
    bounds: Option<CellBounds>,
    pages: Vec<Option<Box<[u64; 64]>>>,
}
impl Reservations {
    fn new(map: Option<&StaticMap>) -> Self {
        let bounds = map.and_then(StaticMap::bounds);
        let pages = (0..bounds.map_or(0, |bounds| bounds.len().div_ceil(4096)))
            .map(|_| None)
            .collect();
        Self { bounds, pages }
    }
    fn contains(&self, cell: CellCoord) -> bool {
        let Some(index) = self
            .bounds
            .and_then(|bounds| bounds.index(cell))
            .map(|i| i.as_usize())
        else {
            return false;
        };
        self.pages[index / 4096]
            .as_ref()
            .is_some_and(|page| page[(index % 4096) / 64] & (1 << (index % 64)) != 0)
    }
    fn reserve(&mut self, cells: &[CellCoord]) {
        for &cell in cells {
            let index = self
                .bounds
                .and_then(|bounds| bounds.index(cell))
                .expect("checked cell")
                .as_usize();
            let page = self.pages[index / 4096].get_or_insert_with(|| Box::new([0; 64]));
            page[(index % 4096) / 64] |= 1 << (index % 64);
        }
    }
}

#[derive(Clone, Copy)]
struct Capacity {
    host: SlotHandle,
    remaining: usize,
}

// Slots are bounded by MAX_ENTITIES; no host list is scanned more than once.
struct Capacities(Vec<Option<Box<[Option<Capacity>; 256]>>>);
impl Capacities {
    fn new(slot_count: usize) -> Self {
        Self((0..slot_count.div_ceil(256)).map(|_| None).collect())
    }
    fn admit(&mut self, sim: &Sim, host: SlotHandle, work: &mut Work<'_>) -> Result<()> {
        let slot = host.slot as usize;
        let page = self.0[slot / 256].get_or_insert_with(|| Box::new([None; 256]));
        let entry = &mut page[slot % 256];
        if entry.is_none() {
            let max = sim.rules.templates()[sim.entities.templates[slot].0 as usize]
                .container_capacity
                .ok_or(TopologyPreflightError::Invalid)? as usize;
            let children = sim.container_children(host);
            work.charge(children.len())?;
            let current = children.len();
            *entry = Some(Capacity {
                host,
                remaining: max.saturating_sub(current),
            });
        }
        let capacity = entry.as_mut().expect("capacity initialized");
        if capacity.host != host || capacity.remaining == 0 {
            return Err(TopologyPreflightError::Invalid);
        }
        capacity.remaining -= 1;
        Ok(())
    }
}

impl Sim {
    /// Preview a hypothetical anchor without changing the blueprint or world.
    /// Confirmation revalidates against the current authoritative world.
    pub fn preview_blueprint_at(
        &self,
        observer: HouseId,
        entity: EntityId,
        anchor: CellCoord,
    ) -> std::result::Result<BlueprintPreview, BlueprintPreviewError> {
        let mut remaining = MAX_TOPOLOGY_WORK;
        self.preview_blueprint_at_bounded(observer, entity, anchor, &mut remaining)
    }

    pub fn preview_blueprint_at_bounded(
        &self,
        observer: HouseId,
        entity: EntityId,
        anchor: CellCoord,
        remaining: &mut usize,
    ) -> std::result::Result<BlueprintPreview, BlueprintPreviewError> {
        use BlueprintPreviewError as E;
        let entity = self
            .ui_owned(observer, entity)
            .map_err(|error| match error {
                crate::UiObservationError::InvalidHouse => E::InvalidHouse,
                crate::UiObservationError::InvalidEntity => E::InvalidEntity,
                crate::UiObservationError::NotOwner => E::NotOwner,
                _ => E::InvalidEntity,
            })?;
        let state = self.topology_state(entity);
        if !state.blueprint || state.parent.is_some() || self.spatial_pose_slot(entity).is_none() {
            return Err(E::NotBlueprint);
        }
        if self.map.is_none() {
            return Err(E::NoMap);
        }
        let mut work = Work {
            remaining,
            spent: 0,
        };
        // The existing single-operation preflight charges four units first.
        work.charge(4).map_err(|_| E::BudgetExceeded)?;
        let cells = self
            .preflight_footprint(entity, anchor, &mut work)
            .map_err(|_| E::BudgetExceeded)?
            .ok_or(E::CoordinateOverflow)?;
        let cells: Vec<_> = cells
            .into_iter()
            .map(|cell| BlueprintPreviewCell {
                cell,
                available: self.preflight_cell_available(cell, None, 1),
            })
            .collect();
        let valid = cells.iter().all(|cell| cell.available);
        Ok(BlueprintPreview {
            anchor,
            cells,
            valid,
        })
    }

    /// Authority-side check; access policy belongs to the bound effect selector.
    pub(crate) fn check_place_at_bounded(
        &self,
        entity: SlotHandle,
        anchor: CellCoord,
        remaining: &mut usize,
    ) -> Result<Option<Vec<CellCoord>>> {
        if !self.is_alive_slot(entity)
            || !self.topology_state(entity).blueprint
            || self.topology_state(entity).parent.is_some()
            || self.spatial_pose_slot(entity).is_none()
            || self.map.is_none()
        {
            return Err(TopologyPreflightError::Invalid);
        }
        let mut work = Work {
            remaining,
            spent: 0,
        };
        work.charge(4)?;
        let Some(cells) = self.preflight_footprint(entity, anchor, &mut work)? else {
            return Ok(None);
        };
        if cells
            .iter()
            .all(|&cell| self.preflight_cell_available(cell, None, 1))
        {
            Ok(Some(cells))
        } else {
            Ok(None)
        }
    }

    /// Test helper for a standalone topology bucket.
    #[cfg(test)]
    pub(crate) fn prepare_topology(&self, ops: &[TopologyOp]) -> Option<Vec<PreparedTopology>> {
        let mut work = MAX_TOPOLOGY_WORK;
        self.prepare_topology_bounded(ops, &mut work).ok()
    }

    /// Charges work before each bounded operation, without mutating simulation state.
    pub(crate) fn prepare_topology_bounded(
        &self,
        ops: &[TopologyOp],
        remaining: &mut usize,
    ) -> Result<Vec<PreparedTopology>> {
        let mut work = Work {
            remaining,
            spent: 0,
        };
        if ops.len() > MAX_TOPOLOGY_OPS {
            return Err(TopologyPreflightError::Budget);
        }
        let log = usize::BITS as usize - (ops.len().max(2) - 1).leading_zeros() as usize;
        work.charge(ops.len() * (2 * log + 2))?;
        let mut sorted = ops.to_vec();
        sorted.sort_unstable_by_key(|op| op.entity());
        if sorted
            .windows(2)
            .any(|pair| pair[0].entity() == pair[1].entity())
        {
            return Err(TopologyPreflightError::Invalid);
        }
        let mut reserved = Reservations::new(self.map.as_deref());
        let mut capacity = Capacities::new(self.entities.live.len());
        let mut out = Vec::with_capacity(sorted.len());
        for &op in &sorted {
            let entity = op.entity();
            if !self.is_alive_slot(entity)
                || self
                    .entities
                    .vector_bodies
                    .get(entity.slot)
                    .is_some_and(|body| body.phase == crate::vector_body::MotionPhase::Body)
            {
                return Err(TopologyPreflightError::Invalid);
            }
            let state = self.topology_state(entity);
            let (pose, cells) = match op {
                TopologyOp::Enter { host, .. } | TopologyOp::Attach { host, .. } => {
                    if !self.is_alive_slot(host)
                        || host == entity
                        || self.entities.vector_bodies.get(host.slot).is_some()
                        || self.entities.vector_bodies.get(entity.slot).is_some()
                        || state.parent.is_some()
                        || state.blueprint
                        || self.topology_state(host).parent.is_some()
                        || self.topology_state(host).blueprint
                        || self.has_children(entity)
                        || sorted.binary_search_by_key(&host, |op| op.entity()).is_ok()
                    {
                        return Err(TopologyPreflightError::Invalid);
                    }
                    match op {
                        TopologyOp::Enter { .. } => {
                            capacity.admit(self, host, &mut work)?;
                            (None, Vec::new())
                        }
                        TopologyOp::Attach { .. } => {
                            if self.movement.in_transit(host) {
                                return Err(TopologyPreflightError::Invalid);
                            }
                            (
                                Some(
                                    self.attachment_pose(entity, host)
                                        .ok_or(TopologyPreflightError::Invalid)?,
                                ),
                                Vec::new(),
                            )
                        }
                        _ => unreachable!(),
                    }
                }
                TopologyOp::Exit { .. } | TopologyOp::Detach { .. } => {
                    let host = match (op, state.parent) {
                        (TopologyOp::Exit { .. }, Some(Parent::Container(host)))
                        | (TopologyOp::Detach { .. }, Some(Parent::Attachment(host))) => host,
                        _ => return Err(TopologyPreflightError::Invalid),
                    };
                    let (pose, cells) = self
                        .preflight_exit(entity, host, &reserved, &mut work)?
                        .ok_or(TopologyPreflightError::Invalid)?;
                    if !self.nonexclusive_entity(entity) {
                        reserved.reserve(&cells);
                    }
                    (Some(pose), cells)
                }
                TopologyOp::Place { .. } => {
                    if !state.blueprint || state.parent.is_some() {
                        return Err(TopologyPreflightError::Invalid);
                    }
                    let pose = self
                        .spatial_pose_slot(entity)
                        .ok_or(TopologyPreflightError::Invalid)?;
                    let cells = self
                        .preflight_cells(entity, pose.position.cell_floor(), &reserved, &mut work)?
                        .ok_or(TopologyPreflightError::Invalid)?;
                    if !self.nonexclusive_entity(entity) {
                        reserved.reserve(&cells);
                    }
                    (Some(pose), cells)
                }
                TopologyOp::PlaceAt { cell, .. } => {
                    if !state.blueprint || state.parent.is_some() {
                        return Err(TopologyPreflightError::Invalid);
                    }
                    let mut pose = self
                        .spatial_pose_slot(entity)
                        .ok_or(TopologyPreflightError::Invalid)?;
                    let cells = self
                        .preflight_cells(entity, cell, &reserved, &mut work)?
                        .ok_or(TopologyPreflightError::Invalid)?;
                    let position = Position {
                        x: SimFixed::from_bits((i64::from(cell.x) << 32) + (1 << 31)),
                        y: SimFixed::from_bits((i64::from(cell.y) << 32) + (1 << 31)),
                    };
                    pose.z = self
                        .terrain_z(position)
                        .ok_or(TopologyPreflightError::Invalid)?;
                    pose.position = position;
                    if !self.nonexclusive_entity(entity) {
                        reserved.reserve(&cells);
                    }
                    (Some(pose), cells)
                }
            };
            out.push(PreparedTopology { op, pose, cells });
        }
        Ok(out)
    }

    fn preflight_cells(
        &self,
        entity: SlotHandle,
        center: CellCoord,
        reserved: &Reservations,
        work: &mut Work<'_>,
    ) -> Result<Option<Vec<CellCoord>>> {
        let Some(cells) = self.preflight_footprint(entity, center, work)? else {
            return Ok(None);
        };
        let template =
            &self.rules.templates()[self.entities.templates[entity.slot as usize].0 as usize];
        let locomotor = (!self.topology_state(entity).blueprint)
            .then_some(template.locomotor)
            .flatten()
            .and_then(|id| self.rules.locomotors.get(id.0 as usize));
        let surfaces = locomotor.map_or(1, |locomotor| locomotor.surfaces.0);
        let nonexclusive = self.nonexclusive_entity(entity);
        let surface_neutral = nonexclusive && locomotor.is_none();
        if cells.iter().all(|&cell| {
            (if nonexclusive {
                self.map
                    .as_ref()
                    .and_then(|map| map.cell(cell))
                    .is_some_and(|terrain| {
                        if surface_neutral {
                            !terrain.blocked
                        } else {
                            terrain.allows_surface(surfaces)
                        }
                    })
            } else {
                self.preflight_cell_available(cell, Some(reserved), surfaces)
            }) && locomotor.is_none_or(|locomotor| {
                self.map
                    .as_ref()
                    .and_then(|map| map.cell(cell))
                    .is_some_and(|terrain| {
                        locomotor.speed_by_land[usize::from(terrain.land_type)] > 0
                    })
            })
        }) {
            Ok(Some(cells))
        } else {
            Ok(None)
        }
    }

    fn preflight_footprint(
        &self,
        entity: SlotHandle,
        center: CellCoord,
        work: &mut Work<'_>,
    ) -> Result<Option<Vec<CellCoord>>> {
        let template = self.entities.templates[entity.slot as usize];
        let len = self.rules.templates()[template.0 as usize]
            .footprint
            .len()
            .max(1);
        work.charge(len * 3)?;
        Ok(self.template_cells(template, center))
    }

    fn preflight_cell_available(
        &self,
        cell: CellCoord,
        reserved: Option<&Reservations>,
        surfaces: u8,
    ) -> bool {
        self.movement.cell_available(self.map.as_deref(), cell)
            && self.map.as_ref().is_some_and(|map| {
                map.cell(cell)
                    .is_some_and(|terrain| terrain.allows_surface(surfaces))
            })
            && !reserved.is_some_and(|reserved| reserved.contains(cell))
    }

    fn preflight_exit(
        &self,
        entity: SlotHandle,
        host: SlotHandle,
        reserved: &Reservations,
        work: &mut Work<'_>,
    ) -> Result<Option<(SpatialPose, Vec<CellCoord>)>> {
        let Some(origin) = self
            .spatial_pose_slot(host)
            .map(|pose| pose.position.cell_floor())
        else {
            return Ok(None);
        };
        let footprint = &self.rules.templates()
            [self.entities.templates[host.slot as usize].0 as usize]
            .footprint;
        // A multi-cell host visits authored footprint offsets in order; each cell
        // uses the same eight directions as the legacy single-cell search.
        // Duplicate candidates are permitted and each attempt consumes work.
        let offsets = if footprint.len() <= 1 {
            &[(0, 0)][..]
        } else {
            footprint.as_slice()
        };
        for &(fx, fy) in offsets {
            if footprint.len() > 1 {
                work.charge(1)?;
            }
            let (Some(base_x), Some(base_y)) = (origin.x.checked_add(fx), origin.y.checked_add(fy))
            else {
                continue;
            };
            for (dx, dy) in [
                (0, -1),
                (1, 0),
                (0, 1),
                (-1, 0),
                (1, -1),
                (1, 1),
                (-1, 1),
                (-1, -1),
            ] {
                work.charge(1)?;
                let (Some(x), Some(y)) = (base_x.checked_add(dx), base_y.checked_add(dy)) else {
                    continue;
                };
                let cell = CellCoord { x, y };
                if let Some(cells) = self.preflight_cells(entity, cell, reserved, work)? {
                    let position = Position {
                        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
                        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
                    };
                    let Some(z) = self.terrain_z(position) else {
                        return Ok(None);
                    };
                    return Ok(Some((
                        SpatialPose {
                            position,
                            z,
                            layer: Layer::Ground,
                            surface_id: 0,
                        },
                        cells,
                    )));
                }
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::TerrainCell;

    #[test]
    fn reservations_page_large_disjoint_claims_and_find_conflicts() {
        let map = StaticMap::from_cells(
            (0..256)
                .flat_map(|y| {
                    (0..256).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                land_type: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap();
        let mut reserved = Reservations::new(Some(&map));
        assert!(reserved.pages.iter().all(Option::is_none));
        for y in 0..256 {
            for x in 0..256 {
                let cell = CellCoord { x, y };
                assert!(!reserved.contains(cell));
                reserved.reserve(&[cell]);
                assert!(reserved.contains(cell));
            }
        }
        assert!(reserved.contains(CellCoord { x: 0, y: 0 }));
        assert!(reserved.contains(CellCoord { x: 255, y: 255 }));
        assert!(!reserved.contains(CellCoord { x: 256, y: 0 }));
        assert_eq!(
            reserved.pages.iter().filter(|page| page.is_some()).count(),
            16
        );
    }
}
