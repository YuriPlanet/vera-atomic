// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::combat::area_surface_tests::{crossings_map, node, pose_on, spawn_on};
use engine_map::CellCoord;
use engine_schema::{TemplateId, compile_ini};
use std::sync::Arc;

const INI: &str = "\
[Tag:Solid]\n\
[Warhead:Blast]\n\
[SearchArea:ContactBlast]\nRadius=2.5\nSurfaceSource=Contact\nMaxTargets=64\nSampleFootprints=yes\n\
[Effect:Splash]\nOp=Eff_DealDamage(Target,40,Warhead=Blast)\n\
[Locomotor:Shell]\nMode=Ballistic\nSpeedPerTick=1.5625\nBlockedByTerrain=yes\nBlockedByTags=Solid\n\
[Entity:Source]\nVitality.MaxHP=100\n\
[Entity:Target]\nVitality.MaxHP=100\nTags=Solid\nCollider.Height=2\n\
[Entity:Other]\nVitality.MaxHP=100\n\
[Entity:Shot]\nLocomotor=Shell\nEvents=Reach\n\
[Event:Reach]\nEvent=OnReachTarget\n\
Effect=Eff_DealDamage(Target,40,Warhead=Blast),Eff_SearchArea(TargetCell,ContactBlast,Splash),Eff_DestroyEntity(Self)\n";

struct Fixture {
    sim: Sim,
    map: Arc<engine_map::StaticMap>,
    source: EntityId,
    target: EntityId,
    shore: EntityId,
    under: EntityId,
    parallel: EntityId,
    air: EntityId,
    shot_template: TemplateId,
}

fn fixture() -> Fixture {
    let compiled = compile_ini("b4-projectile.ini", INI).unwrap();
    let symbols = compiled.symbols;
    let source_template = symbols.template("Source").unwrap();
    let target_template = symbols.template("Target").unwrap();
    let other_template = symbols.template("Other").unwrap();
    let shot_template = symbols.template("Shot").unwrap();
    let map = crossings_map(false, 30);
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map.clone(),
    )
    .unwrap();
    let source = spawn_on(&mut sim, source_template, CellCoord { x: 13, y: 12 }, 1);
    let target = spawn_on(&mut sim, target_template, CellCoord { x: 18, y: 12 }, 1);
    let shore = spawn_on(&mut sim, other_template, CellCoord { x: 19, y: 12 }, 0);
    let under = spawn_on(&mut sim, other_template, CellCoord { x: 18, y: 12 }, 0);
    let parallel = spawn_on(&mut sim, other_template, CellCoord { x: 17, y: 12 }, 2);
    let air = spawn_on(&mut sim, other_template, CellCoord { x: 17, y: 12 }, 0);

    let source_handle = sim.registry.get(source).unwrap();
    let mut source_pose = pose_on(&map, 1, CellCoord { x: 13, y: 12 });
    source_pose.layer = Layer::Air;
    source_pose.surface_id = 0;
    source_pose.z = SimFixed::from_bits(3_i64 << 32);
    sim.commit_spatial_pose(source_handle, source_pose);

    let air_handle = sim.registry.get(air).unwrap();
    let mut air_pose = pose_on(&map, 0, CellCoord { x: 17, y: 12 });
    air_pose.layer = Layer::Air;
    air_pose.z = SimFixed::from_bits(2_i64 << 32);
    sim.commit_spatial_pose(air_handle, air_pose);

    Fixture {
        sim,
        map,
        source,
        target,
        shore,
        under,
        parallel,
        air,
        shot_template,
    }
}

#[test]
fn projectile_direct_hit_splash_uses_saved_contact_surface() {
    let mut f = fixture();
    let source = f.sim.registry.get(f.source).unwrap();
    let target = f.sim.registry.get(f.target).unwrap();
    let shot = f
        .sim
        .launch_projectile(source, target, f.shot_template, 1_i64 << 32)
        .unwrap();
    for _ in 0..24 {
        f.sim.step(&[]).unwrap();
        if !f.sim.is_alive_slot(shot) {
            break;
        }
    }
    assert!(!f.sim.is_alive_slot(shot), "projectile terminated");
    assert_eq!(
        f.sim.health(f.target),
        Some((20, 100)),
        "direct hit + splash"
    );
    assert_eq!(
        f.sim.health(f.shore),
        Some((60, 100)),
        "bridge blast reaches shore"
    );
    assert_eq!(
        f.sim.health(f.under),
        Some((100, 100)),
        "underbridge isolated"
    );
    assert_eq!(
        f.sim.health(f.parallel),
        Some((100, 100)),
        "parallel bridge isolated"
    );
    assert_eq!(f.sim.health(f.air), Some((100, 100)), "air target excluded");
}

