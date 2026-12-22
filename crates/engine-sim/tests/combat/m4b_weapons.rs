// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{AbilityTarget, Command, HouseId, HouseSetup, Layer, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn map(heights: &[(i32, i32, i16)]) -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
                        let height = heights
                            .iter()
                            .find(|&&(hx, hy, _)| hx == x && hy == y)
                            .map_or(0, |&(_, _, h)| h);
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height,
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

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn houses() -> Vec<HouseSetup> {
    vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 1,
            alliance: 1,
        },
    ]
}

#[test]
fn ground_mode_moves_and_flight_spawns_in_air() {
    for mode in ["Ground"] {
        let input = format!(
            "[Locomotor:Motor]\nMode={mode}\nSpeedPerTick=0.5\n[Entity:Unit]\nLocomotor=Motor\n"
        );
        let compiled = compile_ini("ground.ini", &input).unwrap();
        let mut sim = Sim::try_new_on_map(compiled.rules, houses(), map(&[])).unwrap();
        sim.step(&[Command::Spawn {
            template: compiled.symbols.template("Unit").unwrap(),
            house: HouseId(0),
            position: position(1, 1),
        }])
        .unwrap();
        let entity = sim.entities().next().unwrap();
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: CellCoord { x: 3, y: 1 },
            append: false,
        }])
        .unwrap();
        assert_eq!(sim.position(entity).unwrap().x.to_bits(), 2_i64 << 32);
        for _ in 0..8 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.position(entity), Some(position(3, 1)));

        let input = format!("[Locomotor:Motor]\nMode={mode}\n[Entity:Unit]\nLocomotor=Motor\n");
        let compiled = compile_ini("ground-default.ini", &input).unwrap();
        assert_eq!(
            compiled.rules.locomotors[0].speed_per_tick,
            Some(1_i64 << 32)
        );
        assert!(Sim::try_new(compiled.rules.clone(), 1).is_err());
        let blocked = Arc::new(
            StaticMap::from_cells(
                (0..5)
                    .map(|x| {
                        (
                            CellCoord { x, y: 0 },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: x == 2,
                                edges: 15,
                            },
                        )
                    })
                    .collect(),
            )
            .unwrap(),
        );
        let mut blocked_sim = Sim::try_new_on_map(compiled.rules, houses(), blocked).unwrap();
        blocked_sim
            .step(&[Command::Spawn {
                template: compiled.symbols.template("Unit").unwrap(),
                house: HouseId(0),
                position: position(1, 0),
            }])
            .unwrap();
        let unit = blocked_sim.entities().next().unwrap();
        blocked_sim
            .step(&[Command::Move {
                house: HouseId(0),
                entities: vec![unit],
                target: CellCoord { x: 3, y: 0 },
                append: false,
            }])
            .unwrap();
        for _ in 0..20 {
            blocked_sim.step(&[]).unwrap();
        }
        assert_eq!(blocked_sim.position(unit), Some(position(1, 0)));
    }
    let flight = compile_ini(
        "flight.ini",
        "[Locomotor:F]\nMode=Flight\nSpeedPerTick=1.5625\n[Entity:Plane]\nLocomotor=F\n",
    )
    .unwrap();
    let template = flight.symbols.template("Plane").unwrap();
    let mut sim = Sim::try_new_on_map(flight.rules, houses(), map(&[])).unwrap();
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: position(1, 1),
    }])
    .unwrap();
    let plane = sim.entities().next().unwrap();
    assert_eq!(sim.spatial_pose(plane).unwrap().layer, Layer::Air);
}

const GUN: &str = "[ElevationModel]\nDamageByDelta=Delta(1,1.5),Delta(-1,0.5)\nRangeByDelta=Delta(1,2),Delta(-1,0.5)\n\
[Counter:Fired]\nScope=Entity\nMin=0\nInitial=0\nMax=100\n\
[Entity:Shooter]\nVitality.MaxHP=100\nAbilities=Shot\nCounters=Fired\nEvents=Fired\n\
[Entity:Victim]\nVitality.MaxHP=100\n\
[SearchArea:Aim]\nRadius=2\n\
[Ability:Shot]\nSearchArea=Aim\nBurst=3\nBurstDelay=2\nTriggerMode=Auto\nCooldown=5\nEffects=Eff_DealDamage(Target,10)\n\
[Event:Fired]\nEvent=OnFire\nEffect=Eff_AddCounter(Self,Fired,1)\n";

