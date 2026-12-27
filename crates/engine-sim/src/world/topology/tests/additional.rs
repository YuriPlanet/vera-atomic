// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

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
            host,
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
            host,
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
                            ramp: 0,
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
        sim.prepare_topology_bounded(
            &[TopologyOp::Exit {
                entity: first,
                stay: false
            }],
            &mut remaining
        ),
        Err(TopologyPreflightError::Budget)
    ));
    assert_eq!(sim.state_hash(), before);
    assert!(apply(
        &mut sim,
        &[
            TopologyOp::Exit {
                entity: first,
                stay: false
            },
            TopologyOp::Exit {
                entity: second,
                stay: false
            }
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
    assert!(apply(
        &mut sim,
        &[TopologyOp::Exit {
            entity: child,
            stay: false
        }]
    ));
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
    assert!(apply(
        &mut sim,
        &[TopologyOp::Exit {
            entity: child,
            stay: false
        }]
    ));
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
        matches!(sim.presentation_events(), [crate::PresentationEvent::BlueprintPlaced { entity, template, pose, .. }] if *entity == external && *template == ids[3] && pose.position == pos(0, 0))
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

#[test]
fn placement_uses_owned_actual_footprint_and_pending_plans_never_reveal() {
    let c=compile_ini("place.ini", "[FogOfWar]\nEnabled=yes\nMode=ShroudAndFog\n[Entity:Provider]\nFootprint=Offset(0,0),Offset(2,0)\n[Entity:Plan]\nBlueprint=yes\nFootprint=Rect(1,1)\nVision.Radius=1\nPlacement.Range=2\nPlacement.ProviderFilter=Nearby\n[Filter:Nearby]\nRequireTags=Provider\nCondition=Cond_SameOwner(Self,Target)\n").unwrap();
    let plan = c.symbols.template("Plan").unwrap();
    let provider = c.symbols.template("Provider").unwrap();
    let map = StaticMap::from_cells(
        (-5..=5)
            .flat_map(|y| {
                (-5..=5).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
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
    let mut sim = Sim::try_new_on_map(
        c.rules,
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
        Arc::new(map),
    )
    .unwrap();
    let host = spawn(&mut sim, provider, -3, 0);
    let b = spawn(&mut sim, plan, 4, 4);
    let id = sim.registry.id(b).unwrap();
    let cell = CellCoord { x: 1, y: 0 };
    let preview = |s: &Sim, x| {
        s.preview_blueprint_at(HouseId(0), id, CellCoord { x, y: 0 })
            .unwrap()
            .valid
    };
    assert!(preview(&sim, 1));
    assert!(!preview(&sim, 2));
    sim.commit_owner_change(host, HouseId(1));
    assert!(!preview(&sim, 1));
    let op = TopologyOp::PlaceAt { entity: b, cell };
    assert!(!apply(&mut sim, &[op]));
    sim.commit_owner_change(host, HouseId(0));
    assert!(apply(&mut sim, &[op]));
    assert_eq!(sim.fog_at(HouseId(0), cell), Some(crate::FogCell::Visible));
    assert_eq!(
        sim.fog_at(HouseId(0), CellCoord { x: 4, y: 4 }),
        Some(crate::FogCell::Unexplored)
    );
}

#[test]
fn ownership_round_trip_invalidates_only_the_original_producers_plans() {
    let run = |capture| {
        let (mut sim, ids) = fixture_for(2);
        let factory = spawn(&mut sim, ids[0], -2, -2);
        let other = spawn(&mut sim, ids[0], 2, -2);
        let stale = spawn(&mut sim, ids[3], 0, 0);
        let valid = spawn(&mut sim, ids[3], 0, 1);
        let fresh = spawn(&mut sim, ids[3], 0, 2);
        sim.set_presentation_enabled(capture);
        sim.record_producer(stale, factory);
        sim.record_producer(valid, other);
        sim.commit_owner_change(factory, HouseId(1));
        sim.commit_owner_change(factory, HouseId(0));
        sim.record_producer(fresh, factory);
        for entity in [stale, valid, fresh] {
            assert!(apply(&mut sim, &[TopologyOp::Place { entity }]));
        }
        let factories = sim
            .presentation_events()
            .iter()
            .filter_map(|event| match event {
                crate::PresentationEvent::BlueprintPlaced { factory, .. } => Some(*factory),
                _ => None,
            })
            .collect::<Vec<_>>();
        if capture {
            assert_eq!(
                factories,
                [None, sim.registry.id(other), sim.registry.id(factory)]
            );
        } else {
            assert!(factories.is_empty());
        }
        sim.state_hash()
    };
    assert_eq!(run(true), run(false));
}
