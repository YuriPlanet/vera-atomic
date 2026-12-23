// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_sim::EntityId;

const RULES: &str = "[Counter:Hits]
Scope=House
Min=0
Max=50
Initial=0
[Counter:Orders]
Scope=Entity
Min=0
Max=50
Initial=0
[Entity:Agent]
Abilities=Make,Pulse
Counters=Orders
Locomotor=Ground
Events=Accepted
[Event:Accepted]
Event=OnOrderAccepted
Effect=Eff_AddCounter(Self,Orders,1)
[Ability:Pulse]
TriggerMode=Active
Dispatch=All
Effects=Eff_AddCounter(OwnerHouse,Hits,1)
[Ability:Make]
TriggerMode=Active
ChargeTime=1
QueueManager=Line
ProduceEntity=Agent
DataLink=First,Second
[QueueManager:Line]
ExitOffsets=Offset(1,0)
[Locomotor:Ground]
Mode=Ground
SpeedPerTick=0.1
[DataLink:First]
OnSourceLost=Detach
Forward=Move,Stop,Dispatch
[DataLink:Second]
OnSourceLost=Keep
Forward=Move,Stop,Dispatch
";

fn chain(text: &str) -> (Sim, Symbols, Vec<EntityId>) {
    let (mut sim, ids) = setup_raw(text);
    sim.step(&[spawn(&ids, "Agent", 0, 2)]).unwrap();
    let make = ids.ability("Make").unwrap();
    for index in 0..2 {
        let source = sim.entities().nth(index).unwrap();
        sim.step(&[request(source, make)]).unwrap();
        run_frames(&mut sim, 3);
    }
    let group: Vec<_> = sim.entities().collect();
    assert_eq!(group.len(), 3);
    (sim, ids, group)
}

fn orders(sim: &Sim, ids: &Symbols, group: &[EntityId]) -> Vec<i64> {
    group
        .iter()
        .map(|&id| {
            sim.counter(ScopeTarget::Entity(id), ids.counter("Orders").unwrap())
                .unwrap()
        })
        .collect()
}

fn go(entities: Vec<EntityId>, append: bool) -> Command {
    Command::Move {
        house: HouseId(0),
        entities,
        target: CellCoord { x: 9, y: 10 },
        append,
    }
}

#[test]
fn order_forwarding_is_opt_in_one_hop_and_unique_per_input() {
    for (input, expected) in [
        (RULES.to_owned(), [1, 1, 0]),
        (RULES.replace("Forward=Move,Stop,Dispatch", ""), [1, 0, 0]),
    ] {
        let (mut sim, ids, group) = chain(&input);
        let before = orders(&sim, &ids, &group);
        sim.step(&[go(vec![group[0]], false)]).unwrap();
        let after = orders(&sim, &ids, &group);
        assert_eq!([0, 1, 2].map(|i| after[i] - before[i]), expected);
        let request = go(vec![group[0]], true);
        sim.step(&[request.clone(), request]).unwrap();
        let again = orders(&sim, &ids, &group);
        assert_eq!(
            [0, 1, 2].map(|i| again[i] - before[i]),
            expected.map(|n| n * 3)
        );
        sim.step(&[Command::Stop {
            house: HouseId(0),
            entities: vec![group[0]],
        }])
        .unwrap();
        let stopped = orders(&sim, &ids, &group);
        assert_eq!([0, 1, 2].map(|i| stopped[i] - again[i]), expected);
        run_frames(&mut sim, 5);
        assert_eq!(stopped, orders(&sim, &ids, &group));
    }
}

#[test]
fn one_hop_skill_preview_execution_and_receipts_use_the_same_edges() {
    let (mut sim, ids, group) = chain(RULES);
    let ability = ids.ability("Pulse").unwrap();
    for count in 1..=2 {
        let entities = group[..count].to_vec();
        let summary = sim
            .observe_dispatch(HouseId(0), &entities, ability, None, &mut 128)
            .unwrap();
        assert_eq!(summary.estimated, Some(count + 1));
        let (_, results) = sim
            .step_with_ability_receipts(&[Command::DispatchAbility {
                house: HouseId(0),
                entities,
                ability,
                target: None,
            }])
            .unwrap();
        assert_eq!(results.for_command(0).len(), count + 1);
    }
    assert_eq!(house_wallet(&sim, ids.counter("Hits").unwrap()), 5);
}

#[test]
fn invalid_selection_and_reused_source_do_not_control_former_children() {
    let (mut sim, ids, group) = chain(RULES);
    let before = orders(&sim, &ids, &group);
    sim.step(&[spawn(&ids, "Agent", 1, 12)]).unwrap();
    let foreign = sim.entities().last().unwrap();
    sim.step(&[go(vec![group[0], foreign], false)]).unwrap();
    assert_eq!(orders(&sim, &ids, &group), before);
    sim.step(&[
        Command::Despawn { entity: group[0] },
        spawn(&ids, "Agent", 0, 2),
    ])
    .unwrap();
    let new_id = sim
        .entities()
        .find(|id| !group.contains(id) && *id != foreign)
        .unwrap();
    sim.step(&[go(vec![new_id], false)]).unwrap();
    assert_eq!(orders(&sim, &ids, &group[1..]), before[1..]);
}

#[test]
fn forwarding_does_not_accept_duplicate_unknown_or_empty_permissions() {
    for bad in ["Move,Move", "All", "Return", ""] {
        let input = RULES.replace("Forward=Move,Stop,Dispatch", &format!("Forward={bad}"));
        assert!(compile_ini("links.ini", &input).is_err(), "{bad}");
    }
}

#[test]
fn link_gate_and_work_limit_apply_to_the_whole_selection() {
    use engine_sim::UiObservationError;
    let gated = RULES.replace(
        "Forward=",
        "Condition=Cond_HasTag(Source,Enabled)\nForward=",
    );
    for (tag, expected) in [("", 1), ("Tags=Enabled", 2)] {
        let input = gated.replace(
            "[Entity:Agent]",
            &format!("[Tag:Enabled]\n[Entity:Agent]\n{tag}"),
        );
        let (sim, ids, group) = chain(&input);
        let ability = ids.ability("Pulse").unwrap();
        let query =
            |work: &mut usize| sim.observe_dispatch(HouseId(0), &group[..1], ability, None, work);
        assert_eq!(query(&mut 128).unwrap().ready, expected);
        let mut short = 2;
        assert_eq!(query(&mut short), Err(UiObservationError::BudgetExceeded));
        assert_eq!(short, 0);
        if expected == 2 {
            // One source and two edges leave only one condition evaluation.
            assert_eq!(query(&mut 4), Err(UiObservationError::BudgetExceeded));
        }
    }
}
