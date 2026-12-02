// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;
use engine_schema::{RuleKind, compile_ini};

fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}
fn fixture() -> (Sim, Vec<TemplateId>) {
    let compiled = compile_ini("topology.ini", "[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\n[Locomotor:Slow]\nMode=GroundTrack\nSpeed=0.25\n[Entity:Host]\nContainer.Capacity=1\nLocomotor=Track\n[Entity:Child]\nLocomotor=Slow\nAttachment.Offset=Offset3(1,0,1)\n[Entity:Block]\n[Entity:Plan]\nBlueprint=yes\nFootprint=Offset(0,0),Offset(1,0)\n").unwrap();
    let ids = ["Host", "Child", "Block", "Plan"]
        .iter()
        .map(|name| {
            TemplateId(
                compiled
                    .symbols
                    .iter()
                    .find(|s| s.kind == RuleKind::Entity && s.name == *name)
                    .unwrap()
                    .id,
            )
        })
        .collect();
    let map = StaticMap::from_cells(
        (-3..=3)
            .flat_map(|y| {
                (-3..=3).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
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
    (
        Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            Arc::new(map),
        )
        .unwrap(),
        ids,
    )
}
fn spawn(sim: &mut Sim, template: TemplateId, x: i32, y: i32) -> SlotHandle {
    let previous: Vec<_> = sim.slot_handles().collect();
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: pos(x, y),
    }])
    .unwrap();
    sim.slot_handles()
        .find(|entity| !previous.contains(entity))
        .unwrap()
}
fn apply(sim: &mut Sim, ops: &[TopologyOp]) -> bool {
    if let Some(prepared) = sim.prepare_topology(ops) {
        sim.commit_topology(prepared);
        true
    } else {
        false
    }
}

#[test]
fn container_capacity_blocked_exit_and_generation_cleanup() {
    let (mut sim, ids) = fixture();
    let host = spawn(&mut sim, ids[0], 0, 0);
    let child = spawn(&mut sim, ids[1], 2, 2);
    let other = spawn(&mut sim, ids[1], 2, -2);
    let child_id = sim.registry.id(child).unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![child_id],
        target: CellCoord { x: 2, y: 1 },
        append: false,
    }])
    .unwrap();
    assert_eq!(sim.movement.occupant(CellCoord { x: 2, y: 1 }), Some(child));
    assert!(apply(
        &mut sim,
        &[TopologyOp::Enter {
            entity: child,
            host
        }]
    ));
    assert_eq!(sim.spatial_pose_slot(child), None);
    assert_eq!(sim.movement.occupant(CellCoord { x: 2, y: 2 }), None);
    assert_eq!(sim.movement.occupant(CellCoord { x: 2, y: 1 }), None);
    assert!(!apply(
        &mut sim,
        &[TopologyOp::Enter {
            entity: other,
            host
        }]
    ));
    for (x, y) in [
        (0, -1),
        (1, 0),
        (0, 1),
        (-1, 0),
        (1, -1),
        (1, 1),
        (-1, 1),
        (-1, -1),
    ] {
        spawn(&mut sim, ids[2], x, y);
    }
    let before = sim.state_hash();
    assert!(!apply(&mut sim, &[TopologyOp::Exit { entity: child }]));
    assert_eq!(before, sim.state_hash());
    sim.despawn_entity(host);
    assert!(!sim.is_alive_slot(child));
    assert!(sim.is_alive_slot(other));
    let replacement = spawn(&mut sim, ids[2], 3, 3);
    assert_ne!(child, replacement);
    assert!(sim.is_spatial(replacement));
}