#[test]
fn projectile_terrain_contact_snapshot_centers_contact_splash() {
    let mut f = fixture();
    let source = f.sim.registry.get(f.source).unwrap();
    let target = f.sim.registry.get(f.target).unwrap();
    f.sim
        .commit_spatial_pose(target, pose_on(&f.map, 0, CellCoord { x: 1, y: 2 }));
    let surface = SurfaceTarget {
        node: node(1, 18, 12),
        position: Position::at_cell_center(CellCoord { x: 18, y: 12 }),
    };
    let shot = f
        .sim
        .launch_projectile_at_surface(source, surface, f.shot_template, 1_i64 << 32, HouseId(0), 0)
        .unwrap();
    for _ in 0..24 {
        f.sim.step(&[]).unwrap();
        if !f.sim.is_alive_slot(shot) {
            break;
        }
    }
    assert!(!f.sim.is_alive_slot(shot), "projectile terminated");
    assert_eq!(
        f.sim.health(f.target),
        Some((100, 100)),
        "moved target untouched"
    );
    assert_eq!(
        f.sim.health(f.shore),
        Some((60, 100)),
        "terrain deck contact reaches shore"
    );
    assert_eq!(f.sim.health(f.under), Some((100, 100)));
    assert_eq!(f.sim.health(f.parallel), Some((100, 100)));
    assert_eq!(f.sim.health(f.air), Some((100, 100)));
}

#[test]
fn delayed_reach_uses_saved_hit_surface_after_target_moves() {
    let mut f = fixture();
    let source = f.sim.registry.get(f.source).unwrap();
    let target = f.sim.registry.get(f.target).unwrap();
    let shot = f
        .sim
        .launch_projectile(source, target, f.shot_template, 1_i64 << 32)
        .unwrap();
    let old = f.sim.spatial_pose_slot(shot).unwrap();
    let body = *f.sim.entities.vector_bodies.get(shot.slot).unwrap();
    let impact_position = Position::at_cell_center(CellCoord { x: 18, y: 12 });
    let impact_pose = SpatialPose {
        position: impact_position,
        z: pose_on(&f.map, 1, CellCoord { x: 18, y: 12 }).z,
        layer: Layer::Air,
        surface_id: 0,
    };
    let snapshot = SurfaceTarget {
        node: node(1, 18, 12),
        position: impact_position,
    };
    let update = crate::vector_body::VectorUpdate {
        entity: shot,
        body,
        old,
        pose: impact_pose,
        reached: true,
        hit: Some((impact_pose, Some(target), CellCoord { x: 18, y: 12 })),
        hit_contact: Some(snapshot),
        support: None,
        desired_altitude: None,
        spawn: false,
        deferred: false,
        boundary: false,
        boundary_hold: false,
    };
    f.sim.finish_vector_impact(update);
    let moved_pose = pose_on(&f.map, 0, CellCoord { x: 10, y: 2 });
    f.sim.commit_spatial_pose(target, moved_pose);
    let phase = f.sim.entities.vector_bodies.get(shot.slot).unwrap().phase;
    let (mut derived, mut fused) = (0, false);
    f.sim
        .drain_vector_events::<false>(phase, &mut derived, &mut fused);
    f.sim.settle_effects::<false>(&mut derived, &mut fused);

    assert_eq!(
        f.sim.health(f.target),
        Some((60, 100)),
        "moved target takes only the direct hit, not deck-centered splash"
    );
    assert_eq!(
        f.sim.health(f.shore),
        Some((60, 100)),
        "saved deck contact still reaches the connected shore"
    );
    assert_eq!(f.sim.health(f.under), Some((100, 100)));
    assert_eq!(f.sim.health(f.parallel), Some((100, 100)));
    assert_eq!(f.sim.health(f.air), Some((100, 100)));
}
