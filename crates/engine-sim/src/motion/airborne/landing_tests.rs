// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::vector_body::VectorUpdate;
use engine_map::{SurfaceId, SurfaceNode, TerrainCell};
use std::sync::Arc;

#[test]
fn expired_motion_notifies_when_a_planned_deck_lease_was_taken() {
    let ini = "\
[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=0,0\nHeight=2\nLandType=Clear\n\
[Counter:Timeout]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Locomotor:Air]\nMode=Flight\nSpeedPerTick=0.5\nPreferredHeight=3\nLiftRate=0.5\nLifetime=10\nGroundContact=LandToGrid\n\
[Event:Timeout]\nEvent=OnMotionTimeout\nEffect=Eff_AddCounter(Self,Timeout,1)\n\
[Entity:Plane]\nLocomotor=Air\nCounters=Timeout\nEvents=Timeout\n\
[Entity:Blocker]\n";
    let compiled = engine_schema::compile_ini("contested-deck.ini", ini).unwrap();
    let plane = compiled.symbols.template("Plane").unwrap();
    let blocker = compiled.symbols.template("Blocker").unwrap();
    let timeout = compiled.symbols.counter("Timeout").unwrap();
    let cell = CellCoord { x: 0, y: 0 };
    let map = StaticMap::from_cells(vec![(
        cell,
        TerrainCell {
            ramp: 0,
            height: 0,
            edges: 15,
            land_type: 0,
            blocked: false,
        },
    )])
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
    let position = Position::at_cell_center(cell);
    sim.step(&[
        Command::Spawn {
            template: plane,
            house: HouseId(0),
            position,
        },
        Command::SpawnOnSurface {
            template: blocker,
            house: HouseId(0),
            position,
            surface_id: 7,
        },
    ])
    .unwrap();
    let id = sim
        .entities()
        .find(|&id| sim.template(id) == Some(plane))
        .unwrap();
    let entity = sim.registry.get(id).unwrap();
    let mut body = *sim.entities.vector_bodies.get(entity.slot).unwrap();
    body.age = 10;
    body.timed_out = false;
    body.ground_contact = GroundContactPolicy::LandToGrid;
    body.motion.velocity.z = -(1_i64 << 32);
    let old = sim.spatial_pose(id).unwrap();
    let pose = SpatialPose {
        z: engine_math::terrain_level_z(2),
        ..old
    };
    let node = SurfaceNode {
        surface: SurfaceId(7),
        cell,
    };
    // Even the retry candidate must recheck its actual support. Exhaustion
    // while doing so defers instead of reporting a new obstruction.
    let mut short = 2;
    assert_eq!(
        sim.blocked_landing_available(entity, pose, None, 0, &mut short),
        Err(())
    );
    let mut enough = 3;
    assert_eq!(
        sim.blocked_landing_available(entity, pose, None, 0, &mut enough),
        Ok(false)
    );
    assert_eq!(enough, 0);
    // The frame proposal found this deck before another actor's serial
    // landing committed the lease; now revalidation must retain timeout.
    sim.commit_spatial_pose(entity, pose);
    sim.finish_ground_vector(VectorUpdate {
        entity,
        body,
        old,
        pose,
        reached: false,
        hit: None,
        hit_contact: None,
        support: Some(node),
        desired_altitude: None,
        spawn: false,
        deferred: false,
        boundary: false,
        boundary_hold: false,
    });
    sim.drain_vector_events::<false>(MotionPhase::Body, &mut 0, &mut false);
    assert_eq!(sim.counter(ScopeTarget::Entity(id), timeout), Some(1));
    assert_eq!(sim.spatial_pose(id).unwrap().layer, Layer::Air);
    assert!(
        sim.entities
            .vector_bodies
            .get(entity.slot)
            .unwrap()
            .timed_out
    );
}

