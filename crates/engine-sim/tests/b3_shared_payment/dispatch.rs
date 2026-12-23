// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_sim::{AbilityDiagnosticKind, AbilityTarget, EntityId};

const BASE: &str = "[Counter:Wallet]
Scope=House
Min=0
Max=1000
Initial=150
[Counter:Ammo]
Scope=Entity
Min=0
Max=1
Initial=1
[Counter:Done]
Scope=House
Min=0
Max=20
Initial=0
[Entity:Shooter]
Abilities=Shot
Counters=Ammo
[Ability:Shot]
TriggerMode=Active
Dispatch=All
Cooldown=20
CostMode=Prepay
Cost=Wallet(100),Ammo(1)
Effects=Eff_AddCounter(OwnerHouse,Done,1)
";

fn prepare(text: &str) -> (Sim, Symbols, Vec<EntityId>) {
    let (mut sim, ids) = setup_raw(text);
    sim.step(&[
        spawn(&ids, "Shooter", 0, 1),
        spawn(&ids, "Shooter", 0, 4),
        spawn(&ids, "Shooter", 0, 7),
        spawn(&ids, "Shooter", 1, 10),
    ])
    .unwrap();
    let entities = sim.entities().collect();
    (sim, ids, entities)
}

fn dispatch(ids: &Symbols, entities: Vec<EntityId>, target: Option<AbilityTarget>) -> Command {
    Command::DispatchAbility {
        house: HouseId(0),
        entities,
        ability: ids.ability("Shot").unwrap(),
        target,
    }
}

fn ammo(sim: &Sim, ids: &Symbols, entities: &[EntityId]) -> Vec<i64> {
    entities
        .iter()
        .map(|&id| {
            sim.counter(ScopeTarget::Entity(id), ids.counter("Ammo").unwrap())
                .unwrap()
        })
        .collect()
}

fn counts(sim: &Sim, ids: &Symbols, group: &[EntityId], ready: usize, estimated: usize) {
    let hash = sim.state_hash();
    let result = sim
        .observe_dispatch(
            HouseId(0),
            group,
            ids.ability("Shot").unwrap(),
            None,
            &mut 1000,
        )
        .unwrap();
    assert_eq!(
        result,
        engine_sim::DispatchSummary {
            ready,
            estimated: Some(estimated)
        }
    );
    assert_eq!(hash, sim.state_hash());
}

#[test]
fn preview_excludes_empty_ammo_even_when_the_shared_wallet_is_empty() {
    let (mut sim, ids, entities) = prepare(BASE);
    let ability = ids.ability("Shot").unwrap();
    assert_eq!(
        sim.observe_dispatch(HouseId(0), &entities, ability, None, &mut 100),
        Err(engine_sim::UiObservationError::NotOwner)
    );
    assert_eq!(
        sim.observe_dispatch(HouseId(0), &entities[..3], ability, None, &mut 2),
        Err(engine_sim::UiObservationError::BudgetExceeded)
    );
    sim.step(&[dispatch(&ids, entities[..3].to_vec(), None)])
        .unwrap();
    run_frames(&mut sim, 25);
    counts(&sim, &ids, &entities[..3], 2, 0);
}

#[test]
fn stable_selection_contends_for_one_bill_without_waiting_or_partial_debits() {
    let mut hashes = vec![];
    for order in [vec![0, 1, 2], vec![2, 1, 2, 0], vec![1, 0, 2]] {
        let (mut sim, ids, entities) = prepare(BASE);
        let group: Vec<_> = order.iter().map(|&i| entities[i]).collect();
        counts(&sim, &ids, &group, 3, 1);
        let cast = dispatch(&ids, group, None);
        sim.step(&[cast]).unwrap();
        hashes.push(sim.state_hash());
        counts(&sim, &ids, &entities[..3], 2, 0);
        assert_eq!(house_wallet(&sim, ids.counter("Wallet").unwrap()), 50);
        assert_eq!(house_wallet(&sim, ids.counter("Done").unwrap()), 1);
        assert_eq!(ammo(&sim, &ids, &entities), [0, 1, 1, 1]);
        for (i, &id) in entities.iter().enumerate() {
            assert!(sim.cast_sessions(id).is_empty());
            assert_eq!(
                sim.ability_cooldown_until(id, ids.ability("Shot").unwrap())
                    .is_some(),
                i == 0
            );
        }
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::House(HouseId(0)),
            counter: ids.counter("Wallet").unwrap(),
            delta: 150,
        }])
        .unwrap();
        counts(&sim, &ids, &entities[..3], 2, 2);
        assert_eq!(ammo(&sim, &ids, &entities), [0, 1, 1, 1]);
        sim.step(&[dispatch(&ids, entities[..3].to_vec(), None)])
            .unwrap();
        assert_eq!(ammo(&sim, &ids, &entities), [0, 0, 0, 1]);
    }
    assert!(hashes.windows(2).all(|p| p[0] == p[1]));
}

