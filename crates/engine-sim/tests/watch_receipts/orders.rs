// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_sim::{AbilityTarget, EntityId};
use test_support::spawn;

const ORDERS: &str = "
[Entity:Factory]
Abilities=Build,Take
[Entity:Unit]
[Entity:Obstacle]
[Tag:Served]
[Tag:Awarded]
[QueueManager:Q]
Scope=Entity
Capacity=2
ExitOffsets=Offset(1,0)
[Ability:Build]
TriggerMode=Active
QueueManager=Q
ChargeTime=7
ProduceEntity=Unit
CostMode=Prepay
Cost=Money(25)
ProductPlacement=Exit(7,Transfer)
[Ability:Take]
TriggerMode=Active
CastSteps=Capture
[CastStep:Capture]
Input=Entity
Effects=Eff_TransferOwner(Target,CasterHouse)

[Event:Alarm]
Global=yes
Event=OnWatch
Watch.Scope=House
Watch.House=0
Watch.Until=Released
Watch.Limit=1
Condition=Cond_ValueGTE(Counter(OwnerHouse,Signal),1)
Effect=Eff_VisitOwned(OwnerHouse,Factory,Train)
[Effect:Train]
Op=Eff_EnqueueAbility(Target,Build)

[Event:ReleasedUnit]
Global=yes
Event=OnReceipt(Alarm,Released)
Effect=Eff_SetTag(Source,Served,true),Eff_SetTag(Target,Awarded,true)
";

fn factory(ids: &Symbols, house: u32, x: i64) -> Command {
    spawn(ids.template("Factory").unwrap(), house, x, 3)
}

fn manual(ids: &Symbols, producer: EntityId) -> Command {
    Command::RequestAbility {
        house: HouseId(0),
        caster: producer.into(),
        ability: ids.ability("Build").unwrap(),
    }
}

fn units(sim: &Sim, ids: &Symbols) -> Vec<EntityId> {
    sim.entities()
        .filter(|&e| sim.template(e) == ids.template("Unit"))
        .collect()
}

fn tagged(sim: &Sim, ids: &Symbols, entity: EntityId, name: &str) -> bool {
    sim.has_tag(ScopeTarget::Entity(entity), ids.tag(name).unwrap())
}

#[test]
fn older_identical_order_and_a_blocked_exit_cannot_claim_the_alarm() {
    let (mut sim, ids) = fixture(ORDERS);
    sim.step(&[factory(&ids, 0, 3)]).unwrap();
    let producer = sim.entities().next().unwrap();
    sim.step(&[manual(&ids, producer)]).unwrap();
    raise_once(&mut sim, &ids);
    let queue = sim.production_queue(producer);
    assert_eq!(queue.len(), 2);
    assert_ne!(queue[0].id, queue[1].id);
    assert_eq!(read(&sim, &ids, 0, "Money"), 50);
    advance(&mut sim, 32);
    assert_eq!(sim.production_queue(producer)[0].id, queue[1].id);
    assert_eq!(sim.releasing_product(producer), ids.template("Unit"));
    assert_eq!(stages(&sim, &ids, 0), [1, 0, 0, 0, 0, 0]);
    let earlier = units(&sim, &ids);
    assert_eq!(earlier.len(), 1);
    assert!(!tagged(&sim, &ids, earlier[0], "Awarded"));
    sim.step(&[Command::Despawn { entity: earlier[0] }])
        .unwrap();
    advance(&mut sim, 6);
    assert_eq!(stages(&sim, &ids, 0), [1, 1, 1, 0, 0, 0]);
    let children = units(&sim, &ids);
    assert_eq!(children.len(), 1);
    assert!(tagged(&sim, &ids, children[0], "Awarded"));
    assert!(tagged(&sim, &ids, producer, "Served"));
    assert!(sim.production_queue_is_empty(producer));
    assert_eq!(read(&sim, &ids, 0, "Money"), 50);
}

#[test]
fn visit_owned_uses_the_first_legal_factory_and_does_not_order_at_all_of_them() {
    let (mut sim, ids) = fixture(&ORDERS.replace("Capacity=2", "Capacity=1"));
    sim.step(&[
        factory(&ids, 0, 1),
        factory(&ids, 0, 5),
        factory(&ids, 0, 9),
        factory(&ids, 1, 12),
    ])
    .unwrap();
    let sites: Vec<_> = sim.entities().collect();
    sim.step(&[manual(&ids, sites[0])]).unwrap();
    raise_once(&mut sim, &ids);
    assert_eq!(sim.production_queue(sites[0]).len(), 1);
    assert_eq!(sim.production_queue(sites[1]).len(), 1);
    assert!(sim.production_queue_is_empty(sites[2]));
    assert!(sim.production_queue_is_empty(sites[3]));
    advance(&mut sim, 24);
    assert_eq!(read(&sim, &ids, 0, "Money"), 50);
    assert_eq!(read(&sim, &ids, 1, "Money"), 100);
    assert_eq!(stages(&sim, &ids, 0), [1, 1, 1, 0, 0, 0]);
    assert_eq!(stages(&sim, &ids, 1), [0; 6]);
    assert_eq!(units(&sim, &ids).len(), 2);
    assert!(!tagged(&sim, &ids, sites[0], "Served"));
    assert!(tagged(&sim, &ids, sites[1], "Served"));
}

