// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

#[test]
fn active_and_weapon_cooldowns_have_distinct_keys_and_weapon_rate() {
    let ini = "\
[Counter:Activations]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Entity:Shooter]\nAbilities=Active\nWeapons.Slots=Gun\nCounters=Activations\nEvents=Boost\n\
[Entity:Target]\nVitality.MaxHP=200\n\
[Event:Boost]\nEvent=OnSpawn\nEffect=Eff_SetModifier(Self,Self,AttackSpeed,2)\n\
[SearchArea:Aim]\nRadius=4\n\
[WeaponSlot:Gun]\nAbility=Shot\nSearchArea=Aim\nBurst=2\nBurstDelay=2\n\
[Ability:Active]\nTriggerMode=Active\nCooldown=8\nEffects=Eff_AddCounter(Self,Activations,1)\n\
[Ability:Shot]\nTriggerMode=Auto\nCooldown=8\nEffects=Eff_DealDamage(Target,10)\n";
    let compiled = compile_ini("cooldown-keys.ini", ini).unwrap();
    let shooter = compiled.symbols.template("Shooter").unwrap();
    let target = compiled.symbols.template("Target").unwrap();
    let active = compiled.symbols.ability("Active").unwrap();
    let activations = compiled.symbols.counter("Activations").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..5)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        map,
    )
    .unwrap();
    let pos = |x: i64| Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits(1 << 31),
    };
    sim.step(&[
        Command::Spawn {
            template: shooter,
            house: HouseId(0),
            position: pos(0),
        },
        Command::Spawn {
            template: target,
            house: HouseId(1),
            position: pos(2),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let request = || Command::RequestAbility {
        house: HouseId(0),
        caster: ids[0],
        ability: active,
    };
    assert_eq!(sim.health(ids[1]), Some((190, 200)));
    sim.step(&[request()]).unwrap();
    let due = sim
        .ability_cooldown_until(ids[0], active)
        .expect("active cooldown");
    assert_eq!(
        sim.counter(ScopeTarget::Entity(ids[0]), activations),
        Some(1)
    );
    sim.step(&[request()]).unwrap();
    assert_eq!(
        sim.health(ids[1]),
        Some((180, 200)),
        "explicit burst delay remains two frames"
    );
    assert_eq!(
        sim.counter(ScopeTarget::Entity(ids[0]), activations),
        Some(1)
    );
    assert_eq!(sim.ability_cooldown_until(ids[0], active), Some(due));
    for expected in [180, 180, 180, 170, 170, 160] {
        sim.step(&[]).unwrap();
        assert_eq!(sim.health(ids[1]), Some((expected, 200)));
    }
    sim.step(&[request()]).unwrap();
    assert_eq!(
        sim.counter(ScopeTarget::Entity(ids[0]), activations),
        Some(2)
    );
}
