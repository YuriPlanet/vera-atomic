// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{CellCoord, StaticMap, SurfaceId, SurfaceNode, TerrainCell};
use engine_schema::{CounterId, SurfaceSpanId, TileResourceId, compile_ini};
use std::sync::Arc;

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..8)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                            land_type: 0,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    )
}

fn at(x: i32) -> Position {
    Position::at_cell_center(CellCoord { x, y: 0 })
}

const Q: i64 = 1_i64 << 32;

fn set_air(sim: &mut Sim, entity: SlotHandle, z: i64) {
    let pose = sim.spatial_pose_slot(entity).unwrap();
    sim.commit_spatial_pose(
        entity,
        SpatialPose {
            layer: Layer::Air,
            z: SimFixed::from_bits(z),
            ..pose
        },
    );
}

struct Scene {
    sim: Sim,
    target_id: EntityId,
    projectile: SlotHandle,
    reach: CounterId,
    timeout: CounterId,
}

fn scene(speed: &str, source_z: i64, target_z: i64) -> Scene {
    let ini = format!(
        "[SurfaceSpan:Deck]
SurfaceId=7
From=2,0
To=5,0
Height=2
LandType=Clear
[Counter:Cargo]
Scope=Entity
Min=0
Max=10
Initial=0
[Counter:ReachCount]
Scope=Global
Min=0
Max=10
Initial=0
[Counter:TimeoutCount]
Scope=Global
Min=0
Max=10
Initial=0
[TileResource:Ore]
Capacity=10
Interval=100
Cells=Cell(2,0,10),Cell(4,0,10)
[Locomotor:Shell]
Mode=Ballistic
SpeedPerTick={speed}
BlockedByTerrain=yes
[Entity:Source]
Counters=Cargo
[Entity:Target]
Vitality.MaxHP=100
[Entity:Shot]
Locomotor=Shell
Events=Reach,Timeout
[Event:Reach]
Event=OnReachTarget
Effect=Eff_DealDamage(Target,40),Eff_TransferTileCounter(Ore,Source,Cargo,1,1),Eff_AddCounter(Global,ReachCount,1),Eff_DestroyEntity(Self)
[Event:Timeout]
Event=OnMotionTimeout
Effect=Eff_AddCounter(Global,TimeoutCount,1),Eff_DestroyEntity(Self)
"
    );
    let compiled = compile_ini("b3-projectile.ini", &ini).unwrap();
    let symbols = compiled.symbols;
    let source_type = symbols.template("Source").unwrap();
    let target_type = symbols.template("Target").unwrap();
    let shot_type = symbols.template("Shot").unwrap();
    let reach = symbols.counter("ReachCount").unwrap();
    let timeout = symbols.counter("TimeoutCount").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: source_type,
            house: HouseId(0),
            position: at(0),
        },
        Command::Spawn {
            template: target_type,
            house: HouseId(0),
            position: at(6),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let source = sim.registry.get(ids[0]).unwrap();
    let target = sim.registry.get(ids[1]).unwrap();
    set_air(&mut sim, source, source_z);
    set_air(&mut sim, target, target_z);
    let projectile = sim
        .launch_projectile(source, target, shot_type, 1_i64 << 32)
        .unwrap();
    Scene {
        sim,
        target_id: ids[1],
        projectile,
        reach,
        timeout,
    }
}

fn counter(sim: &Sim, counter: CounterId) -> i64 {
    sim.counter(ScopeTarget::Global, counter).unwrap()
}

fn tile(sim: &Sim, x: i32) -> Option<i64> {
    sim.tile_resource(CellCoord { x, y: 0 }, TileResourceId(0))
}

fn deck_node(x: i32) -> SurfaceNode {
    SurfaceNode {
        surface: SurfaceId(7),
        cell: CellCoord { x, y: 0 },
    }
}

fn run_until_terminated(scene: &mut Scene) {
    for _ in 0..12 {
        scene.sim.step(&[]).unwrap();
        if !scene.sim.is_alive_slot(scene.projectile) {
            return;
        }
    }
    panic!("projectile did not terminate");
}

#[test]
fn projectile_hits_bridge_deck_records_face_and_leaves_span_and_occupancy_alone() {
    for speed in ["1.5625", "1"] {
        let mut scene = scene(speed, 2 * Q, 0);
        run_until_terminated(&mut scene);
        assert_eq!(scene.sim.health(scene.target_id), Some((100, 100)));
        assert_eq!(counter(&scene.sim, scene.reach), 1);
        assert_eq!(counter(&scene.sim, scene.timeout), 0);
        assert_eq!(tile(&scene.sim, 4), Some(9));
        assert_eq!(tile(&scene.sim, 2), Some(10));
        assert!(scene.sim.surface_enabled(deck_node(4)));
        assert!(scene.sim.surface_passability.span_enabled(SurfaceSpanId(0)));
        assert!(!scene.sim.debug_node_occupied(deck_node(4)));
    }
}

