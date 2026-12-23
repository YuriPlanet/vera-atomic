// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, ModifierKind, TagId, TemplateId, compile_ini};
use engine_sim::{
    Command, EntityId, HouseId, HouseSetup, Position, RuntimeUnsupported, ScopeTarget, Sim,
};
use std::sync::Arc;

const INI: &str =
    include_str!("../../../engine-schema/tests/fixtures/rule_compiler/05_factory.ini");

struct Scenario {
    sim: Sim,
    factory_type: TemplateId,
    child_type: TemplateId,
    ability: AbilityId,
    linked_tag: TagId,
    factory: EntityId,
}

fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}
fn spawn(template: TemplateId, x: i32, y: i32) -> Command {
    Command::Spawn {
        template,
        house: HouseId(0),
        position: pos(x, y),
    }
}
fn map() -> Arc<StaticMap> {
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
    Arc::new(StaticMap::from_cells(cells).unwrap())
}
fn setup(input: &str) -> Scenario {
    let compiled = compile_ini("05_factory.ini", input).unwrap();
    let factory_type = compiled.symbols.template("NAWEAP").unwrap();
    let child_type = compiled.symbols.template("MTNK").unwrap();
    let linked_tag = compiled.symbols.tag("Upgrade_A1").unwrap();
    let ability = compiled.rules.templates()[factory_type.0 as usize].abilities[0];
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[spawn(factory_type, 2, 2)]).unwrap();
    let factory = sim.entities().next().unwrap();
    Scenario {
        sim,
        factory_type,
        child_type,
        ability,
        linked_tag,
        factory,
    }
}
fn produce(s: &mut Scenario) -> EntityId {
    s.sim
        .step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: s.factory.into(),
            ability: s.ability,
        }])
        .unwrap();
    for _ in 0..140 {
        s.sim.step(&[]).unwrap();
        if let Some(child) = s
            .sim
            .entities()
            .find(|&e| s.sim.template(e) == Some(s.child_type))
        {
            return child;
        }
    }
    panic!("factory did not eject a unit");
}
fn linked(s: &Scenario, child: EntityId) -> bool {
    s.sim.has_tag(ScopeTarget::Entity(child), s.linked_tag)
}
fn factor(s: &Scenario, child: EntityId) -> i64 {
    s.sim
        .modifier_factor(child, ModifierKind::WeaponDamage)
        .unwrap()
}

#[test]
fn original_05_produces_linked_unit_and_reaches_rally() {
    let mut s = setup(INI);
    let child = produce(&mut s);
    assert!(linked(&s, child));
    assert_eq!(factor(&s, child), 5_i64 << 30);
    for _ in 0..12 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(
        s.sim.position(child).unwrap().cell_floor(),
        CellCoord { x: 4, y: 2 }
    );
    assert!(s.sim.movement_status(child).unwrap().ready);
    s.sim
        .step(&[Command::Despawn { entity: s.factory }])
        .unwrap();
    assert!(linked(&s, child));
    assert_eq!(factor(&s, child), 5_i64 << 30);
    s.sim.step(&[spawn(s.factory_type, 8, 8)]).unwrap();
    assert!(linked(&s, child));
    assert_eq!(factor(&s, child), 5_i64 << 30);
}

#[test]
fn original_05_confirms_the_land_blueprint_and_claims_both_cells() {
    let rules = compile_ini("05_factory.ini", INI).unwrap();
    let blueprint = rules.symbols.template("Blueprint_Building_Base").unwrap();
    let ability = rules.symbols.ability("Abil_PlaceBlueprint").unwrap();
    for x in [7, 8] {
        let mut s = setup(INI);
        s.sim
            .step(&[spawn(blueprint, 7, 7), spawn(s.factory_type, 8, 7)])
            .unwrap();
        let plan = s
            .sim
            .entities()
            .find(|&id| s.sim.template(id) == Some(blueprint))
            .unwrap();
        let confirm = Command::RequestAbility {
            house: HouseId(0),
            caster: plan.into(),
            ability,
        };
        let blocker = s
            .sim
            .entities()
            .find(|&id| {
                s.sim.template(id) == Some(s.factory_type) && s.sim.position(id) == Some(pos(8, 7))
            })
            .unwrap();
        s.sim.step(std::slice::from_ref(&confirm)).unwrap();
        assert!(s.sim.ability_diagnostics().iter().any(|d| d.kind
            == engine_sim::AbilityDiagnosticKind::EffectFailure(
                engine_sim::DiagnosticKind::InvalidTopology
            )));
        s.sim
            .step(&[Command::Despawn { entity: blocker }, confirm])
            .unwrap();
        assert!(s.sim.ability_diagnostics().is_empty());
        let live_before = s.sim.entities().count();
        assert!(
            s.sim
                .entities()
                .any(|id| s.sim.template(id) == Some(blueprint))
        );
        assert!(s.sim.diagnostics().is_empty());
        assert!(matches!(
            s.sim.step(&[spawn(s.factory_type, x, 7)]),
            Err(engine_sim::StepError::InvalidPosition)
        ));
        assert_eq!(s.sim.entities().count(), live_before);
    }
}