#[test]
fn attachment_tracks_host_and_placement_claims_every_cell() {
    let (mut sim, ids) = fixture();
    let host = spawn(&mut sim, ids[0], 0, 0);
    let child = spawn(&mut sim, ids[1], -2, 0);
    assert!(apply(
        &mut sim,
        &[TopologyOp::Attach {
            entity: child,
            host
        }]
    ));
    assert_eq!(sim.spatial_pose_slot(child).unwrap().position, pos(1, 0));
    assert_eq!(sim.movement.occupant(CellCoord { x: -2, y: 0 }), None);
    let mut matches = Vec::new();
    sim.spatial
        .ground_in_cell(CellCoord { x: 1, y: 0 }, &mut 8, &mut matches)
        .unwrap();
    assert!(matches.contains(&child));
    let host_id = sim.registry.id(host).unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![host_id],
        target: CellCoord { x: 0, y: 1 },
        append: false,
    }])
    .unwrap();
    assert_eq!(sim.spatial_pose_slot(child).unwrap().position, pos(0, 2));
    assert_eq!(
        sim.spatial_pose_slot(child).unwrap().z,
        SimFixed::from_int(1)
    );
    assert_eq!(sim.facing_slot(child), Some(16384));
    let plan = spawn(&mut sim, ids[3], -2, -2);
    let blocker = spawn(&mut sim, ids[2], -1, -2);
    assert!(!apply(&mut sim, &[TopologyOp::Place { entity: plan }]));
    assert_eq!(sim.movement.occupant(CellCoord { x: -2, y: -2 }), None);
    sim.despawn_entity(blocker);
    assert!(apply(&mut sim, &[TopologyOp::Place { entity: plan }]));
    assert_eq!(
        sim.movement.occupant(CellCoord { x: -2, y: -2 }),
        Some(plan)
    );
    assert_eq!(
        sim.movement.occupant(CellCoord { x: -1, y: -2 }),
        Some(plan)
    );
    sim.despawn_entity(plan);
    assert_eq!(sim.movement.occupant(CellCoord { x: -1, y: -2 }), None);
}

#[test]
fn host_edge_stops_before_an_attachment_leaves_the_map() {
    let (mut sim, ids) = fixture();
    let host = spawn(&mut sim, ids[0], 1, 0);
    let child = spawn(&mut sim, ids[1], -2, 0);
    assert!(apply(
        &mut sim,
        &[TopologyOp::Attach {
            entity: child,
            host
        }]
    ));
    let host_id = sim.registry.id(host).unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![host_id],
        target: CellCoord { x: 2, y: 0 },
        append: false,
    }])
    .unwrap();
    assert_eq!(sim.spatial_pose_slot(child).unwrap().position, pos(3, 0));
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![host_id],
        target: CellCoord { x: 3, y: 0 },
        append: false,
    }])
    .unwrap();
    assert_eq!(sim.spatial_pose_slot(host).unwrap().position, pos(2, 0));
    assert_eq!(sim.spatial_pose_slot(child).unwrap().position, pos(3, 0));
    assert_eq!(sim.movement.occupant(CellCoord { x: 3, y: 0 }), None);
}

#[test]
fn attachment_that_starts_outside_the_map_is_rejected_without_writes() {
    let (mut sim, ids) = fixture();
    let host = spawn(&mut sim, ids[0], 3, 0);
    let child = spawn(&mut sim, ids[1], -2, 0);
    let before = sim.state_hash();
    assert!(!apply(
        &mut sim,
        &[TopologyOp::Attach {
            entity: child,
            host
        }]
    ));
    assert_eq!(sim.state_hash(), before);
    assert_eq!(sim.spatial_pose_slot(child).unwrap().position, pos(-2, 0));
}

