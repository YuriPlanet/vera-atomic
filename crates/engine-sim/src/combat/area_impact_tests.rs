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
fn area_search_uses_non_anchor_projectile_sweep_impact() {
    for shape in ["Cylinder", "Square"] {
        let ini = format!(
            "[Tag:Solid]\n[Warhead:Blast]\n[SearchArea:ImpactArea]\nRadius=1.25\nShape={shape}\nLayer=Ground\nMaxTargets=256\nSampleFootprints=yes\n[Effect:ImpactDamage]\nOp=Eff_DealDamage(Target,40,Warhead=Blast)\n[Locomotor:Shell]\nMode=Ballistic\nSpeedPerTick=1.5625\nBlockedByTags=Solid\n[Entity:Source]\n[Entity:Victim]\nVitality.MaxHP=100\n[Entity:Wall]\nCollider.Height=2\nFootprint=Rect(1,4)\nTags=Solid\n[Entity:Shot]\nLocomotor=Shell\nEvents=Impact\n[Event:Impact]\nEvent=OnReachTarget\nEffect=Eff_SearchArea(Self,ImpactArea,ImpactDamage),Eff_DestroyEntity(Self)\n"
        );
        let c = compile_ini("wall.ini", &ini).unwrap();
        let source = c.symbols.template("Source").unwrap();
        let victim = c.symbols.template("Victim").unwrap();
        let wall = c.symbols.template("Wall").unwrap();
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
        let spawn = |template, x, y| Command::Spawn {
            template,
            house: HouseId(0),
            position: position(x, y),
        };
        sim.step(&[
            spawn(source, 0, 3),
            spawn(victim, 6, 3),
            spawn(wall, 2, 0),
            spawn(victim, 1, 3),
            spawn(victim, 1, 0),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let source = sim.registry.get(ids[0]).unwrap();
        let target = sim.registry.get(ids[1]).unwrap();
        air(&mut sim, source, 1);
        air(&mut sim, target, 1);
        let shot = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        for _ in 0..10 {
            sim.step(&[]).unwrap();
            if !sim.is_alive_slot(shot) {
                break;
            }
        }
        assert!(!sim.is_alive_slot(shot));
        assert_eq!(
            sim.health(ids[3]),
            Some((60, 100)),
            "near actual impact, {shape}"
        );
        assert_eq!(
            sim.health(ids[4]),
            Some((100, 100)),
            "near wall anchor only, {shape}"
        );
    }
}
