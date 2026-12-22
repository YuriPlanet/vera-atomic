// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;
use engine_schema::compile_ini;
use std::sync::Arc;

const INI: &str = "[Warhead:Blast]\n[SearchArea:BlastArea]\nRadius=2\nShape=Cylinder\nLayer=Ground\nSurfaceId=0\nMaxTargets=256\nSampleFootprints=yes\n[ValueExpr:BlastDamage]\nExpr=Mul(100,Sub(1,Mul(0.5,Div(Distance(AreaCenter,Target),2))))\n[Effect:BlastLeaf]\nOp=Eff_DealDamage(Target,BlastDamage,Warhead=Blast)\n\
[Locomotor:Shell]\nMode=Ballistic\nSpeedPerTick=1.5625\n\
[Entity:Attacker]\n\
[Entity:Victim]\nVitality.MaxHP=200\n\
[Entity:Shot]\nLocomotor=Shell\nEvents=Impact,ProjectileTimeout\n\
[Event:Impact]\nEvent=OnReachTarget\nEffect=Eff_SearchArea(Self,BlastArea,BlastLeaf),Eff_DestroyEntity(Self)\n\
[Event:ProjectileTimeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n";

fn map(width: i32, height: i32) -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..height)
                .flat_map(|y| {
                    (0..width).map(move |x| {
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
        .unwrap(),
    )
}

fn center(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1_i64 << 31)),
    }
}

#[test]
fn impact_splash_uses_landing_cell_after_original_target_is_replaced() {
    let compiled = compile_ini("splash.ini", INI).unwrap();
    let attacker = compiled.symbols.template("Attacker").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let shot = compiled.symbols.template("Shot").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0
            };
            2
        ],
        map(4, 1),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: attacker,
            house: HouseId(0),
            position: center(0, 0),
        },
        Command::Spawn {
            template: victim,
            house: HouseId(1),
            position: center(2, 0),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let source = sim.registry.get(ids[0]).unwrap();
    let target = sim.registry.get(ids[1]).unwrap();
    sim.launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    sim.step(&[
        Command::Despawn { entity: ids[1] },
        Command::Spawn {
            template: victim,
            house: HouseId(1),
            position: center(2, 0),
        },
    ])
    .unwrap();
    let replacement = sim
        .entities()
        .find(|&id| sim.template(id) == Some(victim))
        .unwrap();
    assert_ne!(replacement, ids[1]);
    let replacement_slot = sim.registry.get(replacement).unwrap();
    assert_eq!(replacement_slot.slot, target.slot);
    assert_ne!(replacement_slot.generation, target.generation);
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(replacement), Some((100, 200)));
}

#[test]
fn area_damage_hits_a_unit_with_two_leases_once() {
    let ini = "[Counter:Fire]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Locomotor:Track]\nMode=Ground\nSpeedPerTick=0.5\n\
[Entity:Controller]\nCounters=Fire\nEvents=Pulse\n\
[Entity:Runner]\nLocomotor=Track\nVitality.MaxHP=200\n\
[SearchArea:BlastArea]\nRadius=8\nLayer=Ground\nSurfaceId=0\nIndexTag=Runner\nSampleFootprints=yes\n\
[Effect:BlastLeaf]\nOp=Eff_DealDamage(Target,40)\n\
[Event:Pulse]\nEvent=OnCounterChanged(Fire)\nEffect=Eff_SearchArea(Self,BlastArea,BlastLeaf)\n";
    let compiled = compile_ini("area-reserved.ini", ini).unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let cells = (0..3)
        .flat_map(|y| {
            (0..7).map(move |x| {
                (
                    CellCoord { x, y },
                    TerrainCell {
                        blocked: (x, y) == (4, 1),
                        ..terrain
                    },
                )
            })
        })
        .collect();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: compiled.symbols.template("Controller").unwrap(),
            house: HouseId(0),
            position: center(0, 0),
        },
        Command::Spawn {
            template: compiled.symbols.template("Runner").unwrap(),
            house: HouseId(0),
            position: center(3, 1),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![ids[1]],
        target: CellCoord { x: 5, y: 1 },
        append: false,
    }])
    .unwrap();
    let runner = sim.registry.get(ids[1]).unwrap();
    let owned = (0..3)
        .flat_map(|y| (0..7).map(move |x| CellCoord { x, y }))
        .filter(|&cell| sim.movement.occupant(cell) == Some(runner))
        .count();
    assert_eq!(owned, 2, "the moving unit holds its anchor and reservation");
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(ids[0]),
        counter: compiled.symbols.counter("Fire").unwrap(),
        delta: 1,
    }])
    .unwrap();
    assert_eq!(sim.health(ids[1]), Some((160, 200)));
}

