// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    Command, DiagnosticKind, HouseId, HouseSetup, MAX_DERIVED_EVENTS, Position, ScopeTarget, Sim,
};
use std::sync::Arc;

const INPUT: &str = "[Tag:Target]\n[Warhead:Blast]\n[SearchArea:BlastArea]\nRadius=2\nMaxTargets=256\nIndexTag=Target\n[ValueExpr:BlastDamage]\nExpr=Mul(20,Sub(1,Mul(0.5,Div(Distance(AreaCenter,Target),2))))\n[Effect:BlastHit]\nOp=Eff_DealDamage(Target,BlastDamage,Warhead=Blast)\n\
[Entity:Shooter]\nWeapons.Slots=Gun\n\
[Entity:Victim]\nVitality.MaxHP=100\nTags=Target\n\
[SearchArea:Acquisition]\nRadius=8\n[WeaponSlot:Gun]\nAbility=Fire\nSearchArea=Acquisition\nTargetFilter=Enemy\n\
[Filter:Enemy]\nAllowRelation=Enemy\nRequireTags=Target\n\
[Ability:Fire]\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_SearchArea(Target,BlastArea,BlastHit)\n";
fn position(x: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits(1_i64 << 31),
    }
}
fn map() -> Arc<StaticMap> {
    map_width(8)
}
fn map_width(width: i32) -> Arc<StaticMap> {
    map_rect(width, 1)
}
fn map_rect(width: i32, height: i32) -> Arc<StaticMap> {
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
fn run(input: &str) -> (Sim, Vec<engine_sim::EntityId>, engine_schema::Symbols) {
    let compiled = compile_ini("auto-splash.ini", input).unwrap();
    let shooter = compiled.symbols.template("Shooter").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ],
        map(),
    )
    .unwrap();
    let mut commands = vec![Command::Spawn {
        template: shooter,
        house: HouseId(0),
        position: position(0),
    }];
    commands.extend((3..=5).map(|x| Command::Spawn {
        template: victim,
        house: HouseId(1),
        position: position(x),
    }));
    sim.step(&commands).unwrap();
    let ids = sim.entities().collect();
    (sim, ids, compiled.symbols)
}

#[test]
fn automatic_direct_fire_uses_the_same_bounded_splash_and_falloff() {
    let (sim, ids, _) = run(INPUT);
    assert_eq!(
        ids[1..]
            .iter()
            .map(|&id| sim.health(id).unwrap().0)
            .collect::<Vec<_>>(),
        [80, 85, 90]
    );
}

#[test]
fn splash_contacts_share_the_damage_chain_budget() {
    let count = MAX_DERIVED_EVENTS - 1;
    let counters: String = (0..count)
        .map(|i| format!("[Counter:C{i}]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n"))
        .collect();
    let effects = (0..count)
        .map(|i| format!("Eff_AddCounter(Self,C{i},1)"))
        .collect::<Vec<_>>()
        .join(",");
    let input = format!(
        "{counters}{}[Event:Pre]\nEvent=OnPreTakeDamage\nEffect={effects}\n",
        INPUT.replace(
            "Vitality.MaxHP=100\nTags=Target",
            "Vitality.MaxHP=100\nEvents=Pre\nTags=Target"
        )
    );
    let (sim, ids, symbols) = run(&input);
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::EventLimit)
    );
    assert_eq!(
        sim.counter(ScopeTarget::Entity(ids[1]), symbols.counter("C0").unwrap()),
        Some(0)
    );
    assert_eq!(sim.health(ids[1]), Some((80, 100)));
    // Already accepted splash hits still settle after the hook chain fuses.
    assert_eq!(sim.health(ids[2]), Some((85, 100)));
    assert_eq!(sim.health(ids[3]), Some((90, 100)));
}

#[test]
fn direct_hit_owns_its_derived_budget() {
    let count = MAX_DERIVED_EVENTS;
    let counters: String = (0..count)
        .map(|i| format!("[Counter:C{i}]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n"))
        .collect();
    let effects = (0..count)
        .map(|i| format!("Eff_AddCounter(Self,C{i},1)"))
        .collect::<Vec<_>>()
        .join(",");
    let input = format!(
        "{counters}{}[Event:Pre]\nEvent=OnPreTakeDamage\nEffect={effects}\n",
        INPUT
            .replace(
                "Eff_SearchArea(Target,BlastArea,BlastHit)",
                "Eff_DealDamage(Target,20,Warhead=Blast)"
            )
            .replace(
                "Vitality.MaxHP=100\nTags=Target",
                "Vitality.MaxHP=100\nEvents=Pre\nTags=Target"
            )
    );
    let (sim, ids, symbols) = run(&input);
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::EventLimit)
    );
    assert_eq!(
        sim.counter(ScopeTarget::Entity(ids[1]), symbols.counter("C0").unwrap()),
        Some(0)
    );
    assert_eq!(sim.health(ids[1]), Some((80, 100)));
    assert_eq!(sim.health(ids[2]), Some((100, 100)));
}

