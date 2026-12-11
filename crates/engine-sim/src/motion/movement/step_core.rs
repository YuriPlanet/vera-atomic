// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared geometry and reservation staging for adjacent ground steps.
use super::*;

/// Sample the same continuous surface height for planning and commit.
#[inline]
pub(super) fn terrain_height(
    map: &StaticMap,
    node: engine_map::SurfaceNode,
    position: Position,
) -> Option<SimFixed> {
    map.surface_cell(node)
        .map(|terrain| crate::world::entity_view::terrain_height(terrain, position))
}

pub(super) struct PreparedGeometry {
    travel: subcell_motion::DirectTravel,
    probe: Option<subcell_motion::DirectProbe>,
    shared: bool,
}

pub(super) struct StepGeometry {
    pub position: Position,
    pub arrived: bool,
    pub spent: Option<u128>,
    pub direct: Option<subcell_motion::DirectStep>,
}

/// Probe first against the common read view, before mutating frame budgets.
#[inline]
pub(super) fn prepare_geometry(
    sim: &Sim,
    travel: subcell_motion::DirectTravel,
    shared: bool,
) -> PreparedGeometry {
    let probe = shared.then(|| subcell_motion::loose_step(sim, travel));
    prepare_geometry_with_probe(travel, shared, probe)
}

pub(super) fn prepare_geometry_with_probe(
    travel: subcell_motion::DirectTravel,
    shared: bool,
    probe: Option<subcell_motion::DirectProbe>,
) -> PreparedGeometry {
    PreparedGeometry {
        travel,
        probe,
        shared,
    }
}

/// Every probe is charged before admission checks, including a rejected one.
#[inline]
pub(super) fn finish_geometry(movement: &mut Movement, prepared: PreparedGeometry) -> StepGeometry {
    let travel = prepared.travel;
    let direct = subcell_motion::charge_direct(movement, prepared.probe);
    let (position, arrived, spent) = if let Some(direct) = &direct {
        (direct.position, direct.arrived, None)
    } else if subcell_motion::needs_portal(
        travel.current,
        travel.target,
        travel.from,
        travel.to,
        prepared.shared,
    ) {
        let (position, arrived, spent) = subcell_motion::step(
            travel.current,
            travel.from,
            travel.to,
            travel.target,
            travel.speed,
        );
        (position, arrived, Some(spent))
    } else {
        let (position, arrived) = straight::step(travel.current, travel.target, travel.speed);
        (position, arrived, None)
    };
    StepGeometry {
        position,
        arrived,
        spent,
        direct,
    }
}

pub(super) struct TravelCommit {
    pub entity: SlotHandle,
    pub access: GroundAccess,
    pub source: CellLease,
    pub destination: CellLease,
    pub target: CellCoord,
    pub reserve: bool,
    pub crossed: bool,
    pub shared: bool,
    pub position: Position,
    pub facing: u16,
    pub arrived: bool,
    pub arc: Option<corner_arc::ArcProgress>,
}

/// Stage any transient subcell and regular leases only after validation.
#[inline]
pub(super) fn stage_travel(
    movement: &mut Movement,
    direct: Option<subcell_motion::DirectStep>,
    travel: TravelCommit,
) -> MotionAction {
    let side_lease = direct.as_ref().and_then(|step| step.side_lease);
    subcell_motion::stage_direct(movement, direct);
    handoff::stage_leases(
        movement,
        travel.entity,
        travel.access,
        (travel.source, travel.destination),
        (travel.reserve, travel.crossed || side_lease.is_some()),
        travel.shared,
    );
    if let Some(side) = side_lease {
        assert!(movement.reservations.reserve_lease(
            &movement.occupancy,
            side,
            travel.access,
            travel.entity,
        ));
    }
    MotionAction::Travel {
        to: travel.target,
        lease: travel.destination,
        side_lease,
        position: travel.position,
        facing: travel.facing,
        reserve: travel.reserve,
        arrived: travel.arrived,
        begin_arc: travel.arc.filter(|_| travel.arrived),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn travel_action_preserves_path_target_when_lease_differs() {
        let source = CellLease {
            cell: CellCoord { x: 2, y: 2 },
            surface: engine_map::SurfaceId(0),
            slot: SubSlot::Whole,
        };
        let destination = CellLease {
            cell: CellCoord { x: 3, y: 2 },
            ..source
        };
        let target = CellCoord { x: 2, y: 3 };
        let mut movement = Movement::new(None);
        let action = stage_travel(
            &mut movement,
            None,
            TravelCommit {
                entity: SlotHandle {
                    slot: 0,
                    generation: 0,
                },
                access: GroundAccess {
                    house: HouseId(0),
                    slots: engine_schema::SubCellSlots::One,
                },
                source,
                destination,
                target,
                reserve: false,
                crossed: false,
                shared: false,
                position: Position::at_cell_center(source.cell),
                facing: 0,
                arrived: false,
                arc: None,
            },
        );
        match action {
            MotionAction::Travel {
                to,
                lease,
                reserve,
                arrived,
                begin_arc,
                ..
            } => {
                assert_eq!(to, target);
                assert_eq!(lease, destination);
                assert!(!reserve);
                assert!(!arrived);
                assert!(begin_arc.is_none());
            }
            _ => panic!("expected travel action"),
        }
    }
}
