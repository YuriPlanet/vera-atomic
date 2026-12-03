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
    let compiled = compile_ini("topology.ini", "[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\n[Locomotor:Slow]\nMode=GroundTrack\nSpeed=0.25\n[Entity:Host]\nContainer.Capacity=1\nLocomotor=Track\n[Entity:Child]\nLocomotor=Slow\nAttachment.Offset=Offset3(1,0,1)\n[Entity:Block]\n[Entity:Plan]\nBlueprint=yes\nFootprint=Offset(0,0),Offset(1,0)\n[Entity:Wide]\nFootprint=Offset(0,0),Offset(2,0)\n[Entity:CustomPlan]\nBlueprint=yes\nFootprint=Offset(0,0)\nAppearance.Alpha=25%\n").unwrap();
    let ids = ["Host", "Child", "Block", "Plan", "Wide", "CustomPlan"]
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
    // The direct path keeps the unit's current cell until it crosses the boundary.
    assert_eq!(sim.movement.occupant(CellCoord { x: 2, y: 2 }), Some(child));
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
    sim.despawn_entity::<false>(host);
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
    let plan_id = sim.registry.id(plan).unwrap();
    assert_eq!(sim.is_blueprint_pending(plan_id), Some(true));
    let custom = spawn(&mut sim, ids[5], 3, 3);
    let custom_id = sim.registry.id(custom).unwrap();
    assert_eq!(sim.is_blueprint_pending(custom_id), Some(true));
    assert!(apply(&mut sim, &[TopologyOp::Place { entity: custom }]));
    assert_eq!(sim.is_blueprint_pending(custom_id), Some(false));
    let blocker = spawn(&mut sim, ids[2], -1, -2);
    assert!(!apply(&mut sim, &[TopologyOp::Place { entity: plan }]));
    assert_eq!(sim.movement.occupant(CellCoord { x: -2, y: -2 }), None);
    sim.despawn_entity::<false>(blocker);
    assert!(apply(&mut sim, &[TopologyOp::Place { entity: plan }]));
    assert_eq!(sim.is_blueprint_pending(plan_id), Some(false));
    assert_eq!(
        sim.movement.occupant(CellCoord { x: -2, y: -2 }),
        Some(plan)
    );
    assert_eq!(
        sim.movement.occupant(CellCoord { x: -1, y: -2 }),
        Some(plan)
    );
    sim.despawn_entity::<false>(plan);
    assert_eq!(sim.is_blueprint_pending(plan_id), None);
    let replacement = spawn(&mut sim, ids[3], -2, -2);
    assert_eq!(
        sim.is_blueprint_pending(sim.registry.id(replacement).unwrap()),
        Some(true)
    );
    assert_eq!(sim.is_blueprint_pending(plan_id), None);
    assert_eq!(sim.movement.occupant(CellCoord { x: -1, y: -2 }), None);
}

#[test]
fn off_map_attachment_tracks_host_and_reenters_spatial_index() {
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
        target: CellCoord { x: 3, y: 0 },
        append: false,
    }])
    .unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.spatial_pose_slot(host).unwrap().position, pos(3, 0));
    assert_eq!(sim.spatial_pose_slot(child).unwrap().position, pos(4, 0));
    let mut hits = Vec::new();
    sim.spatial
        .ground_in_cell(CellCoord { x: 3, y: 0 }, &mut 8, &mut hits)
        .unwrap();
    assert!(!hits.contains(&child));
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![host_id],
        target: CellCoord { x: 2, y: 0 },
        append: false,
    }])
    .unwrap();
    // Facing west rotates the local offset to the left of the host.
    assert_eq!(sim.spatial_pose_slot(child).unwrap().position, pos(1, 0));
    hits.clear();
    sim.spatial
        .ground_in_cell(CellCoord { x: 1, y: 0 }, &mut 8, &mut hits)
        .unwrap();
    assert!(hits.contains(&child));
}

#[test]
fn attachment_can_begin_outside_the_map_and_detach() {
    let (mut sim, ids) = fixture();
    let host = spawn(&mut sim, ids[0], 3, 0);
    let child = spawn(&mut sim, ids[1], -2, 0);
    assert!(apply(
        &mut sim,
        &[TopologyOp::Attach {
            entity: child,
            host
        }]
    ));
    assert_eq!(sim.spatial_pose_slot(child).unwrap().position, pos(4, 0));
    assert!(apply(&mut sim, &[TopologyOp::Detach { entity: child }]));
    assert_eq!(sim.spatial_pose_slot(child).unwrap().position, pos(3, -1));
}