#[test]
fn area_damage_samples_nearest_footprint_cell_once() {
    let ini = "[Entity:Emitter]\nEvents=Pulse\n\
[Entity:Building]\nVitality.MaxHP=200\nFootprint=Rect(2,2)\n\
[SearchArea:Blast]\nRadius=2\nLayer=Ground\nSurfaceId=0\nSampleFootprints=yes\n\
[ValueExpr:Damage]\nExpr=Mul(100,Sub(1,Mul(0.5,Div(Distance(AreaCenter,Target),2))))\n\
[Effect:Hit]\nOp=Eff_DealDamage(Target,Damage)\n\
[Event:Pulse]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,Blast,Hit)\n";
    let compiled = compile_ini("area-footprint.ini", ini).unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(9, 6),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: compiled.symbols.template("Emitter").unwrap(),
            house: HouseId(0),
            position: center(7, 2),
        },
        Command::Spawn {
            template: compiled.symbols.template("Building").unwrap(),
            house: HouseId(0),
            position: center(4, 2),
        },
    ])
    .unwrap();
    let building = sim.entities().nth(1).unwrap();
    assert_eq!(sim.health(building), Some((150, 200)));
}

#[test]
fn derived_budget_rejects_entire_area_effect_and_destroy_bucket() {
    let ini = INI
        .replace("Radius=2\nShape=Cylinder", "Radius=16\nShape=Square")
        .replace(
            "Op=Eff_DealDamage(Target,BlastDamage,Warhead=Blast)",
            "Set=HitA,HitB",
        )
        + "[Effect:HitA]\nOp=Eff_DealDamage(Target,1,Warhead=Blast)\n[Effect:HitB]\nOp=Eff_DealDamage(Target,1,Warhead=Blast)\n";
    let compiled = compile_ini("splash.ini", &ini).unwrap();
    let attacker = compiled.symbols.template("Attacker").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let shot = compiled.symbols.template("Shot").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0
            };
            2
        ],
        map(20, 20),
    )
    .unwrap();
    let mut commands = vec![Command::Spawn {
        template: attacker,
        house: HouseId(0),
        position: center(19, 19),
    }];
    commands.extend((0..257).map(|i| Command::Spawn {
        template: victim,
        house: HouseId(1),
        position: center(i % 17, i / 17),
    }));
    sim.step(&commands).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let source = sim.registry.get(ids[0]).unwrap();
    let target = sim.registry.get(ids[1]).unwrap();
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let mut derived = MAX_FRAME_DERIVED_EVENTS - 1;
    let mut fused = false;
    for _ in 0..30 {
        sim.advance_vector_bodies::<false>(
            crate::vector_body::MotionPhase::Projectile,
            &mut derived,
            &mut fused,
            &mut 65_536,
            &mut false,
        );
        sim.settle_effects::<false>(&mut derived, &mut fused);
        if fused {
            break;
        }
    }
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::FrameEventLimit),
        "diagnostics={:?}, projectile_alive={}, first_health={:?}",
        sim.diagnostics(),
        sim.is_alive_slot(projectile),
        sim.health(ids[1])
    );
    assert!(
        ids[1..]
            .iter()
            .all(|&id| sim.health(id) == Some((200, 200)))
    );
    assert!(
        sim.is_alive_slot(projectile),
        "discarded bucket cannot partially destroy"
    );
    let projectile_id = sim.registry.id(projectile).unwrap();
    sim.step(&[]).unwrap();
    assert!(
        sim.is_alive_slot(projectile),
        "discarded arrival must not be replayed"
    );
    assert!(
        ids[1..]
            .iter()
            .all(|&id| sim.health(id) == Some((200, 200)))
    );
    sim.step(&[Command::Despawn {
        entity: projectile_id,
    }])
    .unwrap();
    assert!(!sim.is_alive_slot(projectile));
}

#[test]
fn impact_cell_and_neighboring_entities_receive_falloff_once() {
    let compiled = compile_ini("splash.ini", INI).unwrap();
    let attacker = compiled.symbols.template("Attacker").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let shot = compiled.symbols.template("Shot").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0
            };
            2
        ],
        map(7, 1),
    )
    .unwrap();
    let mut commands = vec![Command::Spawn {
        template: attacker,
        house: HouseId(0),
        position: center(0, 0),
    }];
    commands.extend((2..=5).map(|x| Command::Spawn {
        template: victim,
        house: HouseId(1),
        position: center(x, 0),
    }));
    sim.step(&commands).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let source = sim.registry.get(ids[0]).unwrap();
    let target = sim.registry.get(ids[1]).unwrap();
    sim.launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(
        ids[1..]
            .iter()
            .map(|&id| sim.health(id).unwrap().0)
            .collect::<Vec<_>>(),
        [100, 125, 150, 200]
    );
}