fn mixed_frame_budget(direct_damage: i32, spent: usize) -> (Sim, Vec<engine_sim::EntityId>) {
    let ini = format!(
        "[Tag:Target]\n[Counter:Burn]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Warhead:Blast]\n[SearchArea:BlastArea]\nRadius=1\nMaxTargets=256\nIndexTag=Target\n[Effect:BlastHit]\nOp=Eff_DealDamage(Target,20,Warhead=Blast)\n\
[Entity:Burner]\nEvents=BurnEvent\n[Event:BurnEvent]\nEvent=OnSpawn\nEffect=Eff_AddCounter(Self,Burn,1)\n\
[Entity:Direct]\nWeapons.Slots=DirectGun\n[Entity:Splash]\nWeapons.Slots=SplashGun\n\
[Entity:Victim]\nVitality.MaxHP=100\nTags=Target\n\
[SearchArea:Acquisition]\nRadius=8\n[WeaponSlot:DirectGun]\nAbility=DirectFire\nSearchArea=Acquisition\nTargetFilter=Enemy\n\
[WeaponSlot:SplashGun]\nAbility=SplashFire\nSearchArea=Acquisition\nTargetFilter=Enemy\n\
[Filter:Enemy]\nAllowRelation=Enemy\nRequireTags=Target\n\
[Ability:DirectFire]\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_DealDamage(Target,{direct_damage})\n\
[Ability:SplashFire]\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_SearchArea(Target,BlastArea,BlastHit)\n"
    );
    let compiled = compile_ini("mixed-budget.ini", &ini).unwrap();
    let direct = compiled.symbols.template("Direct").unwrap();
    let splash = compiled.symbols.template("Splash").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let burner = compiled.symbols.template("Burner").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ],
        map_rect(65, 65),
    )
    .unwrap();
    let spawn = |template, house, x| Command::Spawn {
        template,
        house: HouseId(house),
        position: position(x),
    };
    let mut commands = vec![
        spawn(direct, 0, 0),
        spawn(splash, 0, 1),
        spawn(victim, 1, 3),
        spawn(victim, 1, 4),
    ];
    commands.extend((0..spent).map(|i| Command::Spawn {
        template: burner,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits((((i % 65) as i64) << 32) + (1_i64 << 31)),
            y: SimFixed::from_bits((((i / 65) as i64 + 1) << 32) + (1_i64 << 31)),
        },
    }));
    sim.step(&commands).unwrap();
    let victims = sim
        .entities()
        .filter(|&id| sim.template(id) == Some(victim))
        .collect();
    (sim, victims)
}

#[test]
fn mixed_direct_and_splash_frame_limit_is_atomic_and_retries() {
    let (mut sim, victims) = mixed_frame_budget(20, engine_sim::MAX_FRAME_DERIVED_EVENTS - 1);
    assert_eq!(sim.health(victims[0]), Some((80, 100)));
    assert_eq!(sim.health(victims[1]), Some((100, 100)));
    assert!(
        sim.weapon_diagnostics()
            .iter()
            .any(|d| d.kind == engine_sim::WeaponDiagnosticKind::FrameEventLimit)
    );
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(victims[0]), Some((60, 100)));
    assert_eq!(sim.health(victims[1]), Some((80, 100)));
}

#[test]
fn zero_direct_damage_does_not_spend_a_derived_hit() {
    let (sim, victims) = mixed_frame_budget(0, engine_sim::MAX_FRAME_DERIVED_EVENTS - 2);
    assert_eq!(sim.health(victims[0]), Some((80, 100)));
    assert_eq!(sim.health(victims[1]), Some((80, 100)));
    assert!(sim.weapon_diagnostics().is_empty());
}

