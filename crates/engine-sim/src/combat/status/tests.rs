// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn only_the_status_group_that_reaches_dispatch_traces_its_pulse() {
    let rules = engine_schema::compile_ini(
        "pulse-fuse.ini",
        "[Counter:Count]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n[Entity:Unit]\nStatuses=Tick\n\
             [Status:Tick]\nPeriod=1\nPulse=Pulse\n\
             [Event:Pulse]\nEvent=OnCustomSignal(Pulse)\nEffect=Eff_AddCounter(Self,Count,1)\n",
    )
    .unwrap();
    let unit = rules.symbols.template("Unit").unwrap();
    let mut sim = Sim::new(rules.rules, 1);
    let spawn = || Command::Spawn {
        template: unit,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_int(0),
            y: SimFixed::from_int(0),
        },
    };
    sim.step(&[spawn(), spawn()]).unwrap();
    let first = sim.entities().next().unwrap();
    sim.frame += 1;
    sim.set_rule_trace_enabled(true);
    sim.begin_rule_trace();
    let mut derived = MAX_FRAME_DERIVED_EVENTS;
    let mut fused = false;
    sim.drain_due_statuses::<true>(&mut derived, &mut fused);
    sim.publish_rule_trace();
    assert!(fused);
    let mut pulses = sim
        .rule_trace()
        .iter()
        .filter_map(|record| match record.event {
            RuleTraceEvent::Status {
                change: TraceStatusChange::Pulse,
                pulse: Some(_),
                ..
            } => record.context.subject,
            _ => None,
        });
    assert_eq!(pulses.next(), Some(ScopeTarget::Entity(first)));
    assert_eq!(pulses.next(), None);
}

#[test]
fn ready_statuses_support_reverse_slots_removal_and_generation_reuse() {
    let rules = engine_schema::compile_ini("ready.ini", "[Status:New]\n[Status:Old]\n")
        .unwrap()
        .rules;
    let mut statuses = Statuses::default();
    let old = StatusId(1);
    let new = StatusId(0);
    for slot in (0..MAX_ENTITIES as u32).rev() {
        let entity = SlotHandle {
            slot,
            generation: 0,
        };
        statuses.set(&rules, entity, old, true, 1, None);
        statuses.set(&rules, entity, new, true, 1, None);
    }
    for slot in 0..MAX_ENTITIES as u32 {
        let previous = SlotHandle {
            slot,
            generation: 0,
        };
        statuses.set(&rules, previous, old, false, 1, None);
        statuses.clear_entity(previous);
        let replacement = SlotHandle {
            slot,
            generation: 1,
        };
        statuses.set(&rules, replacement, new, true, 1, None);
    }
    assert_eq!(statuses.ready.len(), MAX_ENTITIES);
    for (index, &(entity, id)) in statuses.ready.iter().enumerate() {
        assert_eq!(entity.generation, 1);
        assert_eq!(id, new);
        let entries = statuses.entries.get(entity.slot).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].ready_index.unwrap().get(), index + 1);
    }
}
