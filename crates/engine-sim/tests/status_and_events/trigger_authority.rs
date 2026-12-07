// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::test_support as pr3_support;

use engine_sim::{
    AbilityDiagnosticKind, AbilityTarget, CastPhase, Command, HouseId, OperationId, ScopeTarget,
};
use pr3_support::{setup, spawn};

#[test]
fn weapon_charge_does_not_block_same_manual_ability_or_its_target_selection() {
    let ini = "\
[Counter:Wallet]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Entity:Shooter]\nAbilities=Shared\nWeapons.Slots=Gun\n\
[Entity:Target]\nVitality.MaxHP=100\n\
[SearchArea:Aim]\nRadius=5\n\
[WeaponSlot:Gun]\nAbility=Shared\nSearchArea=Aim\n\
[Ability:Shared]\nTriggerMode=Active\nChargeTime=10\nCooldown=100\nCostMode=Prepay\nCost=Wallet(10)\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_DealDamage(Target,10)\n";
    let (mut sim, symbols) = setup(ini);
    let ability = symbols.ability("Shared").unwrap();
    let wallet = symbols.counter("Wallet").unwrap();
    sim.step(&[
        spawn(symbols.template("Shooter").unwrap(), 0, 1, 1),
        spawn(symbols.template("Target").unwrap(), 1, 3, 1),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let weapon = sim.cast_sessions(ids[0])[0].id;
    let button = sim.observe_ability(HouseId(0), ids[0], ability).unwrap();
    assert!(!button.busy);
    assert!(button.cast.is_none());
    let request = Command::RequestAbility {
        house: HouseId(0),
        caster: ids[0],
        ability,
    };
    let (_, manual) = sim
        .step_with_ability_receipt(std::slice::from_ref(&request))
        .unwrap();
    let Some(OperationId::EntityCast { cast: manual, .. }) = manual else {
        panic!("manual ability must be admitted while weapon charges")
    };
    assert_ne!(manual, weapon);
    assert_eq!(sim.cast_sessions(ids[0]).len(), 2);
    let button = sim.observe_ability(HouseId(0), ids[0], ability).unwrap();
    assert!(button.busy);
    assert_eq!(button.cast, Some(manual));
    assert!(
        sim.step_with_ability_receipt(&[request])
            .unwrap()
            .1
            .is_none()
    );
    assert!(
        sim.ability_diagnostics()
            .iter()
            .any(|d| d.kind == AbilityDiagnosticKind::Busy)
    );
    for _ in 0..15 {
        if sim
            .cast_session(ids[0], manual)
            .is_some_and(|s| s.phase == CastPhase::WaitingForTarget)
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    sim.step(&[Command::SelectAbilityTarget {
        house: HouseId(0),
        caster: ids[0],
        cast: manual,
        target: AbilityTarget::Entity(ids[1]),
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(ids[1]), Some((80, 100)));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), wallet),
        Some(80)
    );
}

#[test]
fn automatic_casts_reject_manual_targets_but_accept_hold_and_cancel() {
    for entry in ["auto", "enqueue", "weapon"] {
        let trigger = match entry {
            "auto" => "TriggerMode=Auto\n",
            "weapon" => "TriggerMode=Auto\n",
            _ => "",
        };
        let queue = if entry == "weapon" {
            ""
        } else {
            "QueueManager=Q\n"
        };
        let events = if entry == "enqueue" {
            "Disable,Start"
        } else {
            "Disable"
        };
        let weapons = if entry == "weapon" {
            "Weapons.Slots=Gun\n"
        } else {
            ""
        };
        let mounted = if entry == "weapon" {
            ""
        } else {
            "Abilities=Shared\n"
        };
        let ini = format!(
            "\
[Tag:Enabled]\n[Tag:Candidate]\n[Tag:Chosen]\n\
[Counter:Wallet]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Entity:Actor]\n{mounted}Counters=Switch\nTags=Enabled\nEvents={events}\n{weapons}\
[Entity:Target]\n\
[Entity:Enemy]\nVitality.MaxHP=100\n\
[Event:Disable]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_SetTag(Self,Enabled,false)\n\
[Event:Start]\nEvent=OnSpawn\nEffect=Eff_EnqueueAbility(Self,Shared)\n\
[SearchArea:Find]\nRadius=5\nIndexTag=Candidate\n\
[SearchArea:Aim]\nRadius=5\n\
[WeaponSlot:Gun]\nAbility=Shared\nSearchArea=Aim\n\
[QueueManager:Q]\nScope=Entity\nMode=SingleThread\nCapacity=1\n\
[Ability:Shared]\n{trigger}{queue}ChargeTime=3\nStartCondition=Cond_HasTag(Self,Enabled)\nCostMode=Prepay\nCost=Wallet(10)\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nAutoSearchArea=Find\nEffects=Eff_SetTag(Target,Chosen,true)\n"
        );
        let (mut sim, symbols) = setup(&ini);
        sim.step(&[
            spawn(symbols.template("Actor").unwrap(), 0, 1, 1),
            spawn(symbols.template("Target").unwrap(), 0, 2, 1),
            spawn(symbols.template("Enemy").unwrap(), 1, 3, 1),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        for _ in 0..12 {
            if sim
                .cast_sessions(ids[0])
                .iter()
                .any(|s| s.phase == CastPhase::Resolving)
            {
                break;
            }
            sim.step(&[]).unwrap();
        }
        let session = sim.cast_sessions(ids[0]).into_iter().next().expect(entry);
        assert_eq!(session.phase, CastPhase::Resolving, "{entry}");
        let operation = if entry == "weapon" {
            OperationId::EntityCast {
                entity: ids[0],
                cast: session.id,
            }
        } else {
            OperationId::EntityProduction {
                entity: ids[0],
                order: sim.production_queue(ids[0])[0].id,
            }
        };
        sim.step(&[Command::SelectAbilityTarget {
            house: HouseId(0),
            caster: ids[0],
            cast: session.id,
            target: AbilityTarget::Entity(ids[1]),
        }])
        .unwrap();
        assert!(
            sim.ability_diagnostics()
                .iter()
                .any(|d| d.kind == AbilityDiagnosticKind::InvalidTarget),
            "{entry}"
        );
        assert!(
            sim.cast_session(ids[0], session.id)
                .unwrap()
                .selected
                .is_none(),
            "{entry}"
        );
        assert!(!sim.has_tag(ScopeTarget::Entity(ids[1]), symbols.tag("Chosen").unwrap()));
        sim.step(&[Command::SetProductionHold {
            house: HouseId(0),
            operation,
            held: true,
        }])
        .unwrap();
        for _ in 0..3 {
            sim.step(&[]).unwrap();
        }
        assert!(sim.cast_session(ids[0], session.id).is_some(), "{entry}");
        sim.step(&[
            Command::AddCounter {
                target: ScopeTarget::Entity(ids[0]),
                counter: symbols.counter("Switch").unwrap(),
                delta: 1,
            },
            Command::CancelOperation {
                house: HouseId(0),
                operation,
            },
        ])
        .unwrap();
        assert!(sim.cast_session(ids[0], session.id).is_none(), "{entry}");
        assert_eq!(
            sim.counter(
                ScopeTarget::House(HouseId(0)),
                symbols.counter("Wallet").unwrap()
            ),
            Some(100),
            "{entry}"
        );
    }
}