#[test]
fn reverse_index_tracks_generation_and_cleans_independent_hosts() {
    let (mut sim, ids) = fixture();
    let host = spawn(&mut sim, ids[0], 0, 0);
    let other_host = spawn(&mut sim, ids[0], -2, -2);
    let first = spawn(&mut sim, ids[1], 2, 2);
    let other = spawn(&mut sim, ids[1], 2, -2);
    assert!(apply(
        &mut sim,
        &[
            TopologyOp::Enter {
                entity: first,
                host
            },
            TopologyOp::Enter {
                entity: other,
                host: other_host
            }
        ]
    ));
    sim.despawn_entity(first);
    assert!(!sim.has_children(host));
    assert!(sim.has_children(other_host));
    let replacement = spawn(&mut sim, ids[1], 3, 2);
    assert_eq!(replacement.slot, first.slot);
    assert_ne!(replacement.generation, first.generation);
    assert!(apply(
        &mut sim,
        &[TopologyOp::Enter {
            entity: replacement,
            host
        }]
    ));
    sim.despawn_entity(host);
    assert!(!sim.is_alive_slot(replacement));
    assert!(sim.is_alive_slot(other));
    assert!(sim.has_children(other_host));
}

#[test]
fn runtime_reports_topology_when_map_is_absent_and_rejects_invalid_footprints() {
    let compiled = compile_ini("unmapped.ini", "[Entity:Host]\nContainer.Capacity=1\n").unwrap();
    let error = Sim::try_new(compiled.rules, 1).err().unwrap();
    assert!(
        error
            .unsupported_operations
            .contains(&RuntimeUnsupported::Entity(TemplateId(0)))
    );
    let compiled = compile_ini(
        "bad-at-runtime.ini",
        "[Entity:Plan]\nBlueprint=yes\nFootprint=Offset(0,0),Offset(1,0)\n",
    )
    .unwrap();
    let mut def = compiled.rules.templates()[0].clone();
    assert!(template_supported(&def, true, false));
    def.footprint.push((1, 0));
    assert!(!template_supported(&def, true, false));
    def.footprint = vec![(1, 0)];
    assert!(!template_supported(&def, true, false));
}

#[test]
fn attachment_offsets_reject_fixed_point_overflow() {
    let (mut sim, ids) = fixture();
    let host = spawn(&mut sim, ids[0], 0, 0);
    let child = spawn(&mut sim, ids[1], -2, 0);
    let mut pose = sim.spatial_pose_slot(host).unwrap();
    pose.position.x = SimFixed::from_bits(i64::MAX - 1);
    assert!(
        attachment_pose_from(
            &sim.rules,
            &sim.entities,
            sim.map.as_deref(),
            child,
            pose,
            0
        )
        .is_none()
    );
    pose.position.x = SimFixed::from_bits(i64::MIN + 1);
    assert!(
        attachment_pose_from(
            &sim.rules,
            &sim.entities,
            sim.map.as_deref(),
            child,
            pose,
            32768
        )
        .is_none()
    );
}

#[test]
fn preflight_budget_and_overlapping_footprints_reject_without_mutation() {
    use super::preflight::{MAX_TOPOLOGY_OPS, TopologyPreflightError};
    let (mut sim, ids) = fixture();
    let first = spawn(&mut sim, ids[3], -2, -2);
    let second = spawn(&mut sim, ids[3], -1, -2);
    let before = sim.state_hash();
    let op = TopologyOp::Place { entity: first };
    let mut remaining = 6;
    assert!(matches!(
        sim.prepare_topology_bounded(&[op], &mut remaining),
        Err(TopologyPreflightError::Budget)
    ));
    assert_eq!(remaining, 2); // sorting and admission are charged before the footprint.
    assert_eq!(sim.state_hash(), before);
    let mut remaining = 65_536;
    assert!(matches!(
        sim.prepare_topology_bounded(&[op, TopologyOp::Place { entity: second }], &mut remaining),
        Err(TopologyPreflightError::Invalid)
    ));
    assert_eq!(sim.state_hash(), before);
    assert_eq!(sim.movement.occupant(CellCoord { x: -2, y: -2 }), None);
    let mut remaining = usize::MAX;
    let too_many = vec![op; MAX_TOPOLOGY_OPS + 1];
    assert!(matches!(
        sim.prepare_topology_bounded(&too_many, &mut remaining),
        Err(TopologyPreflightError::Budget)
    ));
}

