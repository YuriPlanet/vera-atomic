// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn money(sim: &Sim, ids: &Symbols, house: u32) -> i64 {
    sim.counter(
        ScopeTarget::House(HouseId(house)),
        ids.counter("Credits").unwrap(),
    )
    .unwrap()
}
fn change(ids: &Symbols, key: &str, delta: i64) -> Command {
    Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: ids.counter(key).unwrap(),
        delta,
    }
}
fn two_pads() -> String {
    RULES
        .replace(
            "Offset(1,0),Offset(-1,0),Offset(0,1)",
            "Offset(1,0),Offset(-1,0)",
        )
        .replace("Capacity=3", "Capacity=1")
}
fn with_cost(ini: &str, amount: i64) -> String {
    ini.replace(
        "QueueManager=Wing",
        &format!("QueueManager=Wing\nCostMode=Prepay\nCost=Credits({amount})"),
    )
}
fn visible() -> String {
    RULES.replace("Service.OffMap=yes", "Service.OffMap=no")
}
fn at(sim: &Sim, ids: &Symbols, x: i32, y: i32) -> Option<EntityId> {
    drones(sim, ids).into_iter().find(|&id| {
        sim.spatial_pose(id)
            .is_some_and(|p| p.position == position(x, y))
    })
}
#[test]
fn staggered_losses_do_not_replenish_the_first_free_pad() {
    let (mut sim, ids) = configured(&visible());
    let factory = spawn(&mut sim, &ids, "Platform", 0, 4, 4);
    let last = at(&sim, &ids, 4, 5).unwrap();
    let first = at(&sim, &ids, 5, 4).unwrap();
    simulate_to(&mut sim, 99);
    sim.step(&[Command::Despawn { entity: last }]).unwrap();
    simulate_to(&mut sim, 119);
    sim.step(&[Command::Despawn { entity: first }]).unwrap();
    simulate_to(&mut sim, 699);
    assert_eq!(drones(&sim, &ids).len(), 1);
    sim.step(&[]).unwrap();
    assert_ne!(at(&sim, &ids, 4, 5).unwrap(), last);
    assert_eq!(at(&sim, &ids, 5, 4), None);
    simulate_to(&mut sim, 719);
    assert_eq!(drones(&sim, &ids).len(), 2);
    sim.step(&[]).unwrap();
    assert_ne!(at(&sim, &ids, 5, 4).unwrap(), first);
    assert_eq!(money(&sim, &ids, 0), 100);
    assert!(sim.production_queue(factory).is_empty());
}

