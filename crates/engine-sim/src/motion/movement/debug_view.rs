// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Opt-in, read-only movement inspection. Nothing here enters simulation state.
use super::*;

#[derive(Clone, Copy, Debug)]
pub struct DebugLease {
    pub cell: CellCoord,
    pub surface: u16,
    /// None means the whole cell, otherwise the shared subcell index.
    pub subcell: Option<u8>,
}

impl From<CellLease> for DebugLease {
    fn from(lease: CellLease) -> Self {
        Self {
            cell: lease.cell,
            surface: lease.surface.0,
            subcell: match lease.slot {
                SubSlot::Whole => None,
                SubSlot::Shared(i) => Some(i),
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct DebugArc {
    pub start: Position,
    pub control: Position,
    pub end: Position,
    pub progress: u64,
}

#[derive(Clone, Debug)]
pub struct DebugMovement {
    pub path: Vec<DebugPathStep>,
    pub arc: Option<DebugArc>,
    pub goal: Option<engine_map::SurfaceNode>,
    pub occupied: Option<DebugLease>,
    pub reserved: Option<DebugLease>,
    pub order: Option<&'static str>,
    /// Free-space velocity in Q32.32 units per frame, when a vector body exists.
    pub velocity_q32: Option<[i64; 3]>,
    /// Ground acceleration/slowdown factor in Q32.32, not instantaneous velocity.
    pub ground_speed_fraction: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DebugPathStep {
    pub node: engine_map::SurfaceNode,
    pub via_link: bool,
}

impl Sim {
    /// Current and queued command destinations, without the internal path,
    /// yielding manoeuvres or temporary reservations. True marks attack-move.
    pub fn movement_destinations(
        &self,
        id: EntityId,
    ) -> impl Iterator<Item = (CellCoord, bool)> + '_ {
        self.registry
            .get(id)
            .filter(|&slot| self.is_alive_slot(slot))
            .into_iter()
            .flat_map(|slot| self.ordered_destinations(slot))
            .map(|(cell, _, attack)| (cell, attack))
    }

    pub(crate) fn ordered_destinations(
        &self,
        slot: SlotHandle,
    ) -> impl DoubleEndedIterator<Item = (CellCoord, Option<engine_map::SurfaceId>, bool)> + '_
    {
        self.movement
            .units
            .get(slot.slot)
            .into_iter()
            .flat_map(|unit| &unit.orders)
            .filter(|order| {
                matches!(
                    order.kind,
                    OrderKind::Move
                        | OrderKind::AttackMove
                        | OrderKind::Patrol
                        | OrderKind::Guard
                        | OrderKind::Sentry
                )
            })
            .flat_map(|order| {
                order
                    .points
                    .iter()
                    .skip(order.index)
                    .map(move |&point| (point, order.surface, order.kind == OrderKind::AttackMove))
            })
    }

    /// Inspect a live entity's ground movement without modifying the simulation.
    pub fn debug_movement(&self, id: EntityId) -> Option<DebugMovement> {
        let entity = self.registry.get(id)?;
        if !self.is_alive_slot(entity) {
            return None;
        }
        let unit = self.movement.units.get(entity.slot);
        let anchor = self
            .movement
            .anchors
            .get(entity.slot as usize)
            .and_then(Option::as_ref);
        let order = unit.and_then(|u| u.orders.front());
        Some(DebugMovement {
            path: unit.map_or_else(Vec::new, |u| {
                u.path
                    .steps()
                    .map(|step| DebugPathStep {
                        node: step.node,
                        via_link: step.via_link,
                    })
                    .collect()
            }),
            arc: unit.and_then(|u| u.arc()).map(|arc| DebugArc {
                start: arc.curve.start,
                control: arc.curve.control,
                end: arc.curve.end,
                progress: arc.t,
            }),
            goal: order.and_then(|o| {
                o.points
                    .get(o.index)
                    .copied()
                    .map(|goal| engine_map::SurfaceNode {
                        cell: unit.map_or(goal, |u| u.effective_path_goal(goal)),
                        surface: o
                            .surface
                            .or_else(|| anchor.and_then(|a| a.placement.map(|p| p.surface)))
                            .unwrap_or(engine_map::SurfaceId(0)),
                    })
            }),
            occupied: anchor.and_then(|a| a.placement).map(Into::into),
            reserved: unit.and_then(|u| u.reserved()).map(Into::into),
            order: order.map(|o| match o.kind {
                OrderKind::Move => "Move",
                OrderKind::Patrol => "Patrol",
                OrderKind::YieldPending => "YieldPending",
                OrderKind::Yielding => "Yielding",
                OrderKind::AttackMove => "AttackMove",
                OrderKind::Guard => "Guard",
                OrderKind::Sentry => "Sentry",
                OrderKind::Stopping => "Stopping",
                OrderKind::ForceHold => "ForceHold",
                OrderKind::YieldWaiting => "YieldWaiting",
            }),
            velocity_q32: self.entities.vector_bodies.get(entity.slot).map(|body| {
                let v = body.motion.velocity;
                [v.x, v.y, v.z]
            }),
            ground_speed_fraction: unit.map(|u| u.speed_fraction),
        })
    }

    /// The actual navigation map, including surfaces compiled from rules.
    pub fn debug_navigation_map(&self) -> Option<&StaticMap> {
        self.map.as_deref()
    }

    /// Read committed occupancy on a particular surface.
    pub fn debug_node_occupied(&self, node: engine_map::SurfaceNode) -> bool {
        self.movement.occupancy.snapshot_node(node).is_occupied()
            || self.movement.occupancy.is_footprint_node(node)
    }

    /// Committed movement leases, including reservations owned by other entities.
    pub fn debug_reservations(&self) -> impl Iterator<Item = DebugLease> + '_ {
        self.slot_handles().filter_map(|entity| {
            self.movement
                .units
                .get(entity.slot)
                .and_then(|unit| unit.reserved())
                .map(Into::into)
        })
    }
}
