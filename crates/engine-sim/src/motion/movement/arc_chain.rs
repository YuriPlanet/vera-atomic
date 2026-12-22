// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Adjacent cell-curve transitions and their safe continuation.

use super::*;

/// Resolve the next ordinary same-surface edge into an analytic corner.
pub(super) fn candidate(
    unit: &Unit,
    path_index: usize,
    surface: engine_map::SurfaceId,
    (from, turn): (CellCoord, CellCoord),
    position: Position,
    radius: i64,
) -> Option<corner_arc::ArcProgress> {
    let next = unit
        .path
        .steps()
        .nth(path_index)
        .filter(|step| !step.via_link && step.node.surface == surface)?;
    corner_arc::candidate(from, turn, next.node.cell, position, radius)
}

/// A residual step may only continue on the same surface through an ordinary
/// adjacent path edge. Surface links require their own admission transaction.
pub(super) fn next_step(unit: &Unit, path_skip: usize, lease: CellLease) -> Option<CellCoord> {
    unit.path
        .steps()
        .nth(path_skip + 1)
        .filter(|step| !step.via_link && step.node.surface == lease.surface)
        .map(|step| step.node.cell)
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use std::sync::Arc;

    fn run_chain(points: &[CellCoord], require_same_frame: bool) {
        for surface_id in [0, 7] {
            let compiled = engine_schema::compile_ini(
            "arc-chain.ini",
            "[Pathfinding]\nCornerMode=Loose\nCloseEnoughRadius=0\n\
             [Locomotor:Drive]\nMode=Ground\nSpeedPerTick=0.5\nTurnSpeed=0.5\n\
             CornerArc=CellArc\nCornerArcRadius=0.38\nMoveWhileTurningAngle=0\n\
             [Entity:Vehicle]\nLocomotor=Drive\n[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=7,7\nHeight=3\nLandType=Clear\n",
        )
        .unwrap();
            let terrain = engine_map::TerrainCell {
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            };
            let map = Arc::new(
                StaticMap::from_cells(
                    (0..8)
                        .flat_map(|y| (0..8).map(move |x| (CellCoord { x, y }, terrain)))
                        .collect(),
                )
                .unwrap(),
            );
            let mut sim = Sim::try_new_on_map(
                compiled.rules,
                vec![HouseSetup {
                    side: 0,
                    alliance: 0,
                }],
                map,
            )
            .unwrap();
            sim.step(&[Command::SpawnOnSurface {
                surface_id,
                template: compiled.symbols.template("Vehicle").unwrap(),
                house: HouseId(0),
                position: Position::at_cell_center(points[0]),
            }])
            .unwrap();
            let id = sim.entities().next().unwrap();
            let entity = sim.registry.get(id).unwrap();
            sim.install_movement_order(
                entity,
                vec![*points.last().unwrap()],
                false,
                OrderKind::Move,
            );
            let unit = sim.movement.units.get_mut(entity.slot).unwrap();
            if let Some(request) = unit.request.take() {
                sim.movement.requests.remove(&request);
            }
            unit.path = if surface_id == 0 {
                route::Route::Flat(points[1..].iter().copied().collect())
            } else {
                route::Route::Surface(
                    points[1..]
                        .iter()
                        .map(|&cell| crate::search::SurfacePathStep {
                            via_link: false,
                            node: engine_map::SurfaceNode {
                                cell,
                                surface: engine_map::SurfaceId(surface_id),
                            },
                        })
                        .collect(),
                )
            };
            unit.set_straight(false);
            sim.movement.set_facing(entity, 0);
            let deck_height = sim.spatial_pose(id).unwrap().z;
            assert_eq!(deck_height.to_bits() > 0, surface_id != 0);
            let mut previous = sim.position(id).unwrap();
            let mut previous_facing = 0_u16;
            let mut seen = Vec::new();
            let mut started = false;
            let mut same_frame = false;
            let mut previous_arc = None;
            for frame in 0..180 {
                sim.step(&[]).unwrap();
                let current = sim.position(id).unwrap();
                let facing = sim.facing(id).unwrap();
                let status = sim.debug_movement(id).unwrap();
                if let Some(arc) = status.arc {
                    let turn = arc.control.cell_floor();
                    same_frame |= previous_arc.is_some_and(|previous| previous != turn);
                    if seen.last() != Some(&turn) {
                        seen.push(turn);
                    }
                    started = true;
                }
                previous_arc = status.arc.map(|arc| arc.control.cell_floor());
                assert_eq!(status.occupied.unwrap().surface, surface_id);
                assert!(
                    status
                        .reserved
                        .is_none_or(|lease| lease.surface == surface_id)
                );
                assert_eq!(sim.spatial_pose(id).unwrap().z, deck_height);
                let occupied = status.occupied.unwrap().cell;
                let reserved = status.reserved.map(|lease| lease.cell);
                assert_eq!(occupied, current.cell_floor(), "frame={frame}");
                assert_ne!(Some(occupied), reserved, "frame={frame}");
                for y in 0..8 {
                    for x in 0..8 {
                        let cell = CellCoord { x, y };
                        let held = sim
                            .movement
                            .occupants_node(engine_map::SurfaceNode {
                                surface: engine_map::SurfaceId(surface_id),
                                cell,
                            })
                            .contains(&Some(entity));
                        assert_eq!(
                            held,
                            cell == occupied || reserved == Some(cell),
                            "frame={frame}, cell={cell:?}"
                        );
                    }
                }
                if started && !sim.movement_status(id).unwrap().ready {
                    assert_ne!(current, previous, "stall frame={frame} state={status:?}");
                    assert!(
                        (facing.wrapping_sub(previous_facing) as i16).unsigned_abs() <= 8192,
                        "facing jump frame={frame}"
                    );
                }
                previous = current;
                previous_facing = facing;
                if sim.movement_status(id).unwrap().ready {
                    break;
                }
            }
            assert_eq!(
                sim.position(id),
                Some(Position::at_cell_center(*points.last().unwrap()))
            );
            assert!(seen.len() >= 2, "arcs seen {seen:?}");
            assert!(
                !require_same_frame || same_frame,
                "remaining motion must enter the next arc"
            );
        }
    }
    #[test]
    fn consecutive_diagonal_turns_keep_moving() {
        run_chain(
            &[
                CellCoord { x: 1, y: 4 },
                CellCoord { x: 2, y: 4 },
                CellCoord { x: 3, y: 3 },
                CellCoord { x: 3, y: 2 },
            ],
            false,
        );
    }

    #[test]
    fn consecutive_s_turns_keep_moving() {
        run_chain(
            &[
                CellCoord { x: 1, y: 4 },
                CellCoord { x: 2, y: 4 },
                CellCoord { x: 3, y: 3 },
                CellCoord { x: 4, y: 3 },
                CellCoord { x: 5, y: 4 },
                CellCoord { x: 6, y: 4 },
            ],
            true,
        );
    }

    #[test]
    fn residual_does_not_enter_a_surface_link_as_a_flat_step() {
        let current = CellCoord { x: 2, y: 4 };
        let next = CellCoord { x: 3, y: 3 };
        let ground = engine_map::SurfaceId(0);
        let unit = Unit {
            path: route::Route::Surface(VecDeque::from([
                crate::search::SurfacePathStep {
                    node: engine_map::SurfaceNode {
                        surface: ground,
                        cell: current,
                    },
                    via_link: false,
                },
                crate::search::SurfacePathStep {
                    node: engine_map::SurfaceNode {
                        surface: ground,
                        cell: next,
                    },
                    via_link: true,
                },
            ])),
            ..Unit::default()
        };
        let lease = CellLease {
            surface: ground,
            cell: current,
            slot: SubSlot::Whole,
        };
        assert_eq!(super::next_step(&unit, 0, lease), None);
    }

    #[test]
    fn blocked_next_curve_retries_without_leaking_its_lease() {
        let ini = "[Pathfinding]\nCornerMode=Loose\nCloseEnoughRadius=0\n\
                   [Locomotor:Drive]\nMode=Ground\nSpeedPerTick=0.5\nTurnSpeed=0.5\n\
                   CornerArc=CellArc\nCornerArcRadius=0.38\nMoveWhileTurningAngle=0\n\
                   [Entity:Vehicle]\nLocomotor=Drive\n[Entity:Wall]\n";
        let compiled = engine_schema::compile_ini("arc-blocked.ini", ini).unwrap();
        let terrain = engine_map::TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        };
        let map = Arc::new(
            StaticMap::from_cells(
                (0..8)
                    .flat_map(|y| (0..8).map(move |x| (CellCoord { x, y }, terrain)))
                    .collect(),
            )
            .unwrap(),
        );
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map,
        )
        .unwrap();
        let from = CellCoord { x: 1, y: 4 };
        let turn = CellCoord { x: 2, y: 4 };
        let blocked = CellCoord { x: 3, y: 3 };
        let goal = CellCoord { x: 3, y: 2 };
        sim.step(&[Command::Spawn {
            template: compiled.symbols.template("Vehicle").unwrap(),
            house: HouseId(0),
            position: Position::at_cell_center(from),
        }])
        .unwrap();
        let id = sim.entities().next().unwrap();
        let entity = sim.registry.get(id).unwrap();
        sim.install_movement_order(entity, vec![goal], false, OrderKind::Move);
        let unit = sim.movement.units.get_mut(entity.slot).unwrap();
        if let Some(request) = unit.request.take() {
            sim.movement.requests.remove(&request);
        }
        unit.path = route::Route::Flat(VecDeque::from([turn, blocked, goal]));
        unit.set_straight(false);
        sim.movement.set_facing(entity, 0);
        for _ in 0..20 {
            sim.step(&[]).unwrap();
            if sim.debug_movement(id).unwrap().arc.is_some() {
                break;
            }
        }
        assert!(sim.debug_movement(id).unwrap().arc.is_some());
        sim.step(&[Command::Spawn {
            template: compiled.symbols.template("Wall").unwrap(),
            house: HouseId(0),
            position: Position::at_cell_center(blocked),
        }])
        .unwrap();
        let wall = sim.entities().find(|&other| other != id).unwrap();
        for _ in 0..2 {
            let state = sim.debug_movement(id).unwrap();
            assert_ne!(sim.position(id).unwrap().cell_floor(), blocked);
            assert!(state.reserved.is_none_or(|lease| lease.cell != blocked));
            sim.step(&[]).unwrap();
        }
        sim.step(&[Command::Despawn { entity: wall }]).unwrap();
        for _ in 0..30 {
            if sim.movement_status(id).unwrap().ready {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.position(id), Some(Position::at_cell_center(goal)));
        let state = sim.debug_movement(id).unwrap();
        assert_eq!(state.occupied.unwrap().cell, goal);
        assert!(state.reserved.is_none());
    }
}