#[test]
fn area_target_cap_limits_hits_and_can_reach_the_remainder() {
    let ini = "[Tag:Target]\n[Warhead:Blast]\n[SearchArea:BlastArea]\nRadius=16\nShape=Square\nMaxTargets=256\nIndexTag=Target\n[Effect:BlastHit]\nOp=Eff_DealDamage(Target,20,Warhead=Blast)\n\
[Entity:Shooter]\nWeapons.Slots=Gun\n[Entity:Victim]\nVitality.MaxHP=100\nTags=Target\n\
[SearchArea:Acquisition]\nRadius=64\n[WeaponSlot:Gun]\nAbility=Fire\nSearchArea=Acquisition\nTargetFilter=Enemy\n\
[Filter:Enemy]\nAllowRelation=Enemy\nRequireTags=Target\n\
[Ability:Fire]\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_SearchArea(Target,BlastArea,BlastHit)\n";
    let compiled = compile_ini("root-budget.ini", ini).unwrap();
    let shooter = compiled.symbols.template("Shooter").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let large_map = Arc::new(
        StaticMap::from_cells(
            (0..17)
                .flat_map(|y| {
                    (0..18).map(move |x| {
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
    );
    let center = |x: i32, y: i32| Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1_i64 << 31)),
    };
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ],
        large_map,
    )
    .unwrap();
    let mut commands = vec![Command::Spawn {
        template: shooter,
        house: HouseId(0),
        position: center(17, 16),
    }];
    commands.extend((0..=MAX_DERIVED_EVENTS).map(|i| Command::Spawn {
        template: victim,
        house: HouseId(1),
        position: center((i % 17) as i32, (i / 17) as i32),
    }));
    sim.step(&commands).unwrap();
    let victims: Vec<_> = sim
        .entities()
        .filter(|&id| sim.template(id) == Some(victim))
        .collect();
    assert!(sim.weapon_diagnostics().is_empty());
    assert_eq!(
        victims
            .iter()
            .filter(|&&id| sim.health(id) == Some((80, 100)))
            .count(),
        MAX_DERIVED_EVENTS
    );
    let untouched = *victims
        .iter()
        .find(|&&id| sim.health(id) == Some((100, 100)))
        .unwrap();
    let removed = *victims
        .iter()
        .find(|&&id| sim.health(id) == Some((80, 100)))
        .unwrap();
    sim.step(&[Command::Despawn { entity: removed }]).unwrap();
    for _ in 0..100 {
        if sim.health(untouched) == Some((80, 100)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(untouched), Some((80, 100)));
    assert!(
        victims
            .iter()
            .filter(|&&id| id != removed && id != untouched)
            .all(|&id| sim.health(id) == Some((60, 100)))
    );
}

#[test]
fn automatic_splash_shares_the_frame_probe_budget() {
    let ini = "[Tag:Target]\n[Warhead:Blast]\n[SearchArea:BlastArea]\nRadius=16\nMaxTargets=256\nTargetFilter=Candidates\n[Filter:Candidates]\nRequireTags=Target\n[Effect:BlastHit]\nOp=Eff_DealDamage(Target,1,Warhead=Blast)\n[Entity:Shooter]\nWeapons.Slots=Gun\n[Entity:Victim]\nVitality.MaxHP=10000\nTags=Target\n[Entity:Scenery]\nVitality.MaxHP=1000000\n[SearchArea:Acquisition]\nRadius=64\nIndexTag=Target\n[WeaponSlot:Gun]\nAbility=Fire\nSearchArea=Acquisition\nTargetFilter=Enemy\n[Filter:Enemy]\nAllowRelation=Enemy\nRequireTags=Target\n[Ability:Fire]\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_SearchArea(Target,BlastArea,BlastHit)\n";
    let compiled = compile_ini("auto-budget.ini", ini).unwrap();
    let shooter = compiled.symbols.template("Shooter").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..33)
                .flat_map(|y| {
                    (0..33).map(move |x| {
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
    );
    let center = |x: i32, y: i32| Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1_i64 << 31)),
    };
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ],
        map,
    )
    .unwrap();
    let mut commands = vec![Command::Spawn {
        template: victim,
        house: HouseId(1),
        position: center(16, 16),
    }];
    commands.push(Command::Spawn {
        template: victim,
        house: HouseId(1),
        position: center(17, 16),
    });
    commands.extend((0..64).map(|i| Command::Spawn {
        template: shooter,
        house: HouseId(0),
        position: center(i % 8, i / 8),
    }));
    let scenery = compiled.symbols.template("Scenery").unwrap();
    commands.extend(
        (0..33)
            .flat_map(|y| (0..33).map(move |x| (x, y)))
            .filter(|&(x, y)| (x >= 8 || y >= 8) && (x, y) != (16, 16) && (x, y) != (17, 16))
            .map(|(x, y)| Command::Spawn {
                template: scenery,
                house: HouseId(0),
                position: center(x, y),
            }),
    );
    sim.step(&commands).unwrap();
    assert!(sim.weapon_diagnostics().iter().any(|d| d.kind
        == engine_sim::WeaponDiagnosticKind::EffectRejected(DiagnosticKind::AreaWorkLimit)));
    let targets: Vec<_> = sim.entities().take(2).collect();
    let rejected = sim
        .weapon_diagnostics()
        .iter()
        .filter(|d| {
            d.kind
                == engine_sim::WeaponDiagnosticKind::EffectRejected(DiagnosticKind::AreaWorkLimit)
        })
        .count() as i64;
    let hp = sim.health(targets[0]).unwrap().0;
    assert_eq!(hp, 10_000 - (64 - rejected));
    assert_eq!(sim.health(targets[1]).unwrap().0, hp);
    sim.step(&[]).unwrap();
    assert!(
        sim.health(targets[0]).unwrap().0 < hp,
        "rejected shots retry without cooldown"
    );
}