#[test]
fn square_splash_hits_diagonal_at_the_same_falloff_as_axial_boundary() {
    let ini = "[Warhead:Blast]\n[SearchArea:BlastArea]\nRadius=2\nShape=Square\nLayer=Ground\nSurfaceId=0\nMaxTargets=256\nSampleFootprints=yes\n[ValueExpr:BlastDamage]\nExpr=Mul(40,Sub(1,Mul(0.5,Div(Distance(AreaCenter,Target),2))))\n[Effect:BlastLeaf]\nOp=Eff_DealDamage(Target,BlastDamage,Warhead=Blast)\n\
[Entity:Emitter]\nEvents=Blast\n[Entity:Target]\nVitality.MaxHP=100\n\
[Event:Blast]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,BlastArea,BlastLeaf)\n";
    let compiled = compile_ini("square-splash.ini", ini).unwrap();
    let emitter = compiled.symbols.template("Emitter").unwrap();
    let target = compiled.symbols.template("Target").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(6, 6),
    )
    .unwrap();
    let spawn = |template, x, y| Command::Spawn {
        template,
        house: HouseId(0),
        position: center(x, y),
    };
    sim.step(&[
        spawn(emitter, 2, 2),
        spawn(target, 4, 4),
        spawn(target, 4, 2),
        spawn(target, 5, 2),
    ])
    .unwrap();
    let health: Vec<_> = sim
        .entities()
        .skip(1)
        .map(|id| sim.health(id).unwrap().0)
        .collect();
    assert_eq!(health, [80, 80, 100]);
}

#[test]
fn default_circle_uses_radial_falloff_and_excludes_square_corners() {
    let ini = "[Warhead:Blast]\n[SearchArea:BlastArea]\nRadius=2\nShape=Cylinder\nLayer=Ground\nSurfaceId=0\nMaxTargets=256\nSampleFootprints=yes\n[ValueExpr:BlastDamage]\nExpr=Mul(40,Sub(1,Mul(0.5,Div(Distance(AreaCenter,Target),2))))\n[Effect:BlastLeaf]\nOp=Eff_DealDamage(Target,BlastDamage,Warhead=Blast)\n\
[Entity:Emitter]\nEvents=Blast\n[Entity:Target]\nVitality.MaxHP=100\n\
[Event:Blast]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,BlastArea,BlastLeaf)\n";
    let compiled = compile_ini("circle-splash.ini", ini).unwrap();
    let emitter = compiled.symbols.template("Emitter").unwrap();
    let target = compiled.symbols.template("Target").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(6, 6),
    )
    .unwrap();
    let spawn = |template, x, y| Command::Spawn {
        template,
        house: HouseId(0),
        position: center(x, y),
    };
    sim.step(&[
        spawn(emitter, 2, 2),
        spawn(target, 4, 4),
        spawn(target, 4, 2),
        spawn(target, 3, 3),
    ])
    .unwrap();
    assert_eq!(
        sim.entities()
            .skip(1)
            .map(|id| sim.health(id).unwrap().0)
            .collect::<Vec<_>>(),
        [100, 80, 75]
    );
}

#[test]
fn scattered_ground_projectile_searches_from_its_actual_landing() {
    let ini = INI.replace("SpeedPerTick=1.5625", "SpeedPerTick=1.5625\nScatter=1");
    let compiled = compile_ini("ground-scatter.ini", &ini).unwrap();
    let attacker = compiled.symbols.template("Attacker").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let shot = compiled.symbols.template("Shot").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0
            };
            2
        ],
        map(12, 12),
    )
    .unwrap();
    let mut spawns = vec![Command::Spawn {
        template: attacker,
        house: HouseId(0),
        position: center(0, 0),
    }];
    for y in 3..=9 {
        for x in 3..=9 {
            spawns.push(Command::Spawn {
                template: victim,
                house: HouseId(1),
                position: center(x, y),
            });
        }
    }
    sim.step(&spawns).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let source = sim.registry.get(ids[0]).unwrap();
    sim.set_presentation_enabled(true);
    let projectile = sim
        .launch_projectile_at_cell(
            source,
            CellCoord { x: 6, y: 6 },
            shot,
            1_i64 << 32,
            HouseId(0),
            0,
        )
        .unwrap();
    let aim = sim
        .presentation_events()
        .iter()
        .find_map(|event| match event {
            PresentationEvent::ProjectileLaunched {
                target: None, aim, ..
            } => Some(*aim),
            _ => None,
        })
        .unwrap();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
        if !sim.is_alive_slot(projectile) {
            break;
        }
    }
    assert!(!sim.is_alive_slot(projectile));
    for &id in &ids[1..] {
        let position = sim.position(id).unwrap();
        let dx = i128::from(position.x.to_bits()) - i128::from(aim.x.to_bits());
        let dy = i128::from(position.y.to_bits()) - i128::from(aim.y.to_bits());
        let distance = ((dx * dx + dy * dy) as u128).isqrt() as i128;
        let amount = if distance <= (2_i128 << 32) {
            ((100_i128 * ((1_i128 << 32) - distance / 4)) >> 32) as i64
        } else {
            0
        };
        assert_eq!(sim.health(id), Some((200 - amount, 200)));
    }
}
