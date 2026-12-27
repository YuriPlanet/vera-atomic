// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{Command, HouseId, HouseSetup, Layer, topology::TopologyOp};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::compile_ini;
use std::sync::Arc;

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn topology_sim() -> (Sim, engine_schema::TemplateId, engine_schema::TemplateId) {
    let compiled = compile_ini("presentation-topology.ini", "[Locomotor:T]\nMode=Ground\nSpeedPerTick=1.5625\n[Entity:Host]\nLocomotor=T\nContainer.Capacity=1\n[Entity:Child]\nLocomotor=T\nAttachment.Offset=Offset3(1,0,1)\n").unwrap();
    let host = compiled.symbols.template("Host").unwrap();
    let child = compiled.symbols.template("Child").unwrap();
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
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: host,
            house: HouseId(0),
            position: position(0, 0),
        },
        Command::Spawn {
            template: child,
            house: HouseId(0),
            position: position(-2, 0),
        },
    ])
    .unwrap();
    (sim, host, child)
}

fn assert_render_view_matches_existing_queries(sim: &Sim) {
    let expected: Vec<_> = sim
        .entities()
        .filter_map(|entity| {
            let pose = sim.spatial_pose(entity)?;
            let mut bindings = Vec::new();
            let mut budget = 65_536;
            sim.visit_entity_bindings(entity, &mut budget, |value| bindings.push(value))
                .unwrap();
            Some((
                entity,
                pose,
                sim.facing(entity).unwrap(),
                sim.owner(entity).unwrap(),
                sim.template(entity).unwrap(),
                sim.is_blueprint_pending(entity).unwrap(),
                sim.health(entity),
                sim.teleport_seq(entity),
                bindings,
            ))
        })
        .collect();
    let mut actual = Vec::new();
    sim.visit_render_entities(|view| {
        let mut bindings = Vec::new();
        let mut budget = 65_536;
        view.visit_bindings(&mut budget, |value| bindings.push(value))
            .unwrap();
        actual.push((
            view.entity,
            view.pose,
            view.facing,
            view.owner,
            view.template,
            view.blueprint_pending,
            view.health,
            view.teleport_seq,
            bindings,
        ));
    });
    assert_eq!(actual, expected);
}

#[test]
fn topology_sequences_are_generation_safe_and_do_not_change_hashes() {
    let (mut observed, _, child_template) = topology_sim();
    let (mut plain, _, _) = topology_sim();
    observed.set_presentation_enabled(true);
    assert_render_view_matches_existing_queries(&observed);
    assert_render_view_matches_existing_queries(&plain);
    let ids: Vec<_> = observed.entities().collect();
    let host = observed.registry.get(ids[0]).unwrap();
    let child = observed.registry.get(ids[1]).unwrap();
    assert_eq!(observed.teleport_seq(ids[1]), Some(0));
    assert_eq!(plain.teleport_seq(ids[1]), None);
    assert!(
        observed
            .prepare_topology(&[TopologyOp::Exit {
                entity: child,
                stay: false
            }])
            .is_none()
    );
    assert_eq!(observed.teleport_seq(ids[1]), Some(0));
    let apply = |sim: &mut Sim, op| {
        let prepared = sim.prepare_topology(&[op]).unwrap();
        sim.commit_topology(prepared);
    };
    for (op, expected) in [
        (
            TopologyOp::Attach {
                entity: child,
                host,
            },
            1,
        ),
        (
            TopologyOp::Detach {
                entity: child,
                stay: false,
            },
            2,
        ),
        (
            TopologyOp::Enter {
                entity: child,
                host,
            },
            2,
        ),
        (
            TopologyOp::Exit {
                entity: child,
                stay: false,
            },
            3,
        ),
    ] {
        apply(&mut observed, op);
        apply(&mut plain, op);
        assert_eq!(observed.teleport_seq(ids[1]), Some(expected));
        assert_eq!(observed.state_hash(), plain.state_hash());
        assert_render_view_matches_existing_queries(&observed);
        assert_render_view_matches_existing_queries(&plain);
    }
    let destination = CellCoord { x: 3, y: 3 };
    for sim in [&mut observed, &mut plain] {
        let plan = sim
            .plan_relocation(
                &[(child, 0, 0)],
                engine_map::SurfaceNode {
                    cell: destination,
                    surface: engine_map::SurfaceId(0),
                },
                &[],
            )
            .unwrap();
        sim.commit_relocation(&plan);
    }
    assert_eq!(observed.teleport_seq(ids[1]), Some(4));
    assert!(observed.teleport_snapshot(child).1);
    assert_eq!(observed.state_hash(), plain.state_hash());
    observed.step(&[]).unwrap();
    plain.step(&[]).unwrap();
    assert_eq!(observed.teleport_seq(ids[1]), Some(4));
    assert!(!observed.teleport_snapshot(child).1);
    assert_eq!(observed.state_hash(), plain.state_hash());
    let commands = [
        Command::Despawn { entity: ids[1] },
        Command::Spawn {
            template: child_template,
            house: HouseId(0),
            position: position(-2, 0),
        },
    ];
    observed.step(&commands).unwrap();
    plain.step(&commands).unwrap();
    let replacement = observed.entities().find(|&id| id != ids[0]).unwrap();
    assert_ne!(replacement, ids[1]);
    assert_eq!(observed.teleport_seq(ids[1]), None);
    assert_eq!(observed.teleport_seq(replacement), Some(0));
    assert_render_view_matches_existing_queries(&observed);
    assert_eq!(observed.state_hash(), plain.state_hash());
    observed.set_presentation_enabled(false);
    assert!(observed.presentation.is_none());
    assert_eq!(observed.teleport_seq(replacement), None);
    observed.set_presentation_enabled(true);
    assert_eq!(observed.teleport_seq(replacement), Some(0));
}

