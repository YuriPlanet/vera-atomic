// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::PresentationEvent;

const RELAY: &str = "
[Entity:Tower]
Abilities=Fire
Assist.Area=Local
Assist.Depth=2
Assist.WhileCharging=Fire
Assist.SourceAbility=Fire
Assist.Cooldown=9
[Entity:Victim]
Vitality.MaxHP=100
[Entity:Worker]
Abilities=Fire
[SearchArea:Range]
Radius=8
[Ability:Fire]
SearchArea=Range
TriggerMode=Auto
Cooldown=3
ChargeTime=3
Effects=Eff_DealDamage(Target,Score)
[SearchArea:Local]
Radius=1
IndexTag=Worker
MaxTargets=2
[ValueExpr:Score]
Expr=Add(10,Mul(20,Contributors(Self)))
";

fn provider(sim: &Sim, id: EntityId, x: i32) -> Command {
    Command::Spawn {
        template: sim.template(id).unwrap(),
        house: HouseId(0),
        position: Position::at_cell_center(CellCoord { x, y: 0 }),
    }
}
fn hostile() -> Command {
    Command::SetAlliance {
        house: HouseId(1),
        alliance: 1,
    }
}

#[test]
fn cooperation_validates_modes_depth_and_bound() {
    assert!(compile_ini("ok.ini", RELAY).is_ok());
    for (old, new) in [
        ("MaxTargets=2", "MaxTargets=33"),
        ("Assist.Depth=2", "Assist.Depth=0"),
        ("Assist.Depth=2", "Assist.Depth=3"),
        ("Assist.WhileCharging=Fire", "Assist.Interval=2"),
        ("Assist.Cooldown=9", "Assist.Interval=2"),
        ("ChargeTime=3", "ChargeTime=0"),
        ("Assist.SourceAbility=Fire", "Assist.SourceAbility=Missing"),
        ("Contributors(Self)", "Contributors(OwnerHouse)"),
    ] {
        assert!(
            compile_ini("no.ini", &RELAY.replace(old, new)).is_err(),
            "{new}"
        );
    }
}

#[test]
fn forwarded_sources_are_unique_busy_and_charged_only_on_commit() {
    for break_link in [false, true] {
        let (mut a, ids) = setup_at(RELAY, true, 6);
        let (mut b, _) = setup_at(RELAY, true, 6);
        a.set_presentation_enabled(true);
        let add = provider(&a, ids[2], 4);
        let mut seen = Vec::new();
        for t in 0..=3 {
            let orders = match t {
                0 => vec![add.clone(), hostile()],
                2 if break_link => vec![Command::Despawn { entity: ids[2] }],
                _ => vec![],
            };
            a.step(&orders).unwrap();
            b.step(&orders).unwrap();
            assert_eq!(a.state_hash(), b.state_hash());
            let held = t < 3 && (!break_link || t < 2);
            assert_eq!(
                a.contributors(ids[0]),
                Some(if held { 2 } else { 0 }),
                "t={t}"
            );
            if held {
                assert_eq!(a.charge_elapsed(ids[2], AbilityId(0)), Some(t));
            }
            for event in a.presentation_events() {
                if let PresentationEvent::Assisted {
                    source, receiver, ..
                } = *event
                {
                    seen.push((source, receiver));
                }
            }
        }
        assert!(a.weapon_diagnostics().is_empty());
        if break_link {
            assert_eq!(a.health(ids[1]).unwrap().0, 90);
            assert!(seen.is_empty());
        } else {
            assert_eq!(a.health(ids[1]).unwrap().0, 50);
            assert_eq!(seen.len(), 2);
            assert_eq!(seen[0], (ids[2], ids[0]));
            assert_eq!(seen[1].1, ids[2]);
            for (id, _) in seen {
                let s = a.registry.get(id).unwrap();
                assert_eq!(a.ability_cooldown_due(s, AbilityId(0)), Some(a.frame + 9));
            }
        }
    }
}

#[test]
fn idle_links_arbitrate_exclusively_and_resample_after_capture_and_reuse() {
    let rules = RELAY
        .replace("Assist.WhileCharging=Fire", "Assist.Interval=3")
        .replace("Assist.Cooldown=9", "")
        .replace("Assist.Depth=2", "Assist.Depth=1");
    let (mut a, ids) = setup_at(&rules, true, 6);
    assert_eq!(a.contributors(ids[0]), Some(1));
    let add = provider(&a, ids[0], 4);
    a.step(&[add]).unwrap();
    let other = a.entities().last().unwrap();
    assert_eq!(a.contributors(other), Some(0));
    a.commit_owner_change(a.registry.get(ids[0]).unwrap(), HouseId(1));
    assert_eq!(a.contributors(ids[0]), Some(0));
    a.step(&[]).unwrap();
    assert_eq!(a.contributors(other), Some(1));
    let worker = provider(&a, ids[2], 5);
    a.step(&[Command::Despawn { entity: ids[2] }, worker])
        .unwrap();
    assert_eq!(a.contributors(ids[2]), None);
    assert_eq!(a.contributors(other), Some(1));
}