#[test]
fn attachment_population_does_not_consume_container_capacity_or_budget() {
    let (mut sim, ids) = fixture();
    let host = spawn(&mut sim, ids[0], 0, 0);
    let attachments: Vec<_> = [(-3, -3), (-2, -3), (-1, -3), (0, -3)]
        .into_iter()
        .map(|(x, y)| spawn(&mut sim, ids[1], x, y))
        .collect();
    for &child in &attachments {
        assert!(apply(
            &mut sim,
            &[TopologyOp::Attach {
                entity: child,
                host
            }]
        ));
    }
    let passenger = spawn(&mut sim, ids[1], 2, 2);
    let mut remaining = 5;
    let prepared = sim
        .prepare_topology_bounded(
            &[TopologyOp::Enter {
                entity: passenger,
                host,
            }],
            &mut remaining,
        )
        .unwrap();
    sim.commit_topology(prepared);
    assert_eq!(sim.container_children(host), &[passenger]);
    assert_eq!(sim.attachment_children(host).len(), 4);
    sim.despawn_entity::<false>(host);
    assert!(!sim.is_alive_slot(passenger));
    assert!(attachments.iter().all(|&child| !sim.is_alive_slot(child)));
}

#[test]
fn transform_mid_cell_aligns_and_checks_destination_footprint_atomically() {
    let (mut sim, ids) = fixture();
    let unit = spawn(&mut sim, ids[1], 0, 0);
    let blocker = spawn(&mut sim, ids[2], 2, 0);
    let id = sim.registry.id(unit).unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target: CellCoord { x: 1, y: 0 },
        append: false,
    }])
    .unwrap();
    assert_ne!(sim.spatial_pose_slot(unit).unwrap().position, pos(0, 0));
    let before = sim.state_hash();
    assert!(sim.transform_pose(unit, ids[4]).is_none());
    assert_eq!(sim.state_hash(), before);
    sim.despawn_entity::<false>(blocker);
    assert_eq!(
        sim.transform_pose(unit, ids[4]).unwrap().position,
        pos(0, 0)
    );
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
    sim.despawn_entity::<false>(first);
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
    sim.despawn_entity::<false>(host);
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
    assert!(template_unsupported_field(&def, true, false).is_none());
    def.footprint.push((1, 0));
    assert!(template_unsupported_field(&def, true, false).is_some());
    def.footprint = vec![(1, 0)];
    assert!(template_unsupported_field(&def, true, false).is_some());
}