fn wide_container_fixture() -> (Sim, TemplateId, TemplateId, TemplateId) {
    let input = "[Entity:Wide]\nContainer.Capacity=2\nFootprint=Offset(0,0),Offset(1,0),Offset(-1,0),Offset(0,1),Offset(0,-1),Offset(1,1),Offset(1,-1),Offset(-1,1),Offset(-1,-1)\n[Entity:Passenger]\n[Entity:Obstacle]\n";
    let compiled = compile_ini("wide-container.ini", input).unwrap();
    let id = |name: &str| {
        TemplateId(
            compiled
                .symbols
                .iter()
                .find(|s| s.kind == RuleKind::Entity && s.name == name)
                .unwrap()
                .id,
        )
    };
    let (wide, passenger, obstacle) = (id("Wide"), id("Passenger"), id("Obstacle"));
    let map = StaticMap::from_cells(
        (-3..=3)
            .flat_map(|y| {
                (-3..=3).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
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
    let sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
    )
    .unwrap();
    (sim, wide, passenger, obstacle)
}

#[test]
fn wide_container_exits_beyond_footprint_and_respects_other_occupancy() {
    use super::preflight::TopologyPreflightError;
    let (mut sim, wide, passenger, obstacle) = wide_container_fixture();
    let host = spawn(&mut sim, wide, 0, 0);
    let first = spawn(&mut sim, passenger, -3, 0);
    let second = spawn(&mut sim, passenger, -3, 1);
    let blocker = spawn(&mut sim, obstacle, 2, 0);
    assert!(apply(
        &mut sim,
        &[
            TopologyOp::Enter {
                entity: first,
                host
            },
            TopologyOp::Enter {
                entity: second,
                host
            }
        ]
    ));
    let before = sim.state_hash();
    let mut remaining = 10;
    assert!(matches!(
        sim.prepare_topology_bounded(&[TopologyOp::Exit { entity: first }], &mut remaining),
        Err(TopologyPreflightError::Budget)
    ));
    assert_eq!(sim.state_hash(), before);
    assert!(apply(
        &mut sim,
        &[
            TopologyOp::Exit { entity: first },
            TopologyOp::Exit { entity: second }
        ]
    ));
    assert_eq!(sim.spatial_pose_slot(first).unwrap().position, pos(2, -1));
    assert_eq!(sim.spatial_pose_slot(second).unwrap().position, pos(2, 1));
    assert_eq!(
        sim.movement.occupant(CellCoord { x: 2, y: 0 }),
        Some(blocker)
    );
    assert_eq!(sim.movement.occupant(CellCoord { x: 0, y: 0 }), Some(host));
}

#[test]
fn wide_container_at_map_edge_uses_an_in_bounds_perimeter_cell() {
    let (mut sim, wide, passenger, _) = wide_container_fixture();
    let host = spawn(&mut sim, wide, 2, 2);
    let child = spawn(&mut sim, passenger, -2, -2);
    assert!(apply(
        &mut sim,
        &[TopologyOp::Enter {
            entity: child,
            host
        }]
    ));
    assert!(apply(&mut sim, &[TopologyOp::Exit { entity: child }]));
    assert_eq!(sim.spatial_pose_slot(child).unwrap().position, pos(0, 2));
}

#[test]
fn single_cell_exit_keeps_original_neighbor_order() {
    let (mut sim, ids) = fixture();
    let host = spawn(&mut sim, ids[0], 0, 0);
    let child = spawn(&mut sim, ids[1], 2, 2);
    assert!(apply(
        &mut sim,
        &[TopologyOp::Enter {
            entity: child,
            host
        }]
    ));
    assert!(apply(&mut sim, &[TopologyOp::Exit { entity: child }]));
    assert_eq!(sim.spatial_pose_slot(child).unwrap().position, pos(0, -1));
}