#[test]
fn landing_tries_other_free_subcells_when_the_first_is_above_the_contact() {
    let ini = "[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=0.5\n[Entity:Unit]\nLocomotor=Walk\nSubCellSlots=5\n";
    let compiled = engine_schema::compile_ini("ramp-subcell.ini", ini).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let cell = CellCoord { x: 0, y: 0 };
    let ground = TerrainCell {
        ramp: 0,
        height: 0,
        edges: 15,
        land_type: 0,
        blocked: false,
    };
    let deck = SurfaceNode {
        surface: SurfaceId(7),
        cell,
    };
    let slope = TerrainCell {
        ramp: 3,
        height: 2,
        ..ground
    };
    let map = StaticMap::from_cells(vec![(cell, ground)])
        .unwrap()
        .with_topology(
            vec![engine_map::SurfaceCell {
                node: deck,
                terrain: slope,
            }],
            vec![],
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
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: Position::at_cell_center(cell),
    }])
    .unwrap();
    let entity = sim.registry.get(sim.entities().next().unwrap()).unwrap();
    let level = engine_math::TERRAIN_LEVEL_Q32;
    let ceiling = SimFixed::from_bits(2 * level + 3 * level / 8);
    let landing = sim.landing_on_node(entity, deck, Some(ceiling)).unwrap();
    assert_eq!(landing.lease.unwrap().slot, movement::SubSlot::Shared(2));
    assert!(landing.pose.z <= ceiling);
    assert!(
        sim.movement
            .cell_snapshot_node(deck)
            .select(sim.ground_access(entity), None)
            .is_some()
    );
    assert!(
        sim.landing_on_node(entity, deck, Some(engine_math::terrain_level_z(2)))
            .is_none()
    );
}

#[test]
fn exact_hover_waypoint_contact_emits_reach_once() {
    let ini = "\
[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=0,0\nHeight=2\nLandType=Clear\n\
[Counter:Reach]\nScope=Entity\nMin=0\nMax=2\nInitial=0\n\
[Locomotor:Air]\nMode=Flight\nSpeedPerTick=0.5\nPreferredHeight=1\nLiftRate=0.5\nGroundContact=HoverClamp\n\
[Event:Reach]\nEvent=OnReachTarget\nEffect=Eff_AddCounter(Self,Reach,1)\n\
[Entity:Plane]\nLocomotor=Air\nCounters=Reach\nEvents=Reach\n";
    let compiled = engine_schema::compile_ini("hover-exact-contact.ini", ini).unwrap();
    let template = compiled.symbols.template("Plane").unwrap();
    let reach = compiled.symbols.counter("Reach").unwrap();
    let cell = CellCoord { x: 0, y: 0 };
    let terrain = TerrainCell {
        ramp: 0,
        height: 0,
        edges: 15,
        land_type: 0,
        blocked: false,
    };
    let map = StaticMap::from_cells(vec![(cell, terrain)]).unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
    )
    .unwrap();
    let position = Position::at_cell_center(cell);
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position,
    }])
    .unwrap();
    let id = sim.entities().next().unwrap();
    let entity = sim.registry.get(id).unwrap();
    let mut body = *sim.entities.vector_bodies.get(entity.slot).unwrap();
    body.waypoints_mut()
        .unwrap()
        .set_order(&[cell], false, false, false, position);
    let old = sim.spatial_pose(id).unwrap();
    let pose = SpatialPose {
        z: engine_math::terrain_level_z(2),
        ..old
    };
    sim.commit_spatial_pose(entity, pose);
    sim.finish_ground_vector(VectorUpdate {
        entity,
        body,
        old,
        pose,
        reached: true,
        hit: None,
        hit_contact: None,
        support: Some(SurfaceNode {
            surface: SurfaceId(7),
            cell,
        }),
        desired_altitude: Some(pose.z.to_bits()),
        spawn: false,
        deferred: false,
        boundary: false,
        boundary_hold: false,
    });
    sim.drain_vector_events::<false>(MotionPhase::Body, &mut 0, &mut false);
    assert_eq!(sim.counter(ScopeTarget::Entity(id), reach), Some(1));
    assert!(sim.movement_status(id).unwrap().ready);
    sim.step(&[]).unwrap();
    assert_eq!(sim.counter(ScopeTarget::Entity(id), reach), Some(1));
}