#[test]
fn attachment_offsets_reject_fixed_point_overflow() {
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
    let mut pose = sim.spatial_pose_slot(host).unwrap();
    pose.position = pos(3, 0);
    assert!(attachment_positions_representable(
        &sim.rules,
        &sim.entities,
        host,
        pose,
        0
    ));
    pose.position.x = SimFixed::from_bits(i64::MAX - 1);
    assert!(!attachment_positions_representable(
        &sim.rules,
        &sim.entities,
        host,
        pose,
        0
    ));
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

#[test]
fn blueprint_preview_matches_single_place_preflight_and_never_moves_the_entity() {
    let (mut sim, ids) = fixture();
    let blocker = spawn(&mut sim, ids[2], -1, -2);
    let plan = spawn(&mut sim, ids[3], -2, -2);
    let entity = sim.registry.id(plan).unwrap();
    let anchor = CellCoord { x: -2, y: -2 };
    let before = sim.state_hash();
    let preview = sim
        .preview_blueprint_at(HouseId(0), entity, anchor)
        .unwrap();
    assert!(!preview.valid);
    assert_eq!(
        preview.cells,
        vec![
            crate::BlueprintPreviewCell {
                cell: anchor,
                available: true
            },
            crate::BlueprintPreviewCell {
                cell: CellCoord { x: -1, y: -2 },
                available: false
            },
        ]
    );
    assert!(
        sim.prepare_topology(&[TopologyOp::Place { entity: plan }])
            .is_none()
    );
    let other = sim
        .preview_blueprint_at(HouseId(0), entity, CellCoord { x: 1, y: 1 })
        .unwrap();
    assert!(other.valid);
    assert_eq!(sim.position(entity), Some(pos(-2, -2)));
    assert_eq!(sim.state_hash(), before);
    let edge = sim
        .preview_blueprint_at(HouseId(0), entity, CellCoord { x: 3, y: 0 })
        .unwrap();
    assert!(!edge.valid);
    assert!(edge.cells[0].available && !edge.cells[1].available);
    assert_eq!(
        sim.preview_blueprint_at(HouseId(0), entity, CellCoord { x: i32::MAX, y: 0 }),
        Err(crate::BlueprintPreviewError::CoordinateOverflow)
    );
    let mut budget = 9;
    assert_eq!(
        sim.preview_blueprint_at_bounded(HouseId(0), entity, anchor, &mut budget),
        Err(crate::BlueprintPreviewError::BudgetExceeded)
    );
    assert_eq!(budget, 5);
    assert_eq!(sim.state_hash(), before);
    sim.despawn_entity::<false>(blocker);
    assert!(
        sim.preview_blueprint_at(HouseId(0), entity, anchor)
            .unwrap()
            .valid
    );
    assert!(
        sim.prepare_topology(&[TopologyOp::Place { entity: plan }])
            .is_some()
    );
    assert!(apply(&mut sim, &[TopologyOp::Place { entity: plan }]));
    assert_eq!(
        sim.preview_blueprint_at(HouseId(0), entity, anchor),
        Err(crate::BlueprintPreviewError::NotBlueprint)
    );
    sim.despawn_entity::<false>(plan);
    assert_eq!(
        sim.preview_blueprint_at(HouseId(0), entity, anchor),
        Err(crate::BlueprintPreviewError::InvalidEntity)
    );
}

#[test]
fn blueprint_preview_checks_observer_ownership() {
    let (source, ids) = fixture();
    let mut sim = Sim::try_new_on_map(
        source.rules.clone(),
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        Arc::clone(source.map.as_ref().unwrap()),
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: ids[3],
        house: HouseId(0),
        position: pos(0, 0),
    }])
    .unwrap();
    let entity = sim.entities().next().unwrap();
    let anchor = CellCoord { x: 0, y: 0 };
    assert_eq!(
        sim.preview_blueprint_at(HouseId(1), entity, anchor),
        Err(crate::BlueprintPreviewError::NotOwner)
    );
    assert_eq!(
        sim.preview_blueprint_at(HouseId(2), entity, anchor),
        Err(crate::BlueprintPreviewError::InvalidHouse)
    );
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

#[test]
fn blueprint_cue_only_follows_successful_placement() {
    let (mut sim, ids) = fixture();
    let blocker = spawn(&mut sim, ids[2], 1, 0);
    let plan = spawn(&mut sim, ids[3], 0, 0);
    let external = sim.registry.id(plan).unwrap();
    sim.set_presentation_enabled(true);
    assert!(!apply(&mut sim, &[TopologyOp::Place { entity: plan }]));
    assert!(sim.presentation_events().is_empty());
    sim.despawn_entity::<false>(blocker);
    assert!(apply(&mut sim, &[TopologyOp::Place { entity: plan }]));
    assert!(
        matches!(sim.presentation_events(), [crate::PresentationEvent::BlueprintPlaced { entity, template, pose }] if *entity == external && *template == ids[3] && pose.position == pos(0, 0))
    );
    assert!(!apply(&mut sim, &[TopologyOp::Place { entity: plan }]));
    assert_eq!(sim.presentation_events().len(), 1);
}

#[test]
fn destroyed_container_children_use_real_optional_pose_and_removal_order() {
    let (mut sim, ids) = fixture();
    let host = spawn(&mut sim, ids[0], 0, 0);
    let child = spawn(&mut sim, ids[1], 2, 2);
    let host_id = sim.registry.id(host).unwrap();
    let child_id = sim.registry.id(child).unwrap();
    assert!(apply(
        &mut sim,
        &[TopologyOp::Enter {
            entity: child,
            host
        }]
    ));
    sim.set_presentation_enabled(true);
    sim.destroy_entity_with_refund::<false>(host, false);
    assert!(matches!(sim.presentation_events(), [
        crate::PresentationEvent::EntityDestroyed { entity: first, pose: None, .. },
        crate::PresentationEvent::EntityDestroyed { entity: second, pose: Some(_), .. },
    ] if *first == child_id && *second == host_id));
}
