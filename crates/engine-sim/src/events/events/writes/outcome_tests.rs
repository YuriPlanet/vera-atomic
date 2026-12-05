// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn exhausted_derived_budget_rejects_outcome_before_any_commit() {
    let compiled = engine_schema::compile_ini("outcome-budget.ini", "[Entity:Unused]\n").unwrap();
    let sim = Sim::new(compiled.rules, 1);
    let house = HouseId(0);
    let event = Event {
        bucket: None,
        subject: SlotTarget::House(house),
        source: None,
        caster_house: None,
        target: None,
        target_cell: None,
        depth: 0,
        sequence_parent: None,
    };
    let rule = EffectOrigin::Event(EventId(0));
    let mut writes = vec![PendingWrite {
        target: SlotTarget::House(house),
        op: Write::HouseOutcome(crate::HouseOutcome::Defeated),
        rule,
        event,
        damage_origin: None,
    }];
    let before = sim.state_hash();
    let mut budget = DerivedBudget::new(0, MAX_DERIVED_EVENTS, 0);
    assert!(matches!(
        sim.prepare_writes(&mut writes, &mut budget, None),
        Err((_, DiagnosticKind::EventLimit))
    ));
    assert_eq!(sim.house_outcome(house), Some(crate::HouseOutcome::Active));
    assert_eq!(sim.state_hash(), before);
}