#[test]
fn broken_deck_and_underpass_paths_are_crossed_without_surface_contact() {
    for (broken, source_z, target_z) in [(true, 2 * Q, Q / 64), (false, Q / 2, Q / 2)] {
        let mut scene = scene("1.5625", source_z, target_z);
        if broken {
            let map = scene.sim.map.clone().unwrap();
            scene
                .sim
                .surface_passability
                .set(&map, SurfaceSpanId(0), false);
            assert!(!scene.sim.surface_enabled(deck_node(4)));
        }
        run_until_terminated(&mut scene);
        assert_eq!(
            scene.sim.health(scene.target_id),
            Some((60, 100)),
            "broken={broken}"
        );
        assert_eq!(counter(&scene.sim, scene.reach), 1);
        assert_eq!(counter(&scene.sim, scene.timeout), 0);
        assert_eq!(tile(&scene.sim, 4), Some(10));
        assert_eq!(tile(&scene.sim, 2), Some(10));
    }
}

#[test]
fn projectile_budget_exhaustion_preserves_full_state_then_hits_deck() {
    let mut scene = scene("1.5625", 2 * Q, 0);
    scene.sim.step(&[]).unwrap();
    let before = scene.sim.state_hash();
    let pose = scene.sim.spatial_pose_slot(scene.projectile).unwrap();
    let (mut derived, mut fused) = (0, false);
    let mut exhausted;
    for limit in [0_usize, 1, 4] {
        let mut small = limit;
        exhausted = false;
        scene.sim.advance_vector_bodies::<false>(
            crate::vector_body::MotionPhase::Projectile,
            &mut derived,
            &mut fused,
            &mut small,
            &mut exhausted,
        );
        assert!(exhausted, "budget {limit}");
        assert_eq!(scene.sim.state_hash(), before, "budget {limit}");
        assert_eq!(
            scene.sim.spatial_pose_slot(scene.projectile),
            Some(pose),
            "budget {limit}"
        );
    }

    let mut budget;
    exhausted = false;
    for _ in 0..8 {
        budget = 4096;
        scene.sim.advance_vector_bodies::<false>(
            crate::vector_body::MotionPhase::Projectile,
            &mut derived,
            &mut fused,
            &mut budget,
            &mut exhausted,
        );
        scene.sim.settle_effects::<false>(&mut derived, &mut fused);
    }
    assert_eq!(
        tile(&scene.sim, 4),
        Some(9),
        "alive={} pose={:?} tile2={:?} health={:?} reach={}",
        scene.sim.is_alive_slot(scene.projectile),
        scene.sim.spatial_pose_slot(scene.projectile),
        tile(&scene.sim, 2),
        scene.sim.health(scene.target_id),
        counter(&scene.sim, scene.reach),
    );
    assert_eq!(scene.sim.health(scene.target_id), Some((100, 100)));
    assert!(scene.sim.surface_enabled(deck_node(4)));
}

#[test]
fn collision_and_lifetime_on_same_frame_terminate_once_without_timeout() {
    let no_destroy = "[Locomotor:Shell]\nMode=Ballistic\nSpeedPerTick=1.5625\nLifetime=3\nBlockedByTerrain=yes\n\
[Counter:ReachCount]\nScope=Global\nMin=0\nMax=10\nInitial=0\n\
[Counter:TimeoutCount]\nScope=Global\nMin=0\nMax=10\nInitial=0\n\
[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=2,0\nTo=5,0\nHeight=2\nLandType=Clear\n\
[Entity:Source]\n[Entity:Target]\nVitality.MaxHP=100\n\
[Entity:Shot]\nLocomotor=Shell\nEvents=Reach,Timeout\n\
[Event:Reach]\nEvent=OnReachTarget\nEffect=Eff_AddCounter(Global,ReachCount,1)\n\
[Event:Timeout]\nEvent=OnMotionTimeout\nEffect=Eff_AddCounter(Global,TimeoutCount,1)\n";
    let compiled = compile_ini("same-frame.ini", no_destroy).unwrap();
    let symbols = compiled.symbols;
    let source_type = symbols.template("Source").unwrap();
    let target_type = symbols.template("Target").unwrap();
    let shot_type = symbols.template("Shot").unwrap();
    let reach = symbols.counter("ReachCount").unwrap();
    let timeout = symbols.counter("TimeoutCount").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: source_type,
            house: HouseId(0),
            position: at(0),
        },
        Command::Spawn {
            template: target_type,
            house: HouseId(0),
            position: at(6),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let source = sim.registry.get(ids[0]).unwrap();
    let target = sim.registry.get(ids[1]).unwrap();
    set_air(&mut sim, source, 2 * Q);
    set_air(&mut sim, target, 0);
    let projectile = sim
        .launch_projectile(source, target, shot_type, 1_i64 << 32)
        .unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.is_alive_slot(projectile));
    let pose = sim.spatial_pose_slot(projectile).unwrap();
    assert_eq!(pose.layer, Layer::Air);
    assert_eq!(pose.z.to_bits(), engine_math::terrain_level_z(2).to_bits());
    assert!(!sim.debug_node_occupied(deck_node(4)));
    assert!(sim.surface_enabled(deck_node(4)));
    assert_eq!(counter(&sim, reach), 1);
    assert_eq!(counter(&sim, timeout), 0);
    assert_eq!(
        sim.entities
            .vector_bodies
            .get(projectile.slot)
            .map(|body| body.terminal),
        Some(true)
    );
    assert!(sim.surface_enabled(deck_node(4)));
}
