// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;
use engine_schema::compile_ini;

const INI: &str = "[Warhead:Blast]\nCellSpread=2\nPercentAtMax=0.5\n\
[Locomotor:Shell]\nMode=Ballistic\nSpeed=1\n\
[Entity:Attacker]\nComponents=Transform\n\
[Entity:Victim]\nComponents=Transform,Vitality\nVitality.MaxHP=200\n\
[Entity:Shot]\nComponents=Transform,EcaHost\nLocomotor=Shell\nEvents=Impact,ProjectileTimeout\n\
[Event:Impact]\nEvent=OnReachTarget\nEffect=Eff_DealDamage(Self,100,Warhead=Blast),Eff_DestroyEntity(Self)\n\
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
fn empty_ground_hitscan_and_projectile_share_bounded_splash() {
    let ini = format!(
        "{INI}\n[Ability:Ground]\nTriggerMode=Active\nEffects=Eff_DealDamage(Target,100,Warhead=Blast)\n[Ability:GroundProjectile]\nTriggerMode=Auto\nCooldown=1\nEffects=Eff_SpawnEntity(Shot)\n"
    );
    let compiled = compile_ini("ground-splash.ini", &ini).unwrap();
    let attacker = compiled.symbols.template("Attacker").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let shot = compiled.symbols.template("Shot").unwrap();
    let ability = compiled.symbols.ability("Ground").unwrap();
    let projectile_ability = compiled.symbols.ability("GroundProjectile").unwrap();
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
    sim.step(&[
        Command::Spawn {
            template: attacker,
            house: HouseId(0),
            position: center(0, 0),
        },
        Command::Spawn {
            template: victim,
            house: HouseId(1),
            position: center(4, 0),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let source = sim.registry.get(ids[0]).unwrap();
    let target = ids[1];
    let cell = CellCoord { x: 3, y: 0 };
    let blast = WarheadId(0);
    assert_eq!(
        sim.ground_damage_contacts(center(3, 0), 100, None, &mut 0)
            .unwrap()
            .into_iter()
            .count(),
        0
    );
    assert!(
        sim.ground_damage_contacts(center(3, 0), 100, Some(blast), &mut 0)
            .is_err()
    );
    let mut derived = 0;
    let mut fused = false;
    assert!(sim.dispatch_ground_weapon(
        source,
        cell,
        ability,
        1_i64 << 32,
        &mut derived,
        &mut fused
    ));
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(target), Some((125, 200)));

    sim.set_presentation_enabled(true);
    assert!(sim.dispatch_ground_weapon(
        source,
        cell,
        projectile_ability,
        1_i64 << 32,
        &mut derived,
        &mut fused
    ));
    let projectile = sim
        .entities()
        .find(|&id| sim.template(id) == Some(shot))
        .and_then(|id| sim.registry.get(id))
        .unwrap();
    assert!(sim.is_ground_projectile(projectile));
    assert!(sim.presentation_events().iter().any(|event| matches!(event, PresentationEvent::ProjectileLaunched { target: None, aim, .. } if *aim == center(3, 0))));
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive_slot(projectile));
    assert_eq!(sim.health(target), Some((50, 200)));
}

#[test]
fn scattered_ground_projectile_splashes_at_scattered_cell_center() {
    let ini = INI.replace("Speed=1", "Speed=1\nScatter=1");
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
    let snapped = Position::at_cell_center(aim.cell_floor());
    assert_ne!(aim, snapped);
    let expected: Vec<_> = sim
        .ground_damage_contacts(snapped, 100, Some(WarheadId(0)), &mut 100_000)
        .unwrap()
        .into_iter()
        .collect();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
        if !sim.is_alive_slot(projectile) {
            break;
        }
    }
    assert!(!sim.is_alive_slot(projectile));
    for &id in &ids[1..] {
        let handle = sim.registry.get(id).unwrap();
        let amount = expected
            .iter()
            .find(|(entity, _)| *entity == handle)
            .map_or(0, |(_, amount)| *amount);
        assert_eq!(sim.health(id), Some((200 - amount, 200)));
    }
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
    let ini = "[Warhead:Blast]\nCellSpread=2\nPercentAtMax=0.5\nSplashShape=Square\n\
[Entity:Emitter]\nEvents=Blast\n[Entity:Target]\nVitality.MaxHP=100\n\
[Event:Blast]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,40,Warhead=Blast)\n";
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
    let ini = "[Warhead:Blast]\nCellSpread=2\nPercentAtMax=0.5\n\
[Entity:Emitter]\nEvents=Blast\n[Entity:Target]\nVitality.MaxHP=100\n\
[Event:Blast]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,40,Warhead=Blast)\n";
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
fn positive_spread_is_rejected_without_map() {
    let compiled = compile_ini("splash.ini", INI).unwrap();
    let event = compiled
        .symbols
        .iter()
        .find(|symbol| symbol.name == "Impact")
        .unwrap()
        .id;
    let error = match Sim::try_new(compiled.rules, 2) {
        Ok(_) => panic!("splash needs a map"),
        Err(error) => error,
    };
    assert!(
        error
            .unsupported_operations
            .contains(&RuntimeUnsupported::Event(EventId(event)))
    );
}

#[test]
fn repeated_splash_uses_chunk_budget_and_low_budget_fails_without_contacts() {
    let repeated = std::iter::repeat_n("Eff_DealDamage(Self,1,Warhead=Blast)", 61)
        .collect::<Vec<_>>()
        .join(",");
    let ini = format!(
        "[Tag:Marked]\n[Warhead:Blast]\nCellSpread=16\n[Entity:Heavy]\nEvents=HeavyEvent\n[Entity:Small]\nEvents=SmallEvent\n[Event:HeavyEvent]\nEvent=OnSpawn\nEffect={repeated},Eff_SetTag(Self,Marked,true)\n[Event:SmallEvent]\nEvent=OnSpawn\nEffect=Eff_DealDamage(Self,1,Warhead=Blast),Eff_SetTag(Self,Marked,true)\n"
    );
    let compiled = compile_ini("work-budget.ini", &ini).unwrap();
    let heavy = compiled.symbols.template("Heavy").unwrap();
    let small = compiled.symbols.template("Small").unwrap();
    let marked = compiled.symbols.tag("Marked").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(35, 33),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: heavy,
            house: HouseId(0),
            position: center(16, 16),
        },
        Command::Spawn {
            template: small,
            house: HouseId(0),
            position: center(17, 16),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert!(
        ids.iter()
            .all(|&id| sim.has_tag(ScopeTarget::Entity(id), marked))
    );
    assert!(sim.diagnostics().is_empty());
    let blast = WarheadId(
        compiled
            .symbols
            .iter()
            .find(|symbol| symbol.name == "Blast")
            .unwrap()
            .id,
    );
    assert!(sim.splash_contacts(center(16, 16), blast, &mut 1).is_err());
    sim.step(&[Command::Spawn {
        template: small,
        house: HouseId(0),
        position: center(18, 16),
    }])
    .unwrap();
    let fresh = sim.entities().last().unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(fresh), marked));
    assert!(sim.diagnostics().is_empty());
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
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(replacement), Some((100, 200)));
}