#[test]
fn burst_delays_fire_events_and_elevation_range_are_deterministic() {
    let compiled = compile_ini("height-burst.ini", GUN).unwrap();
    let symbols = compiled.symbols;
    let mut sim = Sim::try_new_on_map(compiled.rules, houses(), map(&[(1, 1, 1)])).unwrap();
    sim.step(&[
        Command::Spawn {
            template: symbols.template("Shooter").unwrap(),
            house: HouseId(0),
            position: position(1, 1),
        },
        Command::Spawn {
            template: symbols.template("Victim").unwrap(),
            house: HouseId(1),
            position: position(4, 1),
        },
    ])
    .unwrap();
    let shooter = sim
        .entities()
        .find(|&entity| sim.owner(entity) == Some(HouseId(0)))
        .unwrap();
    let victim = sim
        .entities()
        .find(|&entity| sim.owner(entity) == Some(HouseId(1)))
        .unwrap();
    let fired = symbols.counter("Fired").unwrap();
    assert_eq!(sim.health(victim), Some((85, 100)));
    assert_eq!(sim.counter(ScopeTarget::Entity(shooter), fired), Some(1));
    for expected in [85, 70, 70, 55] {
        sim.step(&[]).unwrap();
        assert_eq!(sim.health(victim).unwrap().0, expected);
    }
    assert_eq!(sim.counter(ScopeTarget::Entity(shooter), fired), Some(3));
    for _ in 0..4 {
        sim.step(&[]).unwrap();
        assert_eq!(sim.health(victim), Some((55, 100)));
    }
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(victim), Some((40, 100)));
}

#[test]
fn low_ground_range_boundary_and_negative_world_height() {
    let input = GUN.replace("Burst=3\nBurstDelay=2\n", "");
    let compiled = compile_ini("height-negative.ini", &input).unwrap();
    let symbols = compiled.symbols;
    let mut sim = Sim::try_new_on_map(compiled.rules, houses(), map(&[(1, 1, -1)])).unwrap();
    sim.step(&[
        Command::Spawn {
            template: symbols.template("Shooter").unwrap(),
            house: HouseId(0),
            position: position(1, 1),
        },
        Command::Spawn {
            template: symbols.template("Victim").unwrap(),
            house: HouseId(1),
            position: position(2, 1),
        },
    ])
    .unwrap();
    let victim = sim
        .entities()
        .find(|&entity| sim.owner(entity) == Some(HouseId(1)))
        .unwrap();
    assert_eq!(sim.health(victim), Some((95, 100)));
}

#[test]
fn destroying_shooter_discards_burst_before_its_slot_is_reused() {
    let compiled = compile_ini("burst-reuse.ini", GUN).unwrap();
    let symbols = compiled.symbols;
    let mut sim = Sim::try_new_on_map(compiled.rules, houses(), map(&[])).unwrap();
    let spawn = || Command::Spawn {
        template: symbols.template("Shooter").unwrap(),
        house: HouseId(0),
        position: position(1, 1),
    };
    sim.step(&[
        spawn(),
        Command::Spawn {
            template: symbols.template("Victim").unwrap(),
            house: HouseId(1),
            position: position(2, 1),
        },
    ])
    .unwrap();
    let old_shooter = sim
        .entities()
        .find(|&entity| sim.owner(entity) == Some(HouseId(0)))
        .unwrap();
    let victim = sim
        .entities()
        .find(|&entity| sim.owner(entity) == Some(HouseId(1)))
        .unwrap();
    assert_eq!(sim.health(victim), Some((90, 100)));
    sim.step(&[
        Command::Despawn {
            entity: old_shooter,
        },
        spawn(),
    ])
    .unwrap();
    let new_shooter = sim
        .entities()
        .find(|&entity| sim.owner(entity) == Some(HouseId(0)))
        .unwrap();
    assert_ne!(old_shooter, new_shooter);
    assert_eq!(sim.health(victim), Some((80, 100)));
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(new_shooter),
            symbols.counter("Fired").unwrap()
        ),
        Some(1)
    );
}

#[test]
fn burst_reacquires_when_original_target_moves_out_of_range() {
    let input = GUN.replace(
        "[Entity:Victim]\nVitality.MaxHP=100",
        "[Locomotor:Motor]\nMode=Ground\nSpeedPerTick=1\n[Entity:Victim]\nVitality.MaxHP=100\nLocomotor=Motor",
    );
    let compiled = compile_ini("burst-reacquire.ini", &input).unwrap();
    let symbols = compiled.symbols;
    let mut sim = Sim::try_new_on_map(compiled.rules, houses(), map(&[])).unwrap();
    sim.step(&[
        Command::Spawn {
            template: symbols.template("Shooter").unwrap(),
            house: HouseId(0),
            position: position(1, 1),
        },
        Command::Spawn {
            template: symbols.template("Victim").unwrap(),
            house: HouseId(1),
            position: position(2, 1),
        },
        Command::Spawn {
            template: symbols.template("Victim").unwrap(),
            house: HouseId(1),
            position: position(1, 3),
        },
    ])
    .unwrap();
    let victims = sim
        .entities()
        .filter(|&entity| sim.owner(entity) == Some(HouseId(1)))
        .collect::<Vec<_>>();
    assert_eq!(sim.health(victims[0]), Some((90, 100)));
    sim.step(&[Command::Move {
        house: HouseId(1),
        entities: vec![victims[0]],
        target: CellCoord { x: 6, y: 1 },
        append: false,
    }])
    .unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(victims[0]), Some((90, 100)));
    assert_eq!(sim.health(victims[1]), Some((90, 100)));
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(victims[1]), Some((80, 100)));
}

