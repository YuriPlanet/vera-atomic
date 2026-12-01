// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    Command, DiagnosticKind, HouseId, HouseSetup, MAX_DERIVED_EVENTS, Position, ScopeTarget, Sim,
};
use std::sync::Arc;

const INPUT: &str = "[Tag:Target]\n[Warhead:Blast]\nCellSpread=2\nPercentAtMax=0.5\n\
[Entity:Shooter]\nComponents=Transform,Weapons\nWeapons.Slots=Gun\n\
[Entity:Victim]\nComponents=Transform,Vitality\nVitality.MaxHP=100\nTags=Target\n\
[WeaponSlot:Gun]\nAbility=Fire\nRange=8\nTargetFilter=Enemy\n\
[Filter:Enemy]\nAllowRelation=Enemy\nRequireTags=Target\n\
[Ability:Fire]\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_DealDamage(Target,20,Blast)\n";
fn position(x: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits(1_i64 << 31),
    }
}
fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..8)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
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
fn automatic_splash_shares_the_frame_probe_budget() {
    let ini = "[Tag:Target]\n[Warhead:Blast]\nCellSpread=16\n[Entity:Shooter]\nWeapons.Slots=Gun\n[Entity:Victim]\nVitality.MaxHP=10000\nTags=Target\n[WeaponSlot:Gun]\nAbility=Fire\nRange=64\nTargetFilter=Enemy\n[Filter:Enemy]\nAllowRelation=Enemy\nRequireTags=Target\n[Ability:Fire]\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_DealDamage(Target,1,Blast)\n";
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
    commands.extend((0..64).map(|i| Command::Spawn {
        template: shooter,
        house: HouseId(0),
        position: center(i % 8, i / 8),
    }));
    sim.step(&commands).unwrap();
    assert!(
        sim.weapon_diagnostics()
            .iter()
            .any(|d| d.kind == engine_sim::WeaponDiagnosticKind::SplashWorkLimit)
    );
    let target = sim.entities().next().unwrap();
    let hp = sim.health(target).unwrap().0;
    assert!(hp < 10_000 && hp > 10_000 - 64);
}