#[test]
fn footprint_splash_uses_nearest_cell_and_commits_one_hit() {
    let ini = "[Warhead:Blast]\nCellSpread=2\nPercentAtMax=0.5\n\
[Entity:Source]\nComponents=Transform\n\
[Entity:Building]\nComponents=Transform,Vitality\nVitality.MaxHP=200\nFootprint=Rect(2,2)\n\
[Ability:Ground]\nTriggerMode=Active\nEffects=Eff_DealDamage(Target,100,Warhead=Blast)\n";
    let compiled = compile_ini("footprint-splash.ini", ini).unwrap();
    let source = compiled.symbols.template("Source").unwrap();
    let building = compiled.symbols.template("Building").unwrap();
    let ability = compiled.symbols.ability("Ground").unwrap();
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
            template: source,
            house: HouseId(0),
            position: center(0, 0),
        },
        Command::Spawn {
            template: building,
            house: HouseId(0),
            position: center(4, 2),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let target = sim.registry.get(ids[1]).unwrap();
    let contacts = |sim: &Sim, at| {
        let mut budget = MAX_FRAME_SPLASH_WORK;
        sim.ground_damage_contacts(at, 100, Some(WarheadId(0)), &mut budget)
            .unwrap()
            .into_iter()
            .filter(|&(entity, _)| entity == target)
            .collect::<Vec<_>>()
    };
    // The anchor is three cells from the blast; its nearest occupied cell
    // is two cells away, exactly on the positive falloff boundary.
    assert_eq!(contacts(&sim, center(7, 2)), vec![(target, 50)]);
    assert_eq!(contacts(&sim, center(5, 2)), vec![(target, 100)]);
    assert!(
        sim.ground_damage_contacts(center(7, 2), 100, Some(WarheadId(0)), &mut 1)
            .is_err()
    );
    let mut derived = 0;
    let mut fused = false;
    assert!(sim.dispatch_ground_weapon(
        sim.registry.get(ids[0]).unwrap(),
        CellCoord { x: 7, y: 2 },
        ability,
        1_i64 << 32,
        &mut derived,
        &mut fused
    ));
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(ids[1]), Some((150, 200)));
}

