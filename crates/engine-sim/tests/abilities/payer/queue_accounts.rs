// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{position, try_sim};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, ScopeTarget};

#[test]
fn shared_parallel_queue_wakes_only_credited_payer_and_preserves_hold() {
    let ini = "\
[Counter:Money]\nScope=Entity\nMin=0\nMax=100\nInitial=0\n\
[Entity:Factory]\nAbilities=Build\nCounters=Money\n\
[Entity:Unit]\n\
[QueueManager:Q]\nScope=House\nConcurrency=2\nCapacity=2\nExitOffsets=Offset(1,0)\n\
[Ability:Build]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=4\nCostMode=DuringCharge\nCost=Money(40)\nProduceEntity=Unit\n";
    let compiled = compile_ini("shared-payer-queue.ini", ini).unwrap();
    let factory = compiled.symbols.template("Factory").unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let ability = compiled.symbols.ability("Build").unwrap();
    let manager = compiled.rules.abilities[ability.0 as usize]
        .queue_manager
        .unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let mut sim = try_sim(compiled.rules).unwrap();
    sim.step(&[
        Command::Spawn {
            template: factory,
            house: HouseId(0),
            position: position(1, 1),
        },
        Command::Spawn {
            template: factory,
            house: HouseId(0),
            position: position(4, 1),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let request = |caster: engine_sim::EntityId| Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    };
    let first = sim
        .step_with_ability_receipts(&[request(ids[0])])
        .unwrap()
        .1
        .single(0);
    let second = sim
        .step_with_ability_receipts(&[request(ids[1])])
        .unwrap()
        .1
        .single(0);
    let first = first.expect("first order admitted");
    let second = second.expect("second order admitted");
    assert_ne!(first, second);
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    let queue = sim.house_production_queue(HouseId(0), manager);
    assert_eq!(queue.len(), 2);
    assert_eq!(queue[0].payer, Some(ScopeTarget::Entity(ids[0])));
    assert_eq!(queue[1].payer, Some(ScopeTarget::Entity(ids[1])));
    sim.step(&[Command::SetOperationHold {
        house: HouseId(0),
        operation: first,
        held: true,
    }])
    .unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(ids[1]),
        counter: money,
        delta: 40,
    }])
    .unwrap();
    for _ in 0..12 {
        if sim
            .observe_production_operation(HouseId(0), second)
            .is_none()
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(
        sim.observe_production_operation(HouseId(0), second)
            .is_none()
    );
    assert!(
        sim.observe_production_operation(HouseId(0), first)
            .unwrap()
            .held
    );
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), money), Some(0));
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[1]), money), Some(0));
    assert_eq!(
        sim.entities()
            .filter(|&id| sim.template(id) == Some(unit))
            .count(),
        1
    );
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(ids[0]),
        counter: money,
        delta: 40,
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert!(
        sim.observe_production_operation(HouseId(0), first)
            .unwrap()
            .held
    );
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), money), Some(40));
    sim.step(&[Command::SetOperationHold {
        house: HouseId(0),
        operation: first,
        held: false,
    }])
    .unwrap();
    for _ in 0..12 {
        if sim
            .observe_production_operation(HouseId(0), first)
            .is_none()
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(
        sim.observe_production_operation(HouseId(0), first)
            .is_none()
    );
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[0]), money), Some(0));
    assert_eq!(
        sim.entities()
            .filter(|&id| sim.template(id) == Some(unit))
            .count(),
        2
    );
}

