// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::test_support as pr3_support;

use engine_sim::{Command, HouseId, ScopeTarget, UiQueueRef};
use pr3_support::{setup, spawn};

#[test]
fn one_entity_runs_independent_queue_managers_and_scopes() {
    for (scope_a, scope_b) in [
        ("Entity", "Entity"),
        ("Entity", "House"),
        ("House", "House"),
    ] {
        let ini = format!(
            "[Counter:Wallet]\nScope=House\nMin=0\nMax=100\nInitial=100\n\
[Counter:DoneA]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Counter:DoneB]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
[Entity:Lab]\nAbilities=ResearchA,ResearchB\n\
[QueueManager:QA]\nScope={scope_a}\nMode=SingleThread\nCapacity=1\n\
[QueueManager:QB]\nScope={scope_b}\nMode=SingleThread\nCapacity=1\n\
[Ability:ResearchA]\nTriggerMode=Active\nQueueManager=QA\nChargeTime=5\nCostMode=Prepay\nCost=Wallet(10)\nEffects=Eff_AddCounter(OwnerHouse,DoneA,1)\n\
[Ability:ResearchB]\nTriggerMode=Active\nQueueManager=QB\nChargeTime=5\nCostMode=Prepay\nCost=Wallet(20)\nEffects=Eff_AddCounter(OwnerHouse,DoneB,1)\n"
        );
        let compiled = engine_schema::compile_ini("queue-managers.ini", &ini).unwrap();
        let manager_a = compiled.rules.abilities
            [compiled.symbols.ability("ResearchA").unwrap().0 as usize]
            .queue_manager
            .unwrap();
        let manager_b = compiled.rules.abilities
            [compiled.symbols.ability("ResearchB").unwrap().0 as usize]
            .queue_manager
            .unwrap();
        let (mut sim, symbols) = setup(&ini);
        let lab = symbols.template("Lab").unwrap();
        let a = symbols.ability("ResearchA").unwrap();
        let b = symbols.ability("ResearchB").unwrap();
        let money = symbols.counter("Wallet").unwrap();
        let done_a = symbols.counter("DoneA").unwrap();
        let done_b = symbols.counter("DoneB").unwrap();
        sim.step(&[spawn(lab, 0, 1, 1)]).unwrap();
        let actor = sim.entities().next().unwrap();
        sim.step(&[
            Command::RequestAbility {
                house: HouseId(0),
                caster: actor,
                ability: a,
            },
            Command::RequestAbility {
                house: HouseId(0),
                caster: actor,
                ability: b,
            },
        ])
        .unwrap();
        let key = |scope, manager| {
            if scope == "Entity" {
                UiQueueRef::Entity {
                    entity: actor,
                    manager,
                }
            } else {
                UiQueueRef::House { manager }
            }
        };
        let qa = sim
            .observe_production(HouseId(0), key(scope_a, manager_a))
            .unwrap();
        let qb = sim
            .observe_production(HouseId(0), key(scope_b, manager_b))
            .unwrap();
        assert_eq!(qa.orders.len(), 1, "{scope_a}/{scope_b}");
        assert_eq!(qb.orders.len(), 1, "{scope_a}/{scope_b}");
        assert_ne!(qa.orders[0].id, qb.orders[0].id);
        assert_eq!(qa.orders[0].ability, a);
        assert_eq!(qb.orders[0].ability, b);
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(70));
        for _ in 0..10 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done_a), Some(1));
        assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done_b), Some(1));
        assert!(
            sim.observe_production(HouseId(0), key(scope_a, manager_a))
                .unwrap()
                .orders
                .is_empty()
        );
        assert!(
            sim.observe_production(HouseId(0), key(scope_b, manager_b))
                .unwrap()
                .orders
                .is_empty()
        );
    }
}
