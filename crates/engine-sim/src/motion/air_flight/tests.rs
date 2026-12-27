// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;
use engine_schema::compile_ini;
use std::sync::Arc;

#[test]
fn controlled_flight_integrates_and_starts_orders_from_committed_pose() {
    let compiled = compile_ini(
        "air-pose.ini",
        "\
[Locomotor:Air]\nMode=Flight\nSpeedPerTick=0.78125\nMinSpeedPerTick=0\nPreferredHeight=2\nLiftRate=0.5\n\
[Entity:Plane]\nLocomotor=Air\n",
    )
    .unwrap();
    let plane = compiled.symbols.template("Plane").unwrap();
    let map = StaticMap::from_cells(
        (0..8)
            .map(|x| {
                (
                    CellCoord { x, y: 0 },
                    TerrainCell {
                        ramp: 0,
                        land_type: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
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
    let center = |x| Position::at_cell_center(CellCoord { x, y: 0 });
    sim.step(&[Command::Spawn {
        template: plane,
        house: HouseId(0),
        position: center(1),
    }])
    .unwrap();
    let id = sim.entities().next().unwrap();
    let handle = sim.registry.get(id).unwrap();
    let original = sim.spatial_pose(id).unwrap();
    let relocated = SpatialPose {
        position: center(4),
        ..original
    };
    sim.commit_spatial_pose(handle, relocated);
    sim.step(&[]).unwrap();
    assert_eq!(sim.spatial_pose(id), Some(relocated));
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target: CellCoord { x: 6, y: 0 },
        append: false,
    }])
    .unwrap();
    assert_eq!(
        sim.entities
            .vector_bodies
            .get(handle.slot)
            .unwrap()
            .waypoints()
            .unwrap()
            .holding,
        CellCoord { x: 4, y: 0 }
    );
    assert!(sim.position(id).unwrap().x > relocated.position.x);
    assert_eq!(sim.spatial_pose(id).unwrap().z, relocated.z);
}

#[test]
fn reached_waypoint_advances_when_landing_is_blocked_without_reach_event() {
    use crate::vector_body::{GroundContactPolicy, MotionPhase, VectorUpdate};

    let ini = "\
[Locomotor:Air]\nMode=Flight\nSpeedPerTick=0.78125\nMinSpeedPerTick=0\nPreferredHeight=2\nLiftRate=0.5\n\
[Counter:Reach]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Counter:Blocked]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Event:Reach]\nEvent=OnReachTarget\nEffect=Eff_AddCounter(Self,Reach,1)\n\
[Event:Blocked]\nEvent=OnLandingBlocked\nEffect=Eff_AddCounter(Self,Blocked,1)\n\
[Entity:Blocker]\n\
[Entity:Plane]\nLocomotor=Air\nCounters=Reach,Blocked\nEvents=Reach,Blocked\n";
    let compiled = compile_ini("air-reach-blocked.ini", ini).unwrap();
    let plane = compiled.symbols.template("Plane").unwrap();
    let blocker = compiled.symbols.template("Blocker").unwrap();
    let reach = compiled.symbols.counter("Reach").unwrap();
    let blocked = compiled.symbols.counter("Blocked").unwrap();
    let cell = CellCoord { x: 0, y: 0 };
    let map = StaticMap::from_cells(vec![(
        cell,
        TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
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
            template: blocker,
            house: HouseId(0),
            position,
        },
        Command::Spawn {
            template: plane,
            house: HouseId(0),
            position,
        },
    ])
    .unwrap();
    let id = sim
        .entities()
        .find(|&id| sim.template(id) == Some(plane))
        .unwrap();
    let entity = sim.registry.get(id).unwrap();
    let old = sim.spatial_pose(id).unwrap();
    let mut body = *sim.entities.vector_bodies.get(entity.slot).unwrap();
    body.waypoints_mut()
        .unwrap()
        .set_order(&[cell], false, false, false, position);
    body.ground_contact = GroundContactPolicy::LandToGrid;
    body.motion.velocity.z = -(1_i64 << 32);
    let pose = SpatialPose {
        z: SimFixed::from_bits(0),
        ..old
    };
    // Exercise the frame's already-published proposal at the exact arrival/contact boundary.
    *sim.entities.vector_bodies.get_mut(entity.slot).unwrap() = body;
    sim.commit_spatial_pose(entity, pose);
    sim.finish_ground_vector(VectorUpdate {
        entity,
        body,
        old,
        pose,
        reached: true,
        hit: None,
        hit_contact: None,
        support: None,
        desired_altitude: None,
        spawn: false,
        deferred: false,
        boundary: false,
        boundary_hold: false,
    });
    sim.drain_vector_events::<false>(MotionPhase::Body, &mut 0, &mut false);
    let status = sim.movement_status(id).unwrap();
    assert!(status.ready);
    assert_eq!(status.arrivals, 1);
    assert_eq!(sim.counter(ScopeTarget::Entity(id), blocked), Some(1));
    assert_eq!(sim.counter(ScopeTarget::Entity(id), reach), Some(0));
    assert!(sim.entities.vector_bodies.get(entity.slot).unwrap().blocked);
    sim.step(&[]).unwrap();
    assert!(!sim.entities.vector_bodies.get(entity.slot).unwrap().blocked);
    let resumed = sim.movement_status(id).unwrap();
    assert!(resumed.ready);
    assert_eq!(resumed.arrivals, 1);
    assert_eq!(sim.counter(ScopeTarget::Entity(id), reach), Some(0));
}

#[test]
fn clearance_sources_share_the_same_surface_and_do_not_cut_horizontal_thrust() {
    let trace = |source: &str, roof_x, terrain_x| {
        let ini = format!(
            "[Locomotor:Fly]
Mode=Flight
SpeedPerTick=0.25
PreferredHeight=2
LiftRate=0.5
GroundContact=HoverClamp
ClearanceAhead=5
DepartureFraction=0.5
{source}
[Entity:Flyer]
Locomotor=Fly
[Entity:Roof]
Collider.Height=3
"
        );
        let compiled = compile_ini("clearance.ini", &ini).unwrap();
        let plane = compiled.symbols.template("Flyer").unwrap();
        let roof = compiled.symbols.template("Roof").unwrap();
        let map = StaticMap::from_cells(
            (0..10)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: if x == terrain_x { 4 } else { 0 },
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap();
        let house = HouseId(0);
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            Arc::new(map),
        )
        .unwrap();
        let spawn = |template, x| Command::Spawn {
            template,
            house,
            position: Position::at_cell_center(CellCoord { x, y: 0 }),
        };
        sim.step(&[spawn(plane, 1), spawn(roof, roof_x)]).unwrap();
        let id = sim
            .entities()
            .find(|&id| sim.template(id) == Some(plane))
            .unwrap();
        let before = sim.spatial_pose(id).unwrap();
        sim.step(&[Command::Move {
            house,
            entities: vec![id],
            target: CellCoord { x: 9, y: 0 },
            append: false,
        }])
        .unwrap();
        let after = sim.spatial_pose(id).unwrap();
        assert!(after.position.x > before.position.x);
        (after.position, after.z.to_bits() - before.z.to_bits())
    };
    let flat = trace("", 7, 0);
    assert_eq!(flat.1, 0, "a roof six cells away is not in range yet");
    let raised = trace("ClearanceSource=Occupied", 6, 0);
    assert_eq!(raised, (flat.0, 1 << 31));
    assert_eq!(trace("", 6, 0), raised);
    assert_eq!(trace("ClearanceSource=Surface", 6, 0), flat);
    assert_eq!(trace("ClearanceSource=Surface", 6, 6), raised);
}
