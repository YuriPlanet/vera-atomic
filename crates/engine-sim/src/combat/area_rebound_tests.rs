// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{StaticMap, TerrainCell};
use engine_schema::compile_ini;
use std::sync::Arc;

fn position(x: i32, y: i32) -> Position {
    Position::at_cell_center(CellCoord { x, y })
}
fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..5)
                .flat_map(|y| {
                    (0..9).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}
fn air(sim: &mut Sim, id: SlotHandle, z: i32) {
    let old = sim.spatial_pose_slot(id).unwrap();
    sim.commit_spatial_pose(
        id,
        SpatialPose {
            layer: Layer::Air,
            z: SimFixed::from_int(z),
            ..old
        },
    );
}

#[test]
fn area_rebinding_inside_named_sets_centers_spheres_on_each_target() {
    let ini = "[Tag:Marked]\n[Warhead:Blast]\n[SearchArea:BlastArea]\nRadius=0.4\nShape=Sphere\nLayer=Air\nMaxTargets=256\n[Effect:BlastLeaf]\nOp=Eff_DealDamage(Target,10,Warhead=Blast)\n[SearchArea:Marks]\nRadius=8\nLayer=Air\nIndexTag=Marked\nMaxTargets=2\n[Locomotor:Shell]\nMode=Ballistic\nSpeedPerTick=1.5625\n[Entity:Source]\n[Entity:Target]\nVitality.MaxHP=100\n[Entity:MarkedVictim]\nVitality.MaxHP=100\nTags=Marked\n[Entity:Near]\nVitality.MaxHP=100\n[Entity:Shot]\nLocomotor=Shell\nEvents=Impact\n[Event:Impact]\nEvent=OnReachTarget\nEffect=Root,Eff_DestroyEntity(Self)\n[Effect:Root]\nSet=Search\n[Effect:Search]\nOp=Eff_SearchArea(Self,Marks,Children)\n[Effect:Children]\nSet=Damage\n[Effect:Damage]\nOp=Eff_SearchArea(Target,BlastArea,BlastLeaf)\n";
    let c = compile_ini("rebound.ini", ini).unwrap();
    let source = c.symbols.template("Source").unwrap();
    let target = c.symbols.template("Target").unwrap();
    let marked = c.symbols.template("MarkedVictim").unwrap();
    let near = c.symbols.template("Near").unwrap();
    let shot = c.symbols.template("Shot").unwrap();
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    let spawn = |template, x| Command::Spawn {
        template,
        house: HouseId(0),
        position: position(x, 0),
    };
    sim.step(&[
        spawn(source, 0),
        spawn(target, 1),
        spawn(marked, 4),
        spawn(marked, 6),
        spawn(near, 2),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let handles: Vec<_> = ids
        .iter()
        .map(|&id| sim.registry.get(id).unwrap())
        .collect();
    for &handle in &handles[2..] {
        air(&mut sim, handle, 0);
    }
    let near_pose = sim.spatial_pose_slot(handles[4]).unwrap();
    sim.commit_spatial_pose(
        handles[4],
        SpatialPose {
            position: position(1, 0),
            ..near_pose
        },
    );
    let projectile = sim
        .launch_projectile(handles[0], handles[1], shot, 1_i64 << 32)
        .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
        if !sim.is_alive_slot(projectile) {
            break;
        }
    }
    assert!(!sim.is_alive_slot(projectile));
    assert_eq!(sim.health(ids[2]), Some((90, 100)));
    assert_eq!(sim.health(ids[3]), Some((90, 100)));
    assert_eq!(
        sim.health(ids[4]),
        Some((100, 100)),
        "unmarked entity near impact is not damaged twice"
    );
}