#[test]
fn full_lane_rejects_without_adoption_or_debit() {
    let (mut sim, ids) = fixture(&ORDERS.replace("Capacity=2", "Capacity=1"));
    sim.step(&[factory(&ids, 0, 3)]).unwrap();
    let producer = sim.entities().next().unwrap();
    sim.step(&[manual(&ids, producer)]).unwrap();
    raise_once(&mut sim, &ids);
    advance(&mut sim, 24);
    assert_eq!(read(&sim, &ids, 0, "Money"), 75);
    assert_eq!(units(&sim, &ids).len(), 1);
    assert_eq!(stages(&sim, &ids, 0), [0, 0, 0, 0, 0, 1]);
}

#[test]
fn cancelled_queued_cast_releases_both_owners_and_does_not_follow_reuse() {
    let (mut sim, ids) = fixture(ORDERS);
    sim.step(&[
        factory(&ids, 0, 3),
        spawn(ids.template("Obstacle").unwrap(), 0, 4, 3),
    ])
    .unwrap();
    let actors: Vec<_> = sim.entities().collect();
    raise_once(&mut sim, &ids);
    advance(&mut sim, 20);
    let producer = actors[0];
    let order = sim.production_queue(producer)[0].id;
    assert_eq!(sim.releasing_product(producer), ids.template("Unit"));
    sim.step(&[Command::CancelOperation {
        house: HouseId(0),
        operation: OperationId::EntityProduction {
            entity: producer,
            order,
        },
    }])
    .unwrap();
    assert_eq!(read(&sim, &ids, 0, "Money"), 100);
    sim.step(&[
        Command::Despawn { entity: actors[1] },
        manual(&ids, producer),
    ])
    .unwrap();
    advance(&mut sim, 24);
    assert_eq!(read(&sim, &ids, 0, "Money"), 75);
    assert_eq!(units(&sim, &ids).len(), 1);
    assert_eq!(stages(&sim, &ids, 0), [1, 0, 0, 1, 0, 0]);
}

#[test]
fn loss_of_a_local_factory_fails_but_the_same_house_order_can_change_executor() {
    for shared in [false, true] {
        let ini = if shared {
            ORDERS.replace("Scope=Entity", "Scope=House")
        } else {
            ORDERS.to_owned()
        };
        let (mut sim, ids) = fixture(&ini);
        sim.step(&[factory(&ids, 0, 3), factory(&ids, 0, 8)])
            .unwrap();
        let sites: Vec<_> = sim.entities().collect();
        raise_once(&mut sim, &ids);
        let order = sim.production_queue(sites[0])[0].id;
        sim.step(&[Command::Despawn { entity: sites[0] }]).unwrap();
        if shared {
            assert_eq!(sim.production_queue(sites[1])[0].id, order);
        }
        advance(&mut sim, 24);
        if shared {
            assert_eq!(units(&sim, &ids).len(), 1);
            assert!(tagged(&sim, &ids, sites[1], "Served"));
            assert_eq!(stages(&sim, &ids, 0), [1, 1, 1, 0, 0, 0]);
        } else {
            assert!(units(&sim, &ids).is_empty());
            assert_eq!(stages(&sim, &ids, 0), [1, 0, 0, 0, 1, 0]);
        }
    }
}

#[test]
fn paid_release_moves_to_captor_without_transferring_the_original_reward() {
    for scope in ["Entity", "House"] {
        let (mut sim, ids) = fixture(&ORDERS.replace("Scope=Entity", &format!("Scope={scope}")));
        sim.step(&[factory(&ids, 0, 3), factory(&ids, 1, 8)])
            .unwrap();
        let sites: Vec<_> = sim.entities().collect();
        raise_once(&mut sim, &ids);
        for _ in 0..10 {
            if sim.releasing_product(sites[0]).is_some() {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.releasing_product(sites[0]), ids.template("Unit"));
        let order = sim.production_queue(sites[0])[0];
        let caster = sites[1].into();
        let house = HouseId(1);
        sim.step(&[Command::RequestAbility {
            house,
            caster,
            ability: ids.ability("Take").unwrap(),
        }])
        .unwrap();
        let cast = sim.cast_sessions(caster)[0].id;
        sim.step(&[Command::SelectAbilityTarget {
            house,
            caster,
            cast,
            stage: 0,
            attempt: 0,
            target: AbilityTarget::Entity(sites[0]),
        }])
        .unwrap();
        let acquired = sim.production_queue(sites[0])[0];
        assert_eq!(acquired.id, order.id);
        assert_eq!(acquired.initiator_house, house);
        assert_eq!(acquired.due_frame, order.due_frame);
        advance(&mut sim, 18);
        let births = units(&sim, &ids);
        assert_eq!(births.len(), 1);
        assert_eq!(sim.owner(births[0]), Some(house));
        assert_eq!(read(&sim, &ids, 0, "Money"), 75);
        assert_eq!(read(&sim, &ids, 1, "Money"), 100);
        assert_eq!(stages(&sim, &ids, 0), [1, 0, 0, 1, 0, 0]);
        assert_eq!(stages(&sim, &ids, 1), [0; 6]);
    }
}