#[test]
fn shared_queue_cancels_when_original_entity_payer_dies_or_changes_owner() {
    for transfer in [false, true] {
        let ini = "\
[Counter:Money]\nScope=Entity\nMin=0\nMax=100\nInitial=100\n\
[Entity:Factory]\nCounters=Money\nAbilities=Build\n\
[Entity:Unit]\n\
[Entity:Captor]\nAbilities=Capture\n\
[QueueManager:Q]\nScope=House\nCapacity=2\nExitOffsets=Offset(1,0)\n\
[Ability:Build]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=50\nCostMode=Prepay\nCost=Money(30)\nProduceEntity=Unit\n\
[Ability:Capture]\nTriggerMode=Active\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_TransferOwner(Target,CasterHouse)\n";
        let compiled = compile_ini("payer-loss.ini", ini).unwrap();
        let factory = compiled.symbols.template("Factory").unwrap();
        let captor = compiled.symbols.template("Captor").unwrap();
        let unit = compiled.symbols.template("Unit").unwrap();
        let build = compiled.symbols.ability("Build").unwrap();
        let capture = compiled.symbols.ability("Capture").unwrap();
        let manager = compiled.rules.abilities[build.0 as usize]
            .queue_manager
            .unwrap();
        let money = compiled.symbols.counter("Money").unwrap();
        let mut sim = try_sim(compiled.rules).unwrap();
        sim.step(&[
            Command::Spawn {
                template: factory,
                house: HouseId(0),
                position: position(1, 1),
            },
            Command::Spawn {
                template: factory,
                house: HouseId(0),
                position: position(4, 1),
            },
            Command::Spawn {
                template: captor,
                house: HouseId(1),
                position: position(6, 1),
            },
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let payer = ids[0];
        let fallback = ids[1];
        let operation = sim
            .step_with_ability_receipts(&[Command::RequestAbility {
                house: HouseId(0),
                caster: payer.into(),
                ability: build,
            }])
            .unwrap()
            .1
            .single(0);
        let operation = operation.unwrap();
        assert_eq!(sim.counter(ScopeTarget::Entity(payer), money), Some(70));
        assert_eq!(sim.counter(ScopeTarget::Entity(fallback), money), Some(100));
        let order = sim.house_production_queue(HouseId(0), manager)[0];
        assert_eq!(order.initiator_house, HouseId(0));
        assert_eq!(order.payer, Some(ScopeTarget::Entity(payer)));
        if transfer {
            sim.step(&[Command::RequestAbility {
                house: HouseId(1),
                caster: ids[2].into(),
                ability: capture,
            }])
            .unwrap();
            let cast = sim.cast_sessions(ids[2]).into_iter().next().unwrap().id;
            sim.step(&[Command::SelectAbilityTarget {
                stage: 0,
                attempt: 0,
                house: HouseId(1),
                caster: ids[2].into(),
                cast,
                target: engine_sim::AbilityTarget::Entity(payer),
            }])
            .unwrap();
            assert_eq!(sim.owner(payer), Some(HouseId(1)));
            assert_eq!(
                sim.counter(ScopeTarget::Entity(payer), money),
                Some(100),
                "refund stays on original entity"
            );
        } else {
            sim.step(&[Command::Despawn { entity: payer }]).unwrap();
            sim.step(&[Command::Spawn {
                template: factory,
                house: HouseId(0),
                position: position(1, 1),
            }])
            .unwrap();
            let replacement = sim
                .entities()
                .find(|&id| sim.position(id) == Some(position(1, 1)))
                .unwrap();
            assert_ne!(replacement, payer);
            assert_eq!(
                sim.counter(ScopeTarget::Entity(replacement), money),
                Some(100),
                "replacement must not receive the old refund"
            );
        }
        assert!(
            sim.observe_production_operation(HouseId(0), operation)
                .is_none()
        );
        assert!(sim.house_production_queue(HouseId(0), manager).is_empty());
        assert_eq!(sim.counter(ScopeTarget::Entity(fallback), money), Some(100));
        for _ in 0..55 {
            sim.step(&[]).unwrap();
        }
        assert!(!sim.entities().any(|id| sim.template(id) == Some(unit)));
    }
}

#[test]
fn shared_queue_handover_keeps_the_living_original_entity_payer() {
    let ini = "\
[Tag:HostTag]\n\
[Counter:Money]\nScope=Entity\nMin=0\nMax=100\nInitial=100\n\
[Counter:Enter]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Entity:Factory]\nCounters=Money,Enter\nAbilities=Build\nEvents=EnterEvent\n\
[Entity:Host]\nTags=HostTag\nContainer.Capacity=1\n\
[Entity:Unit]\n\
[SearchArea:HostArea]\nRadius=3\nMaxTargets=1\nIndexTag=HostTag\n\
[Effect:Load]\nOp=Eff_EnterContainer(Self,Target)\n\
[Event:EnterEvent]\nEvent=OnCounterChanged(Enter)\nEffect=Eff_SearchArea(Self,HostArea,Load)\n\
[QueueManager:Q]\nScope=House\nCapacity=1\nExitOffsets=Offset(1,0)\n\
[Ability:Build]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=8\nCostMode=DuringCharge\nCost=Money(40)\nProduceEntity=Unit\n";
    let compiled = compile_ini("payer-handover.ini", ini).unwrap();
    let factory = compiled.symbols.template("Factory").unwrap();
    let host = compiled.symbols.template("Host").unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let ability = compiled.symbols.ability("Build").unwrap();
    let manager = compiled.rules.abilities[ability.0 as usize]
        .queue_manager
        .unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let enter = compiled.symbols.counter("Enter").unwrap();
    let mut sim = try_sim(compiled.rules).unwrap();
    sim.step(&[
        Command::Spawn {
            template: factory,
            house: HouseId(0),
            position: position(1, 1),
        },
        Command::Spawn {
            template: factory,
            house: HouseId(0),
            position: position(5, 1),
        },
        Command::Spawn {
            template: host,
            house: HouseId(0),
            position: position(2, 1),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let payer = ids[0];
    let replacement_factory = ids[1];
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: payer.into(),
        ability,
    }])
    .unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(payer),
        counter: enter,
        delta: 1,
    }])
    .unwrap();
    assert!(sim.is_alive(payer));
    assert!(sim.position(payer).is_none());
    let orders = sim.house_production_queue(HouseId(0), manager);
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0].payer, Some(ScopeTarget::Entity(payer)));
    for _ in 0..15 {
        if sim.entities().any(|id| sim.template(id) == Some(unit)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let product = sim
        .entities()
        .find(|&id| sim.template(id) == Some(unit))
        .expect("replacement factory completes order");
    assert_eq!(sim.position(product), Some(position(6, 1)));
    assert_eq!(sim.counter(ScopeTarget::Entity(payer), money), Some(60));
    assert_eq!(
        sim.counter(ScopeTarget::Entity(replacement_factory), money),
        Some(100)
    );
    assert!(sim.house_production_queue(HouseId(0), manager).is_empty());
}