#[test]
fn detach_removes_only_the_link_contribution_and_source_slot_reuse_is_safe() {
    let input = INI.replace("OnSourceLost=Keep", "OnSourceLost=Detach");
    let mut s = setup(&input);
    let child = produce(&mut s);
    assert!(linked(&s, child));
    s.sim
        .step(&[Command::Despawn { entity: s.factory }])
        .unwrap();
    assert!(!linked(&s, child));
    assert_eq!(factor(&s, child), 1_i64 << 32);
    s.sim.step(&[spawn(s.factory_type, 8, 8)]).unwrap();
    assert!(!linked(&s, child));
    assert_eq!(factor(&s, child), 1_i64 << 32);

    let input = input.replace(
        "[Entity:MTNK]",
        "[Entity:MTNK]\nTags=Upgrade_A1\nEvents=IndependentBuff",
    ) + "\n[Event:IndependentBuff]\nEvent=OnSpawn\nEffect=Eff_SetModifier(Self,Self,WeaponDamage,150%)\n";
    let mut s = setup(&input);
    let child = produce(&mut s);
    assert_eq!(factor(&s, child), 15_i64 << 29);
    s.sim
        .step(&[Command::Despawn { entity: s.factory }])
        .unwrap();
    assert!(
        linked(&s, child),
        "independent child tag must survive detach"
    );
    assert_eq!(factor(&s, child), 3_i64 << 31);
}

#[test]
fn false_source_condition_does_not_materialize_any_contribution() {
    let input = INI.replace("Tags=Factory_War,Upgrade_A", "Tags=Factory_War");
    let mut s = setup(&input);
    let child = produce(&mut s);
    assert!(!linked(&s, child));
    assert_eq!(factor(&s, child), 1_i64 << 32);
}

#[test]
fn clearing_an_independent_tag_keeps_the_link_until_detach() {
    let input = INI
        .replace("OnSourceLost=Keep", "OnSourceLost=Detach")
        .replace(
            "[Entity:MTNK]",
            "[Entity:MTNK]\nTags=Upgrade_A1\nEvents=ScheduleClear,ClearBase",
        )
        + "\n[Event:ScheduleClear]\nEvent=OnSpawn\nEffect=Eff_SignalAfter(Self,ClearBase,5)\n[Event:ClearBase]\nEvent=OnCustomSignal(ClearBase)\nEffect=Eff_SetTag(Self,Upgrade_A1,false)\n";
    let mut s = setup(&input);
    let child = produce(&mut s);
    for _ in 0..7 {
        s.sim.step(&[]).unwrap();
    }
    assert!(linked(&s, child));
    s.sim
        .step(&[Command::Despawn { entity: s.factory }])
        .unwrap();
    assert!(!linked(&s, child));
}

#[test]
fn unsupported_link_or_ejection_is_reported_at_initialization() {
    let conditions = std::iter::repeat_n("Cond_Always", 63)
        .chain(["DeepLinkCondition"])
        .collect::<Vec<_>>()
        .join(",");
    let too_much = INI.replace(
        "Condition=Cond_HasTag(Source,Upgrade_A)",
        &format!("Condition={conditions}"),
    ) + "\n[Condition:DeepLinkCondition]\nOp=Cond_HasTag(Source,Upgrade_A)\n";
    for input in [
        INI.replace("OnSourceLost=Keep", "OnSourceLost=Transfer"),
        INI.replace(
            "Eff_SetTag(Child,Upgrade_A1,true)",
            "Eff_SetTag(Child,Upgrade_A1,false)",
        ),
        too_much,
    ] {
        let c = compile_ini("unsupported.ini", &input).unwrap();
        let factory = c.symbols.template("NAWEAP").unwrap();
        let error = match Sim::try_new_on_map(
            c.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map(),
        ) {
            Ok(_) => panic!("unsupported factory was accepted"),
            Err(error) => error,
        };
        assert!(
            error
                .unsupported_operations
                .contains(&RuntimeUnsupported::Entity(factory))
        );
    }
}

#[test]
fn link_lifetime_and_factory_slot_reuse_replay_identically() {
    let mut a = setup(INI);
    let mut b = setup(INI);
    let child_a = produce(&mut a);
    let child_b = produce(&mut b);
    assert_eq!(a.sim.state_hash(), b.sim.state_hash());
    for _ in 0..8 {
        a.sim.step(&[]).unwrap();
        b.sim.step(&[]).unwrap();
        assert_eq!(a.sim.state_hash(), b.sim.state_hash());
    }
    a.sim
        .step(&[Command::Despawn { entity: a.factory }])
        .unwrap();
    b.sim
        .step(&[Command::Despawn { entity: b.factory }])
        .unwrap();
    assert_eq!(a.sim.state_hash(), b.sim.state_hash());
    a.sim.step(&[spawn(a.factory_type, 8, 8)]).unwrap();
    b.sim.step(&[spawn(b.factory_type, 8, 8)]).unwrap();
    assert_eq!(a.sim.state_hash(), b.sim.state_hash());
    assert_eq!(factor(&a, child_a), factor(&b, child_b));
}
