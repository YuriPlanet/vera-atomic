// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{ModifierKind, compile_ini};
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

const FACTORY: &str =
    include_str!("../../../engine-schema/tests/fixtures/rule_compiler/05_factory.ini");

#[test]
fn multiple_links_combine_and_detach_independently() {
    let input = FACTORY.replace(
        "DataLink=Link_FactoryUpgrade",
        "DataLink=Link_FactoryUpgrade,Link_Second",
    ) + "\n[Tag:Second]\n[DataLink:Link_Second]\nOnSourceLost=Detach\nApplyToChild=Eff_SetTag(Child,Second,true),Eff_SetModifier(Child,Source,WeaponDamage,200%)\n";
    let compiled = compile_ini("multi-link.ini", &input).unwrap();
    let factory_type = compiled.symbols.template("NAWEAP").unwrap();
    let child_type = compiled.symbols.template("MTNK").unwrap();
    let first_tag = compiled.symbols.tag("Upgrade_A1").unwrap();
    let second_tag = compiled.symbols.tag("Second").unwrap();
    let ability = compiled.rules.templates()[factory_type.0 as usize].abilities[0];
    assert_eq!(
        compiled.rules.abilities[ability.0 as usize]
            .data_links
            .len(),
        2
    );
    let cells = (0..16)
        .flat_map(|y| {
            (0..16).map(move |x| {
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
    let position = Position {
        x: SimFixed::from_bits((2_i64 << 32) + (1 << 31)),
        y: SimFixed::from_bits((2_i64 << 32) + (1 << 31)),
    };
    sim.step(&[Command::Spawn {
        template: factory_type,
        house: HouseId(0),
        position,
    }])
    .unwrap();
    let factory = sim.entities().next().unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: factory.into(),
        ability,
    }])
    .unwrap();
    let mut child = None;
    for _ in 0..140 {
        sim.step(&[]).unwrap();
        child = sim
            .entities()
            .find(|&id| sim.template(id) == Some(child_type));
        if child.is_some() {
            break;
        }
    }
    let child = child.expect("factory produces a child");
    assert!(sim.has_tag(ScopeTarget::Entity(child), first_tag));
    assert!(sim.has_tag(ScopeTarget::Entity(child), second_tag));
    assert_eq!(
        sim.modifier_factor(child, ModifierKind::WeaponDamage),
        Some(5_i64 << 31)
    );
    sim.step(&[Command::Despawn { entity: factory }]).unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(child), first_tag));
    assert!(!sim.has_tag(ScopeTarget::Entity(child), second_tag));
    assert_eq!(
        sim.modifier_factor(child, ModifierKind::WeaponDamage),
        Some(5_i64 << 30)
    );
}

#[test]
fn source_tag_changes_activate_and_deactivate_the_existing_link() {
    let input = FACTORY
        .replace(
            "Tags=Factory_War,Upgrade_A",
            "Tags=Factory_War\nEvents=Arm,Enable,Disable",
        )
        .replace("ChargeTime=120", "ChargeTime=1")
        + "\n[Event:Arm]\nEvent=OnSpawn\nEffect=Eff_SignalAfter(Self,Enable,8),Eff_SignalAfter(Self,Disable,13)\n[Event:Enable]\nEvent=OnCustomSignal(Enable)\nEffect=Eff_SetTag(Self,Upgrade_A,true)\n[Event:Disable]\nEvent=OnCustomSignal(Disable)\nEffect=Eff_SetTag(Self,Upgrade_A,false)\n";
    let compiled = compile_ini("dynamic-link.ini", &input).unwrap();
    let factory_type = compiled.symbols.template("NAWEAP").unwrap();
    let child_type = compiled.symbols.template("MTNK").unwrap();
    let linked_tag = compiled.symbols.tag("Upgrade_A1").unwrap();
    let ability = compiled.rules.templates()[factory_type.0 as usize].abilities[0];
    let cells = (0..16)
        .flat_map(|y| {
            (0..16).map(move |x| {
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
    let position = Position {
        x: SimFixed::from_bits((2_i64 << 32) + (1 << 31)),
        y: SimFixed::from_bits((2_i64 << 32) + (1 << 31)),
    };
    sim.step(&[Command::Spawn {
        template: factory_type,
        house: HouseId(0),
        position,
    }])
    .unwrap();
    let factory = sim.entities().next().unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: factory.into(),
        ability,
    }])
    .unwrap();
    let child = (0..4)
        .find_map(|_| {
            sim.step(&[]).unwrap();
            sim.entities()
                .find(|&id| sim.template(id) == Some(child_type))
        })
        .expect("factory produces child before source change");
    assert!(!sim.has_tag(ScopeTarget::Entity(child), linked_tag));
    assert_eq!(
        sim.modifier_factor(child, ModifierKind::WeaponDamage),
        Some(1_i64 << 32)
    );
    while sim.frame() < 10 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.has_tag(ScopeTarget::Entity(child), linked_tag));
    assert_eq!(
        sim.modifier_factor(child, ModifierKind::WeaponDamage),
        Some(5_i64 << 30)
    );
    while sim.frame() < 15 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.has_tag(ScopeTarget::Entity(child), linked_tag));
    assert_eq!(
        sim.modifier_factor(child, ModifierKind::WeaponDamage),
        Some(1_i64 << 32)
    );
}
