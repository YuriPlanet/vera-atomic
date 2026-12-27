// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Real skill transactions driven by INI. Counters are changed exclusively by
//! the subscribed receipt buckets, independently of presentation capture.

#[path = "watch_receipts/orders.rs"]
mod orders;
mod test_support;

use engine_schema::Symbols;
use engine_sim::{AbilityCaster, Command, HouseId, OperationId, ScopeTarget, Sim};
use test_support::setup;

const HOUSE: &str = "
[Ability:Research]
Subject=House
TriggerMode=Active
ChargeTime=6
Cost=Money(25)
CostMode=Prepay
Effects=Eff_AddCounter(OwnerHouse,ResearchDone,1)

[Event:Alarm]
Event=OnWatch
Global=yes
Watch.Scope=House
Watch.House=0
Watch.Until=Committed
Watch.Limit=1
Condition=Cond_ValueGTE(Counter(OwnerHouse,Signal),1)
Effect=Eff_EnqueueAbility(OwnerHouse,Research)
";

fn fixture(ini: &str) -> (Sim, Symbols) {
    let mut rules = String::from(ini);
    for name in ["Money", "Signal", "ResearchDone"] {
        let initial = if name == "Money" { 100 } else { 0 };
        rules.push_str(&format!(
            "\n[Counter:{name}]\nScope=House\nMin=0\nMax=100\nInitial={initial}\n"
        ));
    }
    for phase in [
        "Accepted",
        "Committed",
        "Released",
        "Cancelled",
        "Failed",
        "Rejected",
    ] {
        if phase == "Released" && !ini.contains("Watch.Until=Released") {
            continue;
        }
        rules.push_str(&format!(
            "\n[Counter:{phase}]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
             [Event:Mark{phase}]\nGlobal=yes\nEvent=OnReceipt(Alarm,{phase})\n\
             Effect=Eff_AddCounter(CasterHouse,{phase},1)\n"
        ));
    }
    setup(&rules)
}

fn read(sim: &Sim, ids: &Symbols, house: u32, counter: &str) -> i64 {
    sim.counter(
        ScopeTarget::House(HouseId(house)),
        ids.counter(counter).unwrap(),
    )
    .unwrap()
}

fn stages(sim: &Sim, ids: &Symbols, house: u32) -> [i64; 6] {
    [
        "Accepted",
        "Committed",
        "Released",
        "Cancelled",
        "Failed",
        "Rejected",
    ]
    .map(|name| {
        if ids.counter(name).is_some() {
            read(sim, ids, house, name)
        } else {
            0
        }
    })
}

fn advance(sim: &mut Sim, count: usize) {
    for _ in 0..count {
        sim.step(&[]).unwrap();
    }
}

fn raise(ids: &Symbols) -> Command {
    Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: ids.counter("Signal").unwrap(),
        delta: 1,
    }
}

fn raise_once(sim: &mut Sim, ids: &Symbols) {
    sim.step(&[raise(ids)]).unwrap();
    advance(sim, 2);
}

#[test]
fn house_acceptance_precedes_first_effect_and_capture_has_no_authority() {
    let (mut sim, ids) = fixture(HOUSE);
    let (mut observed, _) = fixture(HOUSE);
    observed.set_presentation_enabled(true);
    observed.set_rule_trace_enabled(true);
    let mut receipts = Vec::new();
    for frame in 0..16 {
        let input = (frame == 1).then(|| raise(&ids));
        sim.step(input.as_slice()).unwrap();
        observed.step(input.as_slice()).unwrap();
        assert_eq!(sim.state_hash(), observed.state_hash());
        for record in observed.rule_trace() {
            if let engine_sim::RuleTraceEvent::WatchReceipt {
                operation, stage, ..
            } = record.event
            {
                receipts.push((operation.unwrap(), stage));
            }
        }
        if frame == 4 {
            assert_eq!(read(&sim, &ids, 0, "Money"), 75);
            assert_eq!(read(&sim, &ids, 0, "ResearchDone"), 0);
            assert_eq!(stages(&sim, &ids, 0), [1, 0, 0, 0, 0, 0]);
        }
    }
    assert_eq!(read(&sim, &ids, 0, "ResearchDone"), 1);
    assert_eq!(stages(&sim, &ids, 0), [1, 1, 0, 0, 0, 0]);
    assert_eq!(stages(&sim, &ids, 1), [0; 6]);
    assert_eq!(receipts.len(), 2);
    assert_eq!(receipts[0].0, receipts[1].0);
    assert_eq!(receipts[0].1, engine_schema::ReceiptStage::Accepted);
    assert_eq!(receipts[1].1, engine_schema::ReceiptStage::Committed);
}

#[test]
fn first_effect_is_observed_once_even_for_a_sequence_and_paid_burst() {
    let ini = HOUSE
        .replace("ChargeTime=6", "ChargeTime=2\nBurst=2\nBurstDelay=1")
        .replace(
            "Effects=Eff_AddCounter",
            "Effects=Both\n[Effect:Both]\nSequence=One,One\n[Effect:One]\nOp=Eff_AddCounter",
        );
    let (mut sim, ids) = fixture(&ini);
    raise_once(&mut sim, &ids);
    advance(&mut sim, 18);
    assert_eq!(read(&sim, &ids, 0, "ResearchDone"), 4);
    assert_eq!(stages(&sim, &ids, 0), [1, 1, 0, 0, 0, 0]);
}