#[test]
fn moving_entity_with_two_reserved_cells_is_counted_once() {
    let ini = format!(
        "{INI}[Locomotor:Track]\nMode=GroundTrack\nSpeed=0.5\n[Entity:Runner]\nComponents=Transform,Vitality,CommandQueue\nVitality.MaxHP=200\nLocomotor=Track\n"
    );
    let compiled = compile_ini("splash.ini", &ini).unwrap();
    let runner = compiled.symbols.template("Runner").unwrap();
    let warhead = engine_schema::WarheadId(
        compiled
            .symbols
            .iter()
            .find(|symbol| symbol.name == "Blast")
            .unwrap()
            .id,
    );
    let terrain = TerrainCell {
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let blocked = TerrainCell {
        blocked: true,
        ..terrain
    };
    let detour = Arc::new(
        StaticMap::from_cells(
            (0..3)
                .flat_map(|y| {
                    (0..7).map(move |x| {
                        (
                            CellCoord { x, y },
                            if (x, y) == (4, 1) { blocked } else { terrain },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        detour,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: runner,
        house: HouseId(0),
        position: center(3, 1),
    }])
    .unwrap();
    let id = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target: CellCoord { x: 5, y: 1 },
        append: false,
    }])
    .unwrap();
    let handle = sim.registry.get(id).unwrap();
    assert_eq!(
        sim.movement.occupant(CellCoord { x: 3, y: 1 }),
        Some(handle)
    );
    let owned = (0..3)
        .flat_map(|y| (0..7).map(move |x| CellCoord { x, y }))
        .filter(|&cell| sim.movement.occupant(cell) == Some(handle))
        .count();
    assert_eq!(owned, 2, "detour holds anchor and next-cell reservation");
    let mut work = MAX_FRAME_SPLASH_WORK;
    let contacts = sim
        .splash_contacts(center(3, 1), warhead, &mut work)
        .unwrap();
    assert_eq!(contacts.iter().filter(|entry| entry.0 == handle).count(), 1);
}

#[test]
fn derived_budget_rejects_all_damage_and_destroy_in_a_large_splash_bucket() {
    let ini = INI.replace("CellSpread=2", "CellSpread=16\nSplashShape=Square");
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
    for _ in 0..30 {
        if !sim.diagnostics().is_empty() {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::EventLimit)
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
