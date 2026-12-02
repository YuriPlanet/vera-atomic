// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;
use engine_schema::compile_ini;

const RULES: &str = "\
[Entity:Tower]\nWeapons.Slots=Gun\n\
[Entity:Victim]\nVitality.MaxHP=100\n\
[Entity:Worker]\nComponents=Transform\n\
[SearchArea:Range]\nRadius=8\n\
[WeaponSlot:Gun]\nAbility=Fire\nSearchArea=Range\n\
[Ability:Fire]\nTriggerMode=Auto\nCooldown=3\nEffects=Eff_DealDamage(Target,20)\n";

fn setup(rules: &str, allied: bool) -> (Sim, Vec<EntityId>) {
    let compiled = compile_ini("ordered-attack.ini", rules).unwrap();
    let tower = compiled.symbols.template("Tower").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let worker = compiled.symbols.template("Worker").unwrap();
    let map = Arc::new(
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
    );
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 1,
            alliance: u32::from(!allied),
        },
    ];
    let mut sim = Sim::try_new_on_map(compiled.rules, houses, map).unwrap();
    let spawn = |template, house, x| Command::Spawn {
        template,
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    };
    sim.step(&[spawn(tower, 0, 1), spawn(victim, 1, 3), spawn(worker, 0, 5)])
        .unwrap();
    let ids = sim.entities().collect();
    (sim, ids)
}

#[test]
fn ordered_attack_uses_hostility_and_static_tower_fires() {
    let (mut sim, ids) = setup(RULES, true);
    let tower = sim.registry.get(ids[0]).unwrap();
    let worker = sim.registry.get(ids[2]).unwrap();
    sim.issue_attack_order(HouseId(0), &[tower, worker], ids[1]);
    assert!(sim.force_attack_target(tower).is_none());
    assert!(sim.force_attack_target(worker).is_none());
    assert!(
        sim.weapon_diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.kind == WeaponDiagnosticKind::InvalidTarget)
    );
    sim.step(&[Command::SetAlliance {
        house: HouseId(1),
        alliance: 1,
    }])
    .unwrap();
    let before = sim.health(ids[1]).unwrap().0;
    sim.issue_attack_order(HouseId(0), &[tower, worker], ids[1]);
    assert!(matches!(
        sim.force_attack_target(tower),
        Some(ForceTarget::HostileEntity(_))
    ));
    assert!(
        sim.force_attack_target(worker).is_none(),
        "unarmed entities must not acquire attack or movement orders"
    );
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert!(
        sim.health(ids[1]).unwrap().0 < before,
        "immobile tower should fire at its ordered enemy"
    );
    sim.step(&[Command::SetAlliance {
        house: HouseId(1),
        alliance: 0,
    }])
    .unwrap();
    assert!(sim.force_attack_target(tower).is_none());
    let health = sim.health(ids[1]);
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(ids[1]), health);
}

#[test]
fn ordered_attack_still_respects_explicit_weapon_filters() {
    let rules = RULES.replace(
        "SearchArea=Range\n",
        "SearchArea=Range\nTargetFilter=Friends\n",
    ) + "[Filter:Friends]\nAllowRelation=Ally\n";
    let (mut sim, ids) = setup(&rules, false);
    let tower = sim.registry.get(ids[0]).unwrap();
    sim.issue_attack_order(HouseId(0), &[tower], ids[1]);
    assert!(matches!(
        sim.force_attack_target(tower),
        Some(ForceTarget::HostileEntity(_))
    ));
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
}