#[test]
fn burst_rechecks_alliances_and_preserves_explicit_ally_filter() {
    let compiled = compile_ini("burst-alliance.ini", GUN).unwrap();
    let symbols = compiled.symbols;
    let mut setup = houses();
    setup.push(HouseSetup {
        side: 2,
        alliance: 2,
    });
    let mut sim = Sim::try_new_on_map(compiled.rules, setup, map(&[])).unwrap();
    sim.step(&[
        Command::Spawn {
            template: symbols.template("Shooter").unwrap(),
            house: HouseId(0),
            position: position(1, 1),
        },
        Command::Spawn {
            template: symbols.template("Victim").unwrap(),
            house: HouseId(1),
            position: position(2, 1),
        },
        Command::Spawn {
            template: symbols.template("Victim").unwrap(),
            house: HouseId(2),
            position: position(1, 3),
        },
    ])
    .unwrap();
    let first = sim
        .entities()
        .find(|&entity| sim.owner(entity) == Some(HouseId(1)))
        .unwrap();
    let second = sim
        .entities()
        .find(|&entity| sim.owner(entity) == Some(HouseId(2)))
        .unwrap();
    assert_eq!(sim.health(first), Some((90, 100)));
    sim.step(&[Command::SetAlliance {
        house: HouseId(1),
        alliance: 0,
    }])
    .unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(first), Some((90, 100)));
    assert_eq!(sim.health(second), Some((90, 100)));

    let friendly_input = GUN.replace(
        "[SearchArea:Aim]\nRadius=",
        "[SearchArea:Aim]\nTargetFilter=Allies\nRadius=",
    ) + "\n[Filter:Allies]\nAllowRelation=Ally\n";
    let compiled = compile_ini("burst-ally-filter.ini", &friendly_input).unwrap();
    let symbols = compiled.symbols;
    let mut setup = houses();
    setup[1].alliance = 0;
    let mut sim = Sim::try_new_on_map(compiled.rules, setup, map(&[])).unwrap();
    sim.step(&[
        Command::Spawn {
            template: symbols.template("Shooter").unwrap(),
            house: HouseId(0),
            position: position(1, 1),
        },
        Command::Spawn {
            template: symbols.template("Victim").unwrap(),
            house: HouseId(1),
            position: position(2, 1),
        },
    ])
    .unwrap();
    let ally = sim
        .entities()
        .find(|&entity| sim.owner(entity) == Some(HouseId(1)))
        .unwrap();
    assert_eq!(sim.health(ally), Some((90, 100)));
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(ally), Some((80, 100)));
}

#[test]
fn burst_reacquires_when_target_no_longer_passes_the_slot_condition() {
    let input = GUN
        .replace(
            "[Entity:Victim]\nVitality.MaxHP=100",
            "[Entity:Victim]\nVitality.MaxHP=100\nTags=Eligible\nCounters=Switch\nEvents=Change",
        )
        .replace(
            "[Ability:Shot]\nSearchArea=Aim\nBurst=3",
            "[Ability:Shot]\nSearchArea=Aim\nSelectCondition=Cond_HasTag(Target,Eligible)\nBurst=3",
        )
        + "\n[Tag:Eligible]\n[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n[Event:Change]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_SetTag(Self,Eligible,false)\n";
    let compiled = compile_ini("burst-condition.ini", &input).unwrap();
    let symbols = compiled.symbols;
    let mut sim = Sim::try_new_on_map(compiled.rules, houses(), map(&[])).unwrap();
    sim.step(&[
        Command::Spawn {
            template: symbols.template("Shooter").unwrap(),
            house: HouseId(0),
            position: position(1, 1),
        },
        Command::Spawn {
            template: symbols.template("Victim").unwrap(),
            house: HouseId(1),
            position: position(2, 1),
        },
        Command::Spawn {
            template: symbols.template("Victim").unwrap(),
            house: HouseId(1),
            position: position(1, 3),
        },
    ])
    .unwrap();
    let victims = sim
        .entities()
        .filter(|&entity| sim.owner(entity) == Some(HouseId(1)))
        .collect::<Vec<_>>();
    assert_eq!(sim.health(victims[0]), Some((90, 100)));
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(victims[0]),
        counter: symbols.counter("Switch").unwrap(),
        delta: 1,
    }])
    .unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(victims[0]), Some((90, 100)));
    assert_eq!(sim.health(victims[1]), Some((90, 100)));
}