#[test]
fn no_effect_is_failed_after_admission_and_refunds_the_original_charge_once() {
    let ini = HOUSE.replace(
        "Eff_AddCounter(OwnerHouse,ResearchDone,1)",
        "Eff_SetCounter(OwnerHouse,ResearchDone,0)",
    );
    let (mut sim, ids) = fixture(&ini);
    raise_once(&mut sim, &ids);
    assert_eq!(read(&sim, &ids, 0, "Money"), 75);
    advance(&mut sim, 15);
    assert_eq!(read(&sim, &ids, 0, "Money"), 100);
    assert_eq!(stages(&sim, &ids, 0), [1, 0, 0, 0, 1, 0]);
}

#[test]
fn cancellation_detaches_before_an_identical_untracked_cast_reuses_its_slot() {
    let (mut sim, ids) = fixture(HOUSE);
    raise_once(&mut sim, &ids);
    let house = HouseId(0);
    let caster = AbilityCaster::House(house);
    let cast = sim.cast_sessions(caster)[0].id;
    sim.step(&[Command::CancelOperation {
        house,
        operation: OperationId::Cast { caster, cast },
    }])
    .unwrap();
    assert_eq!(read(&sim, &ids, 0, "Money"), 100);
    sim.step(&[Command::RequestAbility {
        house,
        caster,
        ability: ids.ability("Research").unwrap(),
    }])
    .unwrap();
    advance(&mut sim, 15);
    assert_eq!(read(&sim, &ids, 0, "ResearchDone"), 1);
    assert_eq!(read(&sim, &ids, 0, "Money"), 75);
    assert_eq!(stages(&sim, &ids, 0), [1, 0, 0, 1, 0, 0]);
}

#[test]
fn insufficient_funds_rejects_before_admission_and_does_not_consume_money() {
    let (mut sim, ids) = fixture(HOUSE);
    sim.step(&[change_funds(&ids, -80)]).unwrap();
    raise_once(&mut sim, &ids);
    advance(&mut sim, 12);
    assert_eq!(read(&sim, &ids, 0, "Money"), 20);
    assert_eq!(read(&sim, &ids, 0, "ResearchDone"), 0);
    assert_eq!(stages(&sim, &ids, 0), [0, 0, 0, 0, 0, 1]);
}

fn change_funds(ids: &Symbols, delta: i64) -> Command {
    Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: ids.counter("Money").unwrap(),
        delta,
    }
}

#[test]
fn retry_observes_each_rejection_but_never_reissues_an_accepted_operation() {
    let ini = HOUSE.replace(
        "Watch.Limit=1",
        "Watch.Limit=1\nWatch.RetryDelay=6\nWatch.Retries=3",
    );
    let (mut sim, ids) = fixture(&ini);
    sim.step(&[change_funds(&ids, -80)]).unwrap();
    raise_once(&mut sim, &ids);
    assert_eq!(stages(&sim, &ids, 0), [0, 0, 0, 0, 0, 1]);
    advance(&mut sim, 6);
    assert_eq!(stages(&sim, &ids, 0), [0, 0, 0, 0, 0, 2]);
    sim.step(&[change_funds(&ids, 80)]).unwrap();
    advance(&mut sim, 30);
    assert_eq!(read(&sim, &ids, 0, "Money"), 75);
    assert_eq!(read(&sim, &ids, 0, "ResearchDone"), 1);
    assert_eq!(stages(&sim, &ids, 0), [1, 1, 0, 0, 0, 2]);
}

#[test]
fn entity_subscriptions_route_each_direct_operation_to_its_own_beneficiary() {
    let ini = HOUSE
        .replace("Subject=House", "Subject=Entity")
        .replace("Global=yes", "")
        .replace("Watch.Scope=House\nWatch.House=0", "Watch.Scope=Entity")
        .replace("Eff_EnqueueAbility(OwnerHouse,", "Eff_EnqueueAbility(Self,")
        + "\n[Entity:Lab]\nAbilities=Research\nEvents=Alarm\n";
    let (mut sim, ids) = fixture(&ini);
    let lab = ids.template("Lab").unwrap();
    sim.step(&[
        test_support::spawn(lab, 0, 1, 4),
        test_support::spawn(lab, 0, 3, 4),
        test_support::spawn(lab, 1, 5, 4),
    ])
    .unwrap();
    raise_once(&mut sim, &ids);
    advance(&mut sim, 12);
    assert_eq!(read(&sim, &ids, 0, "Money"), 50);
    assert_eq!(read(&sim, &ids, 0, "ResearchDone"), 2);
    assert_eq!(stages(&sim, &ids, 0), [2, 2, 0, 0, 0, 0]);
    assert_eq!(read(&sim, &ids, 1, "Money"), 100);
    assert_eq!(stages(&sim, &ids, 1), [0; 6]);
}
