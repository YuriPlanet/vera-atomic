// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{StaticMap, TerrainCell};
use engine_schema::{TileResourceId, compile_ini};
use std::sync::Arc;

fn position(x: i32) -> Position {
    Position::at_cell_center(CellCoord { x, y: 0 })
}
fn map(cliff: Option<i32>) -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..8)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            height: if cliff == Some(x) { 3 } else { 0 },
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
fn set_air(sim: &mut Sim, entity: SlotHandle, z: i32) {
    let pose = sim.spatial_pose_slot(entity).unwrap();
    sim.commit_spatial_pose(
        entity,
        SpatialPose {
            layer: Layer::Air,
            z: SimFixed::from_int(z),
            ..pose
        },
    );
}

#[test]
fn natural_air_impact_requires_current_height_and_generation() {
    let ini = "[Locomotor:Shell]\nMode=Ballistic\nSpeed=1\n[Entity:Source]\nComponents=Transform\n[Entity:Target]\nComponents=Transform,Vitality\nVitality.MaxHP=100\n[Entity:Shot]\nComponents=Transform,Collider,EcaHost\nLocomotor=Shell\nEvents=Hit\n[Event:Hit]\nEvent=OnReachTarget\nEffect=Eff_DealDamage(Target,40),Eff_DestroyEntity(Self)\n";
    for (target_z_after_launch, landed, expected) in
        [(8, false, 60), (4, false, 100), (0, true, 100)]
    {
        let compiled = compile_ini("air-impact.ini", ini).unwrap();
        let source = compiled.symbols.template("Source").unwrap();
        let target = compiled.symbols.template("Target").unwrap();
        let shot = compiled.symbols.template("Shot").unwrap();
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map(None),
        )
        .unwrap();
        sim.step(&[
            Command::Spawn {
                template: source,
                house: HouseId(0),
                position: position(0),
            },
            Command::Spawn {
                template: target,
                house: HouseId(0),
                position: position(6),
            },
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let source = sim.registry.get(ids[0]).unwrap();
        let target = sim.registry.get(ids[1]).unwrap();
        set_air(&mut sim, target, 8);
        let projectile = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        if landed {
            let pose = sim.spatial_pose_slot(target).unwrap();
            sim.commit_spatial_pose(
                target,
                SpatialPose {
                    layer: Layer::Ground,
                    z: SimFixed::from_int(0),
                    ..pose
                },
            );
        } else {
            set_air(&mut sim, target, target_z_after_launch);
        }
        for _ in 0..20 {
            sim.step(&[]).unwrap();
            if !sim.is_alive_slot(projectile) {
                break;
            }
        }
        assert!(!sim.is_alive_slot(projectile));
        assert_eq!(sim.health(ids[1]), Some((expected, 100)));
    }
}

#[test]
fn entity_aimed_shot_hits_cliff_and_uses_actual_impact_for_planar_splash_and_cell() {
    for shape in ["Circle", "Square"] {
        let ini = format!(
            "[Counter:Cargo]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n[TileResource:Ore]\nCapacity=10\nInterval=100\nCells=Cell(2,0,10)\n[Warhead:Blast]\nCellSpread=0.75\nPercentAtMax=1\nSplashShape={shape}\n[Locomotor:Shell]\nMode=Ballistic\nSpeed=1\nBlockedByTerrain=yes\n[Entity:Source]\nComponents=Transform,Counters\nCounters=Cargo\n[Entity:Target]\nComponents=Transform,Vitality\nVitality.MaxHP=100\n[Entity:Victim]\nComponents=Transform,Vitality\nVitality.MaxHP=100\n[Entity:Shot]\nComponents=Transform,Collider,EcaHost\nLocomotor=Shell\nEvents=Hit\n[Event:Hit]\nEvent=OnReachTarget\nEffect=Eff_DealDamage(Target,40,Warhead=Blast),Eff_TransferTileCounter(Ore,Source,Cargo,1,1),Eff_DestroyEntity(Self)\n"
        );
        let compiled = compile_ini("cliff-impact.ini", &ini).unwrap();
        let source = compiled.symbols.template("Source").unwrap();
        let target = compiled.symbols.template("Target").unwrap();
        let victim = compiled.symbols.template("Victim").unwrap();
        let shot = compiled.symbols.template("Shot").unwrap();
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map(Some(2)),
        )
        .unwrap();
        sim.step(&[
            Command::Spawn {
                template: source,
                house: HouseId(0),
                position: position(0),
            },
            Command::Spawn {
                template: target,
                house: HouseId(0),
                position: position(6),
            },
            Command::Spawn {
                template: victim,
                house: HouseId(0),
                position: position(1),
            },
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let source = sim.registry.get(ids[0]).unwrap();
        let target = sim.registry.get(ids[1]).unwrap();
        set_air(&mut sim, source, 1);
        set_air(&mut sim, target, 1);
        let projectile = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        for _ in 0..10 {
            sim.step(&[]).unwrap();
            if !sim.is_alive_slot(projectile) {
                break;
            }
        }
        assert!(!sim.is_alive_slot(projectile));
        assert_eq!(sim.health(ids[1]), Some((100, 100)), "{shape}");
        assert_eq!(
            sim.health(ids[2]),
            Some((60, 100)),
            "impact must use x=2 instead of cell center"
        );
        assert_eq!(
            sim.tile_resource(CellCoord { x: 2, y: 0 }, TileResourceId(0)),
            Some(9),
            "impact cell is propagated"
        );
    }
}

fn two_collision_shots() -> (Sim, [SlotHandle; 2]) {
    let ini = "[Locomotor:Shell]\nMode=Ballistic\nSpeed=1\nBlockedByTerrain=yes\n[Entity:Source]\nComponents=Transform\n[Entity:Target]\nComponents=Transform,Vitality\nVitality.MaxHP=100\n[Entity:Shot]\nComponents=Transform,Collider,EcaHost\nLocomotor=Shell\n";
    let compiled = compile_ini("order.ini", ini).unwrap();
    let source = compiled.symbols.template("Source").unwrap();
    let target = compiled.symbols.template("Target").unwrap();
    let shot = compiled.symbols.template("Shot").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(None),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: source,
            house: HouseId(0),
            position: position(0),
        },
        Command::Spawn {
            template: target,
            house: HouseId(0),
            position: position(6),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let source = sim.registry.get(ids[0]).unwrap();
    let target = sim.registry.get(ids[1]).unwrap();
    set_air(&mut sim, source, 1);
    set_air(&mut sim, target, 1);
    let a = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let b = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    (sim, [a, b])
}

#[test]
fn first_sweep_collision_updates_spawn_target_cell() {
    let ini = "[Counter:Cargo]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[TileResource:Ore]\nCapacity=10\nInterval=100\nCells=Cell(1,0,10),Cell(6,0,10)\n\
[Locomotor:Shell]\nMode=Ballistic\nSpeed=1\nBlockedByTerrain=yes\n\
[Entity:Source]\nComponents=Transform,Counters\nCounters=Cargo\n\
[Entity:Shot]\nComponents=Transform,EcaHost\nLocomotor=Shell\nEvents=Spawn\n\
[Event:Spawn]\nEvent=OnSpawn\nEffect=Eff_TransferTileCounter(Ore,Source,Cargo,1,1)\n";
    let compiled = compile_ini("spawn-impact-cell.ini", ini).unwrap();
    let source_type = compiled.symbols.template("Source").unwrap();
    let shot = compiled.symbols.template("Shot").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(Some(1)),
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: source_type,
        house: HouseId(0),
        position: position(0),
    }])
    .unwrap();
    let source = sim.registry.get(sim.entities().next().unwrap()).unwrap();
    set_air(&mut sim, source, 1);
    sim.launch_projectile_at_cell(source, CellCoord { x: 6, y: 0 }, shot, 1 << 32, HouseId(0))
        .unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(
        sim.tile_resource(CellCoord { x: 1, y: 0 }, TileResourceId(0)),
        Some(9)
    );
    assert_eq!(
        sim.tile_resource(CellCoord { x: 6, y: 0 }, TileResourceId(0)),
        Some(10)
    );
}

