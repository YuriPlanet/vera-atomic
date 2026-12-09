// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;
use engine_schema::compile_ini;
use std::sync::Arc;

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

#[test]
fn projectile_reach_event_sphere_uses_actual_airburst_height() {
    let input = "[Warhead:Blast]\n[SearchArea:BlastArea]\nRadius=2\nShape=Sphere\nLayer=Air\nMaxTargets=256\nSampleFootprints=yes\n[Effect:BlastLeaf]\nOp=Eff_DealDamage(Target,100,Warhead=Blast)\n\
[Locomotor:Shell]\nMode=Ballistic\nTrajectory=Linear\nSpeed=100\n\
[Entity:Attacker]\n\
[Entity:Victim]\nVitality.MaxHP=200\n\
[Entity:Shot]\nLocomotor=Shell\nEvents=Impact,Timeout\n\
[Event:Impact]\nEvent=OnReachTarget\nEffect=Eff_SearchArea(Self,BlastArea,BlastLeaf),Eff_DestroyEntity(Self)\n\
[Event:Timeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n";
    let compiled = compile_ini("sphere-airburst.ini", input).unwrap();
    let source = compiled.symbols.template("Attacker").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let shell = compiled.symbols.template("Shot").unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let cells = (0..3)
        .flat_map(|y| (0..6).map(move |x| (CellCoord { x, y }, terrain)))
        .collect();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0
            };
            2
        ],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    let spawn = |template, x, y| Command::Spawn {
        template,
        house: HouseId(0),
        position: position(x, y),
    };
    sim.step(&[
        spawn(source, 0, 0),
        spawn(victim, 3, 0),
        spawn(victim, 4, 0),
        spawn(victim, 4, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let handles: Vec<_> = ids
        .iter()
        .map(|&id| sim.registry.get(id).unwrap())
        .collect();
    for (handle, z) in handles[1..].iter().copied().zip([4, 5, 0]) {
        let pose = sim.spatial_pose_slot(handle).unwrap();
        sim.commit_spatial_pose(
            handle,
            SpatialPose {
                layer: Layer::Air,
                z: SimFixed::from_int(z),
                ..pose
            },
        );
    }
    let projectile = sim
        .launch_projectile(handles[0], handles[1], shell, 1 << 32)
        .unwrap();
    for _ in 0..12 {
        sim.step(&[]).unwrap();
        if !sim.is_alive_slot(projectile) {
            break;
        }
    }
    assert!(!sim.is_alive_slot(projectile));
    assert_eq!(sim.health(ids[1]), Some((100, 200)));
    assert_eq!(sim.health(ids[2]), Some((100, 200)));
    assert_eq!(sim.health(ids[3]), Some((200, 200)));
}

#[test]
fn sphere_early_collision_uses_actual_impact_not_original_target() {
    let input = "[Tag:Solid]\n[Warhead:Blast]\n[SearchArea:BlastArea]\nRadius=2\nShape=Sphere\nLayer=Air\nMaxTargets=256\nSampleFootprints=yes\n[Effect:BlastLeaf]\nOp=Eff_DealDamage(Target,100,Warhead=Blast)\n\
[Locomotor:Shell]\nMode=Ballistic\nSpeed=100\nBlockedByTags=Solid\n\
[Entity:Attacker]\n[Entity:Victim]\nVitality.MaxHP=200\n\
[Entity:Wall]\nCollider.Height=3\nTags=Solid\nVitality.MaxHP=100\n\
[Entity:Shot]\nLocomotor=Shell\nEvents=Impact\n\
[Event:Impact]\nEvent=OnReachTarget\nEffect=Eff_SearchArea(Self,BlastArea,BlastLeaf),Eff_DestroyEntity(Self)\n";
    let compiled = compile_ini("sphere-early-impact.ini", input).unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let cells = (0..3)
        .flat_map(|y| (0..8).map(move |x| (CellCoord { x, y }, terrain)))
        .collect();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0
            };
            2
        ],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    let spawn = |name, x, y| Command::Spawn {
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(0),
        position: position(x, y),
    };
    sim.step(&[
        spawn("Attacker", 0, 0),
        spawn("Victim", 6, 0),
        spawn("Wall", 2, 0),
        spawn("Victim", 2, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let handles: Vec<_> = ids
        .iter()
        .map(|&id| sim.registry.get(id).unwrap())
        .collect();
    for (index, z) in [(1, 8), (3, 2)] {
        let pose = sim.spatial_pose_slot(handles[index]).unwrap();
        sim.commit_spatial_pose(
            handles[index],
            SpatialPose {
                layer: Layer::Air,
                z: SimFixed::from_int(z),
                ..pose
            },
        );
    }
    let shot = compiled.symbols.template("Shot").unwrap();
    let projectile = sim
        .launch_projectile(handles[0], handles[1], shot, 1 << 32)
        .unwrap();
    for _ in 0..15 {
        sim.step(&[]).unwrap();
        if !sim.is_alive_slot(projectile) {
            break;
        }
    }
    assert!(!sim.is_alive_slot(projectile));
    assert_eq!(
        sim.health(ids[1]),
        Some((200, 200)),
        "original elevated target is far from collision"
    );
    assert_eq!(
        sim.health(ids[2]),
        Some((100, 100)),
        "ground wall is outside the air layer"
    );
    assert_eq!(
        sim.health(ids[3]),
        Some((100, 200)),
        "nearby air entity is hit at collision height"
    );
}