#[test]
fn charged_and_immediate_orders_bind_exactly_one_transmission_target() {
    for delay in [0, 3] {
        let rules = RULES
            .replace(
                "Cooldown=3",
                &format!("Cooldown=3\nChargeTime={delay}\nSelectCondition=Reach"),
            )
            .replace(
                "Effects=Eff_DealDamage(Target,20)",
                "Effects=Direct,Eff_SearchArea(TargetCell,Here,Direct)",
            )
            + "[Effect:Direct]\nOp=Eff_DealDamage(Target,20)\n[SearchArea:Here]\nRadius=0.5\nMaxTargets=1\n[Condition:Reach]\nOp=Cond_ValueGTE(3,Distance(Self,Target))\n";
        for point in [false, true] {
            let (mut sim, ids) = setup_at(&rules, true, 6);
            let target = if point {
                AbilityTarget::Cell(CellCoord { x: 3, y: 0 })
            } else {
                AbilityTarget::Entity(ids[1])
            };
            sim.step(&[Command::ForceAttack {
                house: HouseId(0),
                entities: vec![ids[0]],
                target,
            }])
            .unwrap();
            for _ in 0..delay {
                sim.step(&[]).unwrap();
            }
            assert_eq!(
                sim.health(ids[1]).unwrap().0,
                80,
                "point={point}, delay={delay}"
            );
            assert!(sim.diagnostics().is_empty());
        }
    }
}

#[test]
fn passive_source_must_keep_its_own_start_gate_and_never_cast_at_the_receiver() {
    let rules = RELAY
        .replace("Assist.WhileCharging=Fire", "Assist.Interval=3")
        .replace("Assist.Cooldown=9", "")
        .replace("[Entity:Worker]", "[Entity:Worker]\nCounters=Available")
        .replace(
            "TriggerMode=Auto",
            "TriggerMode=Auto\nStartCondition=Enabled",
        )
        + "[Counter:Available]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n[Condition:Enabled]\nOp=Cond_ValueGTE(Counter(Self,Available),1)\n";
    let (mut sim, ids) = setup_at(&rules, true, 6);
    let gate = |delta| Command::AddCounter {
        target: ScopeTarget::Entity(ids[2]),
        counter: engine_schema::CounterId(0),
        delta,
    };
    assert_eq!(sim.contributors(ids[0]), Some(0));
    sim.set_presentation_enabled(true);
    sim.step(&[gate(1)]).unwrap();
    assert_eq!(sim.contributors(ids[0]), Some(1));
    assert!(sim.presentation_events().iter().any(|e| matches!(e,PresentationEvent::Assisted{source,receiver,..} if *source==ids[2] && *receiver==ids[0])));
    assert_eq!(
        sim.counter(ScopeTarget::Entity(ids[2]), engine_schema::CounterId(0)),
        Some(1)
    );
    sim.step(&[gate(-1)]).unwrap();
    assert_eq!(sim.contributors(ids[0]), Some(0));
    assert_eq!(sim.health(ids[1]).unwrap().0, 100);
}

#[test]
fn dense_receivers_yield_under_budget_and_resume_at_the_first_unserved_member() {
    let rules = RELAY
        .replace("Assist.WhileCharging=Fire", "Assist.Interval=3")
        .replace("Assist.Cooldown=9", "")
        .replace("Assist.Depth=2", "Assist.Depth=1")
        .replace("MaxTargets=2", "MaxTargets=1")
        .replace("Abilities=Fire", "OccupiesCell=no\nAbilities=Fire");
    let (mut sim, ids) = setup_at(&rules, true, 6);
    const COUNT: usize = 256;
    let group = (1..COUNT)
        .flat_map(|_| [provider(&sim, ids[0], 6), provider(&sim, ids[2], 5)])
        .collect::<Vec<_>>();
    sim.step(&group).unwrap();
    let receivers: Vec<_> = sim
        .entities()
        .filter(|&id| sim.template(id) == sim.template(ids[0]))
        .collect();
    assert_eq!(receivers.len(), COUNT);
    let skipped: Vec<_> = receivers
        .iter()
        .copied()
        .filter(|&id| sim.contributors(id) == Some(0))
        .collect();
    assert!(
        !skipped.is_empty() && skipped.len() < receivers.len(),
        "skipped={}",
        skipped.len()
    );
    assert!(
        sim.weapon_diagnostics()
            .iter()
            .any(|d| d.kind == WeaponDiagnosticKind::FrameBudget)
    );
    sim.step(&[]).unwrap();
    assert_eq!(sim.contributors(skipped[0]), Some(1));
    assert!(
        receivers
            .iter()
            .any(|&id| sim.contributors(id) == Some(0) && !skipped.contains(&id))
    );
    let mut pending = skipped;
    for _ in 0..8 {
        pending.retain(|&id| sim.contributors(id) != Some(1));
        if pending.is_empty() {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(pending.is_empty(), "starved {} receivers", pending.len());
}
