// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, ModifierKind, TagId, TemplateId, compile_ini};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

const FACTORY: &str =
    include_str!("../../../engine-schema/tests/fixtures/rule_compiler/05_factory.ini");

fn position(x: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((2 << 32) + (1 << 31)),
    }
}

fn spawn(template: TemplateId, house: u32, x: i32) -> Command {
    Command::Spawn {
        template,
        house: HouseId(house),
        position: position(x),
    }
}

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..16)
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
                .collect(),
        )
        .unwrap(),
    )
}

struct Scenario {
    sim: Sim,
    factory: TemplateId,
    child: TemplateId,
    backup_off: TemplateId,
    backup_on: TemplateId,
    ability: AbilityId,
    tag: TagId,
}

fn scenario() -> Scenario {
    let ini = FACTORY.replace(
        "OnSourceLost=Keep",
        "OnSourceLost=Transfer\nTransferFilter=Successors",
    ) + "\n[Filter:Successors]\nRequireTags=Factory_War\n[Entity:BackupOff]\nTags=Factory_War\n[Entity:BackupOn]\nTags=Factory_War,Upgrade_A\n";
    let compiled = compile_ini("transfer.ini", &ini).unwrap();
    let factory = compiled.symbols.template("NAWEAP").unwrap();
    let child = compiled.symbols.template("MTNK").unwrap();
    let backup_off = compiled.symbols.template("BackupOff").unwrap();
    let backup_on = compiled.symbols.template("BackupOn").unwrap();
    let tag = compiled.symbols.tag("Upgrade_A1").unwrap();
    let ability = compiled.rules.templates()[factory.0 as usize].abilities[0];
    let sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 0,
            },
        ],
        map(),
    )
    .unwrap();
    Scenario {
        sim,
        factory,
        child,
        backup_off,
        backup_on,
        ability,
        tag,
    }
}

fn find(sim: &Sim, template: TemplateId) -> EntityId {
    sim.entities()
        .find(|&id| sim.template(id) == Some(template))
        .unwrap()
}

fn factor(sim: &Sim, child: EntityId) -> i64 {
    sim.modifier_factor(child, ModifierKind::WeaponDamage)
        .unwrap()
}

fn step_pair(a: &mut Scenario, b: &mut Scenario, commands: &[Command]) {
    a.sim.step(commands).unwrap();
    b.sim.step(commands).unwrap();
    assert_eq!(a.sim.state_hash(), b.sim.state_hash());
}

#[test]
fn transfer_uses_same_house_slot_order_and_detaches_after_last_successor() {
    let mut a = scenario();
    let mut b = scenario();
    let commands = [
        spawn(a.factory, 0, 2),
        spawn(a.backup_off, 0, 5),
        spawn(a.backup_on, 0, 7),
        spawn(a.backup_on, 1, 9),
    ];
    step_pair(&mut a, &mut b, &commands);
    let factory = find(&a.sim, a.factory);
    let ability = a.ability;
    step_pair(
        &mut a,
        &mut b,
        &[Command::RequestAbility {
            house: HouseId(0),
            caster: factory.into(),
            ability,
        }],
    );
    for _ in 0..140 {
        if a.sim
            .entities()
            .any(|id| a.sim.template(id) == Some(a.child))
        {
            break;
        }
        step_pair(&mut a, &mut b, &[]);
    }
    let child = find(&a.sim, a.child);
    assert_eq!(factor(&a.sim, child), 5_i64 << 30);
    step_pair(&mut a, &mut b, &[Command::Despawn { entity: factory }]);
    assert!(!a.sim.has_tag(ScopeTarget::Entity(child), a.tag));
    assert_eq!(factor(&a.sim, child), 1_i64 << 32);
    let off = find(&a.sim, a.backup_off);
    step_pair(&mut a, &mut b, &[Command::Despawn { entity: off }]);
    assert!(a.sim.has_tag(ScopeTarget::Entity(child), a.tag));
    assert_eq!(factor(&a.sim, child), 5_i64 << 30);
    let on = a
        .sim
        .entities()
        .find(|&id| {
            a.sim.template(id) == Some(a.backup_on) && a.sim.position(id) == Some(position(7))
        })
        .unwrap();
    step_pair(&mut a, &mut b, &[Command::Despawn { entity: on }]);
    assert!(!a.sim.has_tag(ScopeTarget::Entity(child), a.tag));
    assert_eq!(factor(&a.sim, child), 1_i64 << 32);
    let factory_type = a.factory;
    step_pair(&mut a, &mut b, &[spawn(factory_type, 0, 2)]);
    assert_eq!(factor(&a.sim, child), 1_i64 << 32);
    assert!(!a.sim.data_link_transfer_work_exhausted());
}
