// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

const RULES: &str = "\
[Entity:Shooter]\nWeapons.Slots=Gun\n\
[Entity:Victim]\nVitality.MaxHP=100\n\
[SearchArea:Area]\nRadius=8\n\
[WeaponSlot:Gun]\nAbility=Fire\nSearchArea=Area\n\
[Ability:Fire]\nTriggerMode=Auto\nCooldown=3\nEffects=Eff_DealDamage(Target,20)\n";

fn setup(rules: &str) -> (Sim, Symbols) {
    let compiled = compile_ini("force.ini", rules).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..12)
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
    );
    let houses = (0..2)
        .map(|alliance| HouseSetup { side: 0, alliance })
        .collect();
    (
        Sim::try_new_on_map(compiled.rules, houses, map).unwrap(),
        compiled.symbols,
    )
}

fn spawn(symbols: &Symbols, name: &str, x: i32, house: u32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    }
}

fn force(shooter: EntityId, target: AbilityTarget) -> Command {
    Command::ForceAttack {
        house: HouseId(0),
        entities: vec![shooter],
        target,
    }
}

#[test]
fn force_fire_allows_allies_and_preserves_explicit_relation_filters() {
    let (mut sim, symbols) = setup(RULES);
    sim.step(&[
        spawn(&symbols, "Shooter", 1, 0),
        spawn(&symbols, "Victim", 3, 0),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[force(ids[0], AbilityTarget::Entity(ids[1]))])
        .unwrap();
    assert_eq!(sim.health(ids[1]), Some((80, 100)));
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(ids[1]), Some((80, 100)), "cooldown must apply");

    let filtered = RULES.replace("SearchArea=Area\n", "SearchArea=Area\nTargetFilter=Enemy\n")
        + "[Filter:Enemy]\nAllowRelation=Enemy\n";
    let (mut sim, symbols) = setup(&filtered);
    sim.step(&[
        spawn(&symbols, "Shooter", 1, 0),
        spawn(&symbols, "Victim", 3, 0),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[force(ids[0], AbilityTarget::Entity(ids[1]))])
        .unwrap();
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
}

#[test]
fn destroyed_target_cannot_retarget_a_reused_slot() {
    let (mut sim, symbols) = setup(RULES);
    sim.step(&[
        spawn(&symbols, "Shooter", 1, 0),
        spawn(&symbols, "Victim", 3, 0),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[force(ids[0], AbilityTarget::Entity(ids[1]))])
        .unwrap();
    sim.step(&[
        Command::Despawn { entity: ids[1] },
        spawn(&symbols, "Victim", 3, 0),
    ])
    .unwrap();
    let replacement = sim.entities().find(|&id| id != ids[0]).unwrap();
    assert_ne!(replacement, ids[1]);
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(replacement), Some((100, 100)));
}

#[test]
fn mixed_house_force_attack_rejects_the_whole_group() {
    let (mut sim, symbols) = setup(RULES);
    sim.step(&[
        spawn(&symbols, "Shooter", 1, 0),
        spawn(&symbols, "Shooter", 9, 1),
        spawn(&symbols, "Victim", 3, 0),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    // Avoid interpreting an ordinary shot by the foreign shooter as force-fire.
    let before = sim.health(ids[2]).unwrap().0;
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![ids[0], ids[1]],
        target: AbilityTarget::Entity(ids[2]),
    }])
    .unwrap();
    assert_eq!(sim.health(ids[2]).unwrap().0, before);
    assert!(
        sim.weapon_diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.kind == engine_sim::WeaponDiagnosticKind::NotOwner)
    );
}

#[test]
fn ground_aim_applies_splash_at_selected_cell() {
    let rules = RULES.replace(
        "Eff_DealDamage(Target,20)",
        "Eff_DealDamage(Target,20,Warhead=Blast)",
    ) + "[Warhead:Blast]\nCellSpread=1\nPercentAtMax=1\n";
    let (mut sim, symbols) = setup(&rules);
    sim.step(&[
        spawn(&symbols, "Shooter", 1, 0),
        spawn(&symbols, "Victim", 4, 0),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[force(ids[0], AbilityTarget::Cell(CellCoord { x: 3, y: 0 }))])
        .unwrap();
    assert_eq!(sim.health(ids[1]), Some((80, 100)));
}