#[test]
fn outbox_retains_first_events_and_resets_drop_count_at_frame_boundary() {
    let id = EntityId::from_wire(0).unwrap();
    let pose = SpatialPose {
        position: position(0, 0),
        z: SimFixed::from_bits(0),
        layer: Layer::Ground,
        surface_id: 0,
    };
    let event = PresentationEvent::ProjectileArrived {
        contact_land: None,
        projectile: id,
        template: engine_schema::TemplateId(0),
        pose,
        target: None,
    };
    let mut capture = PresentationCapture::default();
    for _ in 0..MAX_PRESENTATION_EVENTS_PER_FRAME + 3 {
        capture.record(event);
    }
    assert_eq!(capture.events.len(), MAX_PRESENTATION_EVENTS_PER_FRAME);
    assert!(capture.events.iter().all(|&record| record == event));
    assert_eq!(capture.dropped, 3);
    capture.begin_frame();
    assert!(capture.events.is_empty());
    assert_eq!(capture.dropped, 0);
}

#[test]
fn direct_launch_and_fused_physical_arrival_are_observed_but_expiry_is_not() {
    for (distance, lifetime, arrives) in [(1, 10, true), (2, 1, false)] {
        let ini = format!(
            "[Locomotor:Shell]\nMode=Ballistic\nSpeedPerTick=1.5625\nLifetime={lifetime}\n[Entity:Source]\n[Entity:Target]\n[Entity:Shot]\nLocomotor=Shell\nEvents=Arrival,Timeout\n[Event:Arrival]\nEvent=OnReachTarget\nEffect=Eff_DestroyEntity(Self)\n[Event:Timeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n"
        );
        let compiled = compile_ini("direct-presentation.ini", &ini).unwrap();
        let source = compiled.symbols.template("Source").unwrap();
        let target = compiled.symbols.template("Target").unwrap();
        let shot = compiled.symbols.template("Shot").unwrap();
        let mut sim = Sim::new(compiled.rules, 2);
        sim.step(&[
            Command::Spawn {
                template: source,
                house: HouseId(0),
                position: position(0, 0),
            },
            Command::Spawn {
                template: target,
                house: HouseId(1),
                position: position(distance, 0),
            },
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let source = sim.registry.get(ids[0]).unwrap();
        let target = sim.registry.get(ids[1]).unwrap();
        sim.set_presentation_enabled(true);
        let projectile = sim
            .launch_projectile(source, target, shot, 1 << 32)
            .unwrap();
        let projectile_id = sim.registry.id(projectile).unwrap();
        assert!(
            matches!(sim.presentation_events(), [PresentationEvent::ProjectileLaunched { projectile, .. }] if *projectile == projectile_id)
        );
        let mut derived = 0;
        let mut fused = true;
        sim.advance_vector_bodies::<false>(
            crate::vector_body::MotionPhase::Projectile,
            &mut derived,
            &mut fused,
            &mut 65_536,
            &mut false,
        );
        assert!(sim.is_alive_slot(projectile));
        let arrivals = sim.presentation_events().iter().filter(|event| matches!(event, PresentationEvent::ProjectileArrived { projectile, .. } if *projectile == projectile_id)).count();
        assert_eq!(arrivals, usize::from(arrives));
        fused = false;
        sim.advance_vector_bodies::<false>(
            crate::vector_body::MotionPhase::Projectile,
            &mut derived,
            &mut fused,
            &mut 65_536,
            &mut false,
        );
        assert!(!sim.is_alive_slot(projectile));
    }
}