#[test]
fn range_modifier_and_elevation_are_multiplied_before_the_range_cap() {
    let input = "[ElevationModel]\nRangeByDelta=Delta(-1,0.5)\n\
[Entity:Shooter]\nAbilities=Shot\nEvents=Boost\n\
[Entity:Victim]\nVitality.MaxHP=100\n\
[Event:Boost]\nEvent=OnSpawn\nEffect=Eff_SetModifier(Self,Self,Range,2)\n\
[SearchArea:Aim]\nRadius=64\n\
[Ability:Shot]\nSearchArea=Aim\nTriggerMode=Auto\nCooldown=5\nEffects=Eff_DealDamage(Target,10)\n";
    for force in [false, true] {
        let compiled = compile_ini("height-range-cap.ini", input).unwrap();
        let symbols = compiled.symbols;
        let map = Arc::new(
            StaticMap::from_cells(
                (0..64)
                    .map(|x| {
                        (
                            CellCoord { x, y: 0 },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: i16::from(x == 49),
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                    .collect(),
            )
            .unwrap(),
        );
        let mut setup = houses();
        if force {
            setup[1].alliance = 0;
        }
        let mut sim = Sim::try_new_on_map(compiled.rules, setup, map).unwrap();
        sim.step(&[
            Command::Spawn {
                template: symbols.template("Shooter").unwrap(),
                house: HouseId(0),
                position: position(0, 0),
            },
            Command::Spawn {
                template: symbols.template("Victim").unwrap(),
                house: HouseId(1),
                position: position(49, 0),
            },
        ])
        .unwrap();
        let shooter = sim
            .entities()
            .find(|&entity| sim.owner(entity) == Some(HouseId(0)))
            .unwrap();
        let victim = sim
            .entities()
            .find(|&entity| sim.owner(entity) == Some(HouseId(1)))
            .unwrap();
        if force {
            assert_eq!(sim.health(victim), Some((100, 100)));
            sim.step(&[Command::ForceAttack {
                house: HouseId(0),
                entities: vec![shooter],
                target: AbilityTarget::Entity(victim),
            }])
            .unwrap();
        }
        assert_eq!(sim.health(victim), Some((90, 100)));
    }
}

#[test]
fn projectile_splash_uses_launch_height_for_each_surviving_victim() {
    let input = "[ElevationModel]\nDamageByDelta=Delta(1,1.5)\n\
[Entity:Shooter]\nAbilities=Shot\n\
[Entity:Victim]\nVitality.MaxHP=100\n\
[Entity:Bolt]\nLocomotor=Shell\nEvents=Impact,ProjectileTimeout\n\
[Locomotor:Shell]\nMode=Ballistic\nSpeedPerTick=1.5625\n\
[SearchArea:Aim]\nRadius=4\n\
[Ability:Shot]\nSearchArea=Aim\nTriggerMode=Auto\nCooldown=20\nEffects=Eff_SpawnEntity(Bolt)\n\
[Event:Impact]\nEvent=OnReachTarget\nEffect=Eff_SearchArea(Self,BlastArea,BlastHit),Eff_DestroyEntity(Self)\n\
[Event:ProjectileTimeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n\
[Warhead:Blast]\n\
[SearchArea:BlastArea]\nRadius=2\nMaxTargets=256\n\
[Effect:BlastHit]\nOp=Eff_DealDamage(Target,10,Warhead=Blast)\n";
    let compiled = compile_ini("height-projectile.ini", input).unwrap();
    let symbols = compiled.symbols;
    let mut sim =
        Sim::try_new_on_map(compiled.rules, houses(), map(&[(1, 1, 1), (3, 2, 1)])).unwrap();
    sim.step(&[
        Command::Spawn {
            template: symbols.template("Shooter").unwrap(),
            house: HouseId(0),
            position: position(1, 1),
        },
        Command::Spawn {
            template: symbols.template("Victim").unwrap(),
            house: HouseId(1),
            position: position(3, 1),
        },
        Command::Spawn {
            template: symbols.template("Victim").unwrap(),
            house: HouseId(1),
            position: position(3, 2),
        },
    ])
    .unwrap();
    let shooter = sim
        .entities()
        .find(|&entity| {
            sim.owner(entity) == Some(HouseId(0))
                && sim.template(entity) == symbols.template("Shooter")
        })
        .unwrap();
    let victims = sim
        .entities()
        .filter(|&entity| sim.template(entity) == symbols.template("Victim"))
        .collect::<Vec<_>>();
    sim.step(&[Command::Despawn { entity: shooter }]).unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(victims[0]), Some((85, 100)));
    assert_eq!(sim.health(victims[1]), Some((90, 100)));
}