#[test]
fn off_map_birth_signals_once_without_scouting() {
    let ini = RULES.replace(
        "Events=Replenish,HurtEvent,Fired",
        "Events=Replenish,HurtEvent,Fired,Born,Made",
    ) + "\n[FogOfWar]\nEnabled=yes\nMode=ShroudAndFog\n[Event:Born]\nEvent=OnSpawn\nEffect=Eff_AddCounter(OwnerHouse,Shots,1)\n[Event:Made]\nEvent=OnProducedFromFactory\nEffect=Eff_AddCounter(OwnerHouse,Credits,1)\n";
    let (mut sim, ids) = configured(&ini);
    spawn(&mut sim, &ids, "Platform", 0, 4, 4);
    simulate_to(&mut sim, 100);
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(0)),
            ids.counter("Shots").unwrap()
        ),
        Some(3)
    );
    assert_eq!(money(&sim, &ids, 0), 103);
    assert_eq!(
        sim.fog_at(HouseId(0), CellCoord { x: 6, y: 4 }),
        Some(engine_sim::FogCell::Unexplored)
    );
}
#[test]
fn both_dependencies_and_payment_are_rechecked_per_slot() {
    let ini = with_cost(&two_pads(), 100).replace(
        "QueueManager=Wing",
        "QueueManager=Wing\nStartCondition=Cond_ValueGTE(Counter(OwnerHouse,Shots),1)",
    );
    let (mut sim, ids) = configured(&ini);
    let host = spawn(&mut sim, &ids, "Platform", 0, 4, 4);
    simulate_to(&mut sim, 30);
    assert!(drones(&sim, &ids).is_empty());
    assert_eq!(money(&sim, &ids, 0), 100);
    sim.step(&[change(&ids, "Shots", 1), change(&ids, "Credits", -10)])
        .unwrap();
    assert!(drones(&sim, &ids).is_empty());
    assert_eq!(money(&sim, &ids, 0), 90);
    sim.step(&[change(&ids, "Credits", 5), change(&ids, "Credits", 5)])
        .unwrap();
    assert_eq!(drones(&sim, &ids).len(), 1);
    assert_eq!(money(&sim, &ids, 0), 0);
    simulate_to(&mut sim, 40);
    sim.step(&[change(&ids, "Credits", 100)]).unwrap();
    assert_eq!(drones(&sim, &ids).len(), 2);
    assert_eq!(money(&sim, &ids, 0), 0);
    assert!(sim.production_queue(host).is_empty());
}
fn queued() -> String {
    with_cost(&two_pads(), 30)
        .replace(
            "Service.VacancyDelay=600",
            "Service.VacancyDelay=600\nService.QueueVacancies=yes",
        )
        .replace("QueueManager=Wing", "QueueManager=Wing\nChargeTime=10")
}
#[test]
fn two_slots_share_one_workstation_and_a_single_escrow_each() {
    let (mut sim, ids) = configured(&queued());
    let f = spawn(&mut sim, &ids, "Platform", 0, 4, 4);
    assert_eq!(sim.production_queue(f).len(), 1);
    assert_eq!(money(&sim, &ids, 0), 70);
    simulate_to(&mut sim, 10);
    assert!(drones(&sim, &ids).is_empty());
    sim.step(&[]).unwrap();
    assert_eq!(drones(&sim, &ids).len(), 1);
    assert_eq!(money(&sim, &ids, 0), 40);
    assert_eq!(sim.production_queue(f).len(), 1);
    simulate_to(&mut sim, 21);
    assert_eq!(drones(&sim, &ids).len(), 2);
    assert!(sim.production_queue(f).is_empty());
    assert_eq!(money(&sim, &ids, 0), 40);
}
#[test]
fn transfer_retires_old_work_and_refunds_original_account() {
    let (mut sim, ids) = configured(&queued());
    let f = spawn(&mut sim, &ids, "Platform", 0, 4, 4);
    let captor = spawn(&mut sim, &ids, "Captor", 1, 2, 4);
    let old = sim.production_queue(f)[0].id;
    prepare_capture(&mut sim, &ids, HouseId(1), captor);
    finish_capture(&mut sim, HouseId(1), captor, f);
    assert_eq!(money(&sim, &ids, 0), 100);
    assert_eq!(money(&sim, &ids, 1), 70);
    assert_ne!(sim.production_queue(f)[0].id, old);
    simulate_to(&mut sim, 30);
    let wing = drones(&sim, &ids);
    assert_eq!(wing.len(), 2);
    assert!(wing.iter().all(|id| sim.owner(*id) == Some(HouseId(1))));
    assert_eq!(money(&sim, &ids, 1), 40);
}
#[test]
fn two_platforms_compete_for_a_single_product_quota() {
    let (mut sim, ids) =
        configured(&visible().replace("[Entity:Drone]", "[Entity:Drone]\nProductionLimit=1"));
    spawn(&mut sim, &ids, "SoloPlatform", 0, 4, 4);
    spawn(&mut sim, &ids, "SoloPlatform", 0, 10, 4);
    let first = at(&sim, &ids, 5, 4).unwrap();
    assert_eq!(drones(&sim, &ids).len(), 1);
    sim.step(&[Command::Despawn { entity: first }]).unwrap();
    assert_eq!(drones(&sim, &ids).len(), 1);
    assert!(at(&sim, &ids, 11, 4).is_some());
}

