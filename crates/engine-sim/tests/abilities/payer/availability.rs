// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{position, try_sim};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, ScopeTarget};

#[test]
fn missing_entity_counter_mount_reports_template_and_ability_at_initialization() {
    for entry in ["direct", "queue", "weapon"] {
        let (mount, operation) = match entry {
            "direct" => (
                "Abilities=Act\n",
                "Effects=Eff_AddCounter(OwnerHouse,Done,1)\n",
            ),
            "queue" => ("Abilities=Act\n", "QueueManager=Q\nProduceEntity=Unit\n"),
            _ => ("Abilities=Act\n", "Effects=Eff_DealDamage(Target,1)\n"),
        };
        let trigger = if entry == "weapon" { "Auto" } else { "Active" };
        let search = if entry == "weapon" {
            "SearchArea=Aim\n"
        } else {
            ""
        };
        let mode = if entry == "weapon" {
            "PayOnCast"
        } else {
            "Prepay"
        };
        let ini = format!(
            "[Counter:Money]\nScope=Entity\nMin=0\nMax=100\nInitial=50\n\
[Counter:Done]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Actor]\n{mount}\
[Entity:Unit]\n\
[SearchArea:Aim]\nRadius=4\n\
[QueueManager:Q]\nScope=Entity\nMode=SingleThread\nCapacity=1\nExitOffsets=Offset(1,0)\n\
[Ability:Act]\n{search}TriggerMode={trigger}\nCooldown=10\nCostMode={mode}\nCost=Money(30)\n{operation}"
        );
        let compiled = compile_ini("unmounted-payer.ini", &ini).unwrap();
        let actor = compiled.symbols.template("Actor").unwrap();
        let ability = compiled.symbols.ability("Act").unwrap();
        let error = try_sim(compiled.rules)
            .err()
            .expect("entity payer must be explicitly mounted");
        assert!(error.details.iter().any(|detail| {
            detail.subject == engine_sim::RuntimeUnsupported::Entity(actor)
                && matches!(detail.reason, engine_sim::RuntimeUnsupportedReason::Ability(id, field)
                    if id == ability && field.contains("Cost"))
        }), "{entry}: {error:?}");
    }
}

#[test]
fn direct_affordability_projects_prepaid_account_and_minimum_without_mutation() {
    for scope in ["House", "Entity"] {
        for mode in ["Prepay", "DuringCharge", "PayOnCast"] {
            let mount = if scope == "Entity" {
                "Counters=Money\n"
            } else {
                ""
            };
            let ini = format!(
                "[Counter:Money]\nScope={scope}\nMin=20\nMax=100\nInitial=45\n\
[Counter:Done]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Actor]\nAbilities=Act\n{mount}\
[Ability:Act]\nTriggerMode=Active\nChargeTime=4\nCostMode={mode}\nCost=Money(30)\nEffects=Eff_AddCounter(OwnerHouse,Done,1)\n"
            );
            let compiled = compile_ini("affordability-view.ini", &ini).unwrap();
            let actor_type = compiled.symbols.template("Actor").unwrap();
            let ability = compiled.symbols.ability("Act").unwrap();
            let money = compiled.symbols.counter("Money").unwrap();
            let mut sim = try_sim(compiled.rules).unwrap();
            sim.step(&[Command::Spawn {
                template: actor_type,
                house: HouseId(0),
                position: position(1, 1),
            }])
            .unwrap();
            let actor = sim.entities().next().unwrap();
            let account = if scope == "House" {
                ScopeTarget::House(HouseId(0))
            } else {
                ScopeTarget::Entity(actor)
            };
            let hash = sim.state_hash();
            let view = sim.observe_ability(HouseId(0), actor, ability).unwrap();
            assert_eq!(view.upfront_affordable, mode != "Prepay", "{scope} {mode}");
            assert_eq!(sim.state_hash(), hash, "observation changes no state");
            sim.step(&[Command::AddCounter {
                target: account,
                counter: money,
                delta: 5,
            }])
            .unwrap();
            assert!(
                sim.observe_ability(HouseId(0), actor, ability)
                    .unwrap()
                    .upfront_affordable,
                "{scope} {mode}"
            );
        }
    }
}