#[test]
fn unauthorized_member_rejects_command_before_admission_but_a_lost_member_is_skipped() {
    let (mut sim, ids, entities) = prepare(BASE);
    sim.step(&[dispatch(&ids, entities.clone(), None)]).unwrap();
    assert_eq!(ammo(&sim, &ids, &entities), [1, 1, 1, 1]);
    sim.step(&[
        Command::Despawn {
            entity: entities[0],
        },
        dispatch(&ids, entities[..3].to_vec(), None),
    ])
    .unwrap();
    assert_eq!(ammo(&sim, &ids, &entities[1..]), [0, 1, 1]);
}

#[test]
fn nearest_resolves_after_aim_and_does_not_pick_a_prefix_on_work_exhaustion() {
    let text = BASE
        .replace(
            "Dispatch=All",
            "Dispatch=Nearest\nCastSteps=Pick\nChargeTime=3",
        )
        .to_owned()
        + "[CastStep:Pick]\nInput=Cell\n";
    let (mut sim, ids, entities) = prepare(&text);
    let target = Some(AbilityTarget::Cell(CellCoord { x: 6, y: 0 }));
    let summary = sim
        .observe_dispatch(
            HouseId(0),
            &entities[..3],
            ids.ability("Shot").unwrap(),
            target,
            &mut 1000,
        )
        .unwrap();
    assert_eq!((summary.ready, summary.estimated), (3, Some(1)));
    sim.step(&[dispatch(
        &ids,
        vec![entities[0]; engine_sim::MAX_ENTITIES],
        target,
    )])
    .unwrap();
    assert!(
        sim.ability_diagnostics()
            .iter()
            .any(|d| d.kind == AbilityDiagnosticKind::AdmissionWorkLimit)
    );
    assert_eq!(ammo(&sim, &ids, &entities), [1, 1, 1, 1]);
    sim.step(&[dispatch(&ids, entities[..3].to_vec(), target)])
        .unwrap();
    assert_eq!(ammo(&sim, &ids, &entities), [1, 1, 0, 1]);
    assert_eq!(house_wallet(&sim, ids.counter("Done").unwrap()), 0);
    run_frames(&mut sim, 4);
    assert_eq!(house_wallet(&sim, ids.counter("Done").unwrap()), 1);
}

#[test]
fn least_busy_ranks_the_real_lane_including_unreleased_orders() {
    let text = BASE
        .replace(
            "Dispatch=All",
            "Dispatch=LeastBusy\nQueueManager=Q\nChargeTime=5",
        )
        .replace("Initial=150", "Initial=450")
        .replace("Cooldown=20", "")
        .replace("Cost=Wallet(100),Ammo(1)", "Cost=Wallet(100)")
        + "[QueueManager:Q]\nCapacity=3\n";
    let (mut sim, ids, entities) = prepare(&text);
    let cmd = dispatch(&ids, entities[..3].to_vec(), None);
    sim.step(&[cmd.clone(), cmd.clone(), cmd]).unwrap();
    assert_eq!(house_wallet(&sim, ids.counter("Wallet").unwrap()), 150);
    run_frames(&mut sim, 6);
    assert_eq!(house_wallet(&sim, ids.counter("Done").unwrap()), 3);
}

#[test]
fn dispatch_requires_explicit_compatible_selection_policy() {
    for fields in [
        "Dispatch=Nearest",
        "Dispatch=Any",
        "Dispatch=All\nSubject=House",
        "Dispatch=All\nCastSteps=Pick,Pick\n[CastStep:Pick]\nInput=Entity",
    ] {
        assert!(
            compile_ini(
                "reject.ini",
                &format!("[Ability:A]\nTriggerMode=Active\n{fields}")
            )
            .is_err()
        );
    }
}

#[test]
fn receipt_groups_all_winners_by_command_without_mutating_the_replay() {
    let text = BASE.replace("Initial=150", "Initial=300");
    let (mut sim, ids, entities) = prepare(&text);
    let (mut plain, _, _) = prepare(&text);
    let ability = ids.ability("Shot").unwrap();
    let commands = [
        dispatch(&ids, entities.clone(), None),
        dispatch(&ids, vec![entities[2], entities[0], entities[0]], None),
        dispatch(&ids, vec![entities[0], entities[1]], None),
        Command::RequestAbility {
            house: HouseId(1),
            caster: entities[3].into(),
            ability,
        },
    ];
    let (_, mut admissions) = sim.step_with_ability_receipts(&commands).unwrap();
    plain.step(&commands).unwrap();
    assert_eq!(sim.state_hash(), plain.state_hash());
    assert_eq!(admissions.for_command(0).len(), 0);
    assert_eq!(admissions.single(1), None);
    let ids_for = |i| {
        admissions
            .for_command(i)
            .map(|op| match op {
                engine_sim::OperationId::Cast { caster, .. } => caster.entity().unwrap(),
                _ => panic!("expected entity cast"),
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(ids_for(1), [entities[0], entities[2]]);
    assert_eq!(ids_for(2), [entities[1]]);
    assert_eq!(ids_for(3), [entities[3]]);
    admissions.retain_prefix(3);
    assert_eq!(admissions.for_command(3).len(), 0);
    assert!(admissions.single(2).is_some());
    assert_eq!(ammo(&sim, &ids, &entities), [0, 0, 0, 0]);
}