#[test]
fn a_paid_vacancy_waits_for_a_shared_research_lane_and_honours_pause_and_cancel() {
    let ini = queued()
        .replace(
            "Abilities=CarrierAirGroup",
            "Abilities=CarrierAirGroup,Research",
        )
        .replace(
            "QueueManager=Wing",
            "QueueManager=Wing\nStartCondition=Cond_ValueGTE(Counter(OwnerHouse,Shots),1)",
        )
        + "\n[Ability:Research]\nTriggerMode=Active\nQueueManager=Wing\nChargeTime=5\nEffects=Eff_AddCounter(OwnerHouse,Shots,1)\n";
    let (mut sim, ids) = configured(&ini);
    let f = spawn(&mut sim, &ids, "Platform", 0, 4, 4);
    sim.step(&[
        Command::RequestAbility {
            house: HouseId(0),
            caster: f.into(),
            ability: ids.ability("Research").unwrap(),
        },
        change(&ids, "Shots", 1),
    ])
    .unwrap();
    simulate_to(&mut sim, 5);
    assert_eq!(money(&sim, &ids, 0), 100);
    assert_eq!(sim.production_queue(f).len(), 1);
    simulate_to(&mut sim, 8);
    assert_eq!(money(&sim, &ids, 0), 70);
    let order = sim.production_queue(f)[0].id;
    let operation = engine_sim::OperationId::EntityProduction { entity: f, order };
    sim.step(&[Command::SetOperationHold {
        house: HouseId(0),
        operation,
        held: true,
    }])
    .unwrap();
    simulate_to(&mut sim, 25);
    assert!(drones(&sim, &ids).is_empty());
    assert_eq!(sim.production_queue(f)[0].id, order);
    sim.step(&[
        change(&ids, "Shots", -2),
        Command::CancelOperation {
            house: HouseId(0),
            operation,
        },
    ])
    .unwrap();
    assert_eq!(money(&sim, &ids, 0), 100);
    assert!(sim.production_queue(f).is_empty());
    sim.step(&[change(&ids, "Shots", 1)]).unwrap();
    assert_ne!(sim.production_queue(f)[0].id, order);
    simulate_to(&mut sim, 50);
    assert_eq!(drones(&sim, &ids).len(), 2);
    assert_eq!(money(&sim, &ids, 0), 40);
}

#[test]
fn a_manual_deck_can_park_off_map_without_automatic_replacement() {
    let ini = RULES.replace("Service.VacancyDelay=600", "").replace(
        "TriggerMode=Vacancy\nQueueManager=Wing",
        "TriggerMode=Active\nQueueManager=Wing",
    );
    let (mut sim, ids) = configured(&ini);
    let host = spawn(&mut sim, &ids, "Platform", 0, 4, 4);
    simulate_to(&mut sim, 20);
    assert!(drones(&sim, &ids).is_empty());
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: host.into(),
        ability: ids.ability("CarrierAirGroup").unwrap(),
    }])
    .unwrap();
    simulate_to(&mut sim, 23);
    let wing = drones(&sim, &ids);
    assert_eq!(wing.len(), 1);
    assert_eq!(sim.spatial_pose(wing[0]), None);
    sim.step(&[Command::Despawn { entity: wing[0] }]).unwrap();
    simulate_to(&mut sim, 700);
    assert!(drones(&sim, &ids).is_empty());
}

#[test]
fn receiving_a_paid_child_can_close_the_gate_for_the_next_slot() {
    let ini = with_cost(&two_pads(), 30)
        .replace(
            "QueueManager=Wing",
            "QueueManager=Wing\nStartCondition=Cond_ValueLT(Counter(OwnerHouse,Shots),1)",
        )
        .replace(
            "Events=Replenish,HurtEvent,Fired",
            "Events=Replenish,HurtEvent,Fired,Close",
        )
        + "\n[Event:Close]\nEvent=OnProducedFromFactory\nEffect=Eff_AddCounter(OwnerHouse,Shots,1)\n";
    let (mut sim, ids) = configured(&ini);
    spawn(&mut sim, &ids, "Platform", 0, 4, 4);
    simulate_to(&mut sim, 4);
    assert_eq!(drones(&sim, &ids).len(), 1);
    assert_eq!(money(&sim, &ids, 0), 70);
}

#[test]
fn many_initial_vacancies_defer_without_double_creation_or_charge() {
    let (mut sim, ids) = configured(&with_cost(RULES, 1).replace("Initial=100\n", "Initial=500\n"));
    let commands: Vec<_> = (0..90)
        .map(|i| Command::Spawn {
            template: ids.template("Platform").unwrap(),
            house: HouseId(0),
            position: position(2 + i % 10 * 2, 2 + i / 10 * 2),
        })
        .collect();
    sim.step(&commands).unwrap();
    let first = drones(&sim, &ids);
    assert_eq!(first.len(), 256);
    assert_eq!(sim.ability_work().attempts, 256);
    assert_eq!(money(&sim, &ids, 0), 230);
    sim.step(&[]).unwrap();
    assert_eq!(drones(&sim, &ids).len(), 270);
    assert_eq!(sim.ability_work().attempts, 14);
    assert_eq!(money(&sim, &ids, 0), 230);
    sim.step(&[]).unwrap();
    assert_eq!(sim.ability_work().attempts, 0);
    assert_eq!(drones(&sim, &ids).len(), 270);
    assert_eq!(money(&sim, &ids, 0), 230);
}