#[test]
fn budget_priority_is_independent_of_dense_storage_order() {
    let (mut a, shots) = two_collision_shots();
    let (mut b, same_shots) = two_collision_shots();
    assert_eq!(shots, same_shots);
    let store = &mut b.entities.vector_bodies;
    store.slots.swap(0, 1);
    store.values.swap(0, 1);
    for (index, &slot) in store.slots.iter().enumerate() {
        store.sparse[slot as usize / 256].as_mut().unwrap()[slot as usize % 256] = index as u32;
    }
    assert_eq!(a.state_hash(), b.state_hash());
    for frame in 0..2 {
        a.frame = frame;
        b.frame = frame;
        for sim in [&mut a, &mut b] {
            let (mut derived, mut fused, mut exhausted) = (0, false, false);
            sim.advance_vector_bodies::<false>(
                crate::vector_body::MotionPhase::Projectile,
                &mut derived,
                &mut fused,
                &mut 2,
                &mut exhausted,
            );
            assert!(exhausted);
        }
        assert_eq!(a.state_hash(), b.state_hash());
        for shot in shots {
            assert_eq!(a.spatial_pose_slot(shot), b.spatial_pose_slot(shot));
        }
    }
    for shot in shots {
        assert!(a.position_slot(shot).unwrap().x > position(0).x);
    }
}
