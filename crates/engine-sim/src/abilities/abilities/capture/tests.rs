// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::compile_ini;

fn session(caster: SlotHandle, operation: OperationHandle) -> Session {
    Session {
        approach: None,
        id: CastId(u64::from(caster.slot)),
        caster: crate::AbilityCaster::Entity(caster),
        operation,
        caster_index: 0,
        stage: 0,
        attempt: 0,
        selection: None,
        burst_inputs: Vec::new(),
        previous_target: None,
        shot_committed: false,
        captured: Vec::new(),
        watcher_indices: Vec::new(),
        executing: false,
        invalidated: false,
        ready_due: None,
        ready_after_funds: None,
    }
}
fn group(count: usize) -> Vec<(SlotHandle, i32, i32)> {
    (0..count)
        .map(|i| {
            (
                SlotHandle {
                    slot: 1_000 + i as u32,
                    generation: 3,
                },
                i as i32,
                0,
            )
        })
        .collect()
}
#[test]
fn in_flight_budget_is_independent_of_caster_cache_order() {
    let rules = compile_ini("in-flight-budget.ini", "[Entity:Empty]\n")
        .unwrap()
        .rules;
    let mut sim = Sim::new(rules, 1);
    let caster = SlotHandle {
        slot: 0,
        generation: 1,
    };
    let mut handles = Vec::new();
    for ability in [AbilityId(0), AbilityId(1)] {
        let operation = sim.operation_store.insert(OperationRecord {
            ability,
            initiator_house: HouseId(0),
            payer: None,
            queue: None,
            trigger: crate::operation_store::TriggerContext::Manual,
            payment: None,
            paid: 0,
            operation_paid: 0,
            clock: Some(WorkClock::new(0, 0, 1_i64 << 32)),
            held: false,
            waiting_on: None,
            charge_complete: true,
            charge_due: None,
            burst_remaining: 1,
            next_shot_due: None,
            refund_committed: false,
        });
        sim.operation_store
            .casts
            .insert(operation, session(caster, operation), ability);
        handles.push(operation);
    }
    let query = |sim: &Sim, mut budget: usize| {
        let result = sim.ability_in_flight_bounded(caster, AbilityId(0), &mut budget);
        (result, budget)
    };
    let before = (query(&sim, 2), query(&sim, 3));
    assert!(sim.operation_store.casts.has_ability(caster, AbilityId(0)));
    assert!(sim.operation_store.casts.has_ability(caster, AbilityId(1)));
    assert!(!sim.operation_store.casts.has_ability(
        SlotHandle {
            generation: 2,
            ..caster
        },
        AbilityId(0)
    ));
    let first = sim
        .operation_store
        .casts
        .remove(handles[0], AbilityId(0))
        .unwrap();
    assert!(!sim.operation_store.casts.has_ability(caster, AbilityId(0)));
    sim.operation_store
        .casts
        .insert(handles[0], first, AbilityId(0));
    assert!(sim.operation_store.casts.has_ability(caster, AbilityId(0)));
    assert_eq!((query(&sim, 2), query(&sim, 3)), before);
    assert_eq!(before, ((Err(()), 0), (Ok(true), 0)));
}
#[test]
fn prepared_entity_target_is_rechecked_after_funds_wait() {
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use std::sync::Arc;
    let text = "[Counter:Credits]\nScope=House\nMin=0\nMax=100\nInitial=0\n[Tag:Mark]\n[Entity:Caster]\nAbilities=Cast\n[Entity:Victim]\n[Ability:Cast]\nTriggerMode=Active\nCostMode=PayOnCast\nCost=Credits(10)\nCooldown=4\nCastSteps=Pick\n[CastStep:Pick]\nInput=Entity\nEffects=Eff_SetTag(Target,Mark,true)\n";
    let compiled = compile_ini("prepared-target.ini", text).unwrap();
    let caster_type = compiled.symbols.template("Caster").unwrap();
    let victim_type = compiled.symbols.template("Victim").unwrap();
    let credits = compiled.symbols.counter("Credits").unwrap();
    let mark = compiled.symbols.tag("Mark").unwrap();
    let ability = compiled.rules.templates()[caster_type.0 as usize].abilities[0];
    let map = Arc::new(
        StaticMap::from_cells(
            (0..2)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let pos = |x: i64| Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits(1 << 31),
    };
    sim.step(&[
        Command::Spawn {
            template: caster_type,
            house: HouseId(0),
            position: pos(0),
        },
        Command::Spawn {
            template: victim_type,
            house: HouseId(0),
            position: pos(1),
        },
    ])
    .unwrap();
    let entities: Vec<_> = sim.entities().collect();
    let (caster, victim) = (entities[0], entities[1]);
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    }])
    .unwrap();
    let cast = sim.cast_sessions(caster).into_iter().next().unwrap().id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: caster.into(),
        cast,
        target: AbilityTarget::Entity(victim),
    }])
    .unwrap();
    let handle = sim.registry.get(caster).unwrap();
    let operation = sim.operation_store.casts.find(handle, cast).unwrap();
    sim.operation_store
        .casts
        .get_mut(operation)
        .unwrap()
        .selection
        .as_mut()
        .unwrap()
        .prepared = true;
    sim.step(&[
        Command::Despawn { entity: victim },
        Command::Spawn {
            template: victim_type,
            house: HouseId(0),
            position: pos(1),
        },
        Command::AddCounter {
            target: ScopeTarget::House(HouseId(0)),
            counter: credits,
            delta: 10,
        },
    ])
    .unwrap();
    let replacement = sim
        .entities()
        .find(|&id| sim.position(id) == Some(pos(1)))
        .unwrap();
    assert_ne!(victim, replacement);
    assert!(sim.cast_session(caster, cast).unwrap().selected.is_none());
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(10)
    );
    assert!(sim.ability_cooldown_until(caster, ability).is_none());
    assert!(!sim.has_tag(ScopeTarget::Entity(replacement), mark));
}

#[test]
fn fog_visibility_budget_defers_selected_cast_without_losing_target() {
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use std::sync::Arc;
    let text = "[FogOfWar]\nEnabled=yes\n[Tag:Hidden]\n[Tag:Detector]\n[Tag:Mark]\n\
[Counter:Credits]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Entity:Caster]\nAbilities=Cast\nVision.Radius=2\nTags=Detector\nVisibility.DetectorArea=Detection\n\
[Entity:Victim]\nTags=Hidden\nVisibility.HiddenTag=Hidden\nVisibility.DetectorTag=Detector\n\
[SearchArea:Detection]\nRadius=2\n[Ability:Cast]\nTriggerMode=Active\nCostMode=PayOnCast\nCost=Credits(10)\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_SetTag(Target,Mark,true)\n";
    let compiled = compile_ini("fog-cast-budget.ini", text).unwrap();
    let caster_type = compiled.symbols.template("Caster").unwrap();
    let victim_type = compiled.symbols.template("Victim").unwrap();
    let ability = compiled.rules.templates()[caster_type.0 as usize].abilities[0];
    let credits = compiled.symbols.counter("Credits").unwrap();
    let mark = compiled.symbols.tag("Mark").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..2)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                            land_type: 0,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ],
        map,
    )
    .unwrap();
    let spawn = |template, house, x| Command::Spawn {
        template,
        house: HouseId(house),
        position: Position::at_cell_center(CellCoord { x, y: 0 }),
    };
    sim.step(&[spawn(caster_type, 0, 0), spawn(victim_type, 1, 1)])
        .unwrap();
    let entities: Vec<_> = sim.entities().collect();
    let (caster, victim) = (entities[0], entities[1]);
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    }])
    .unwrap();
    let cast = sim.cast_sessions(caster)[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: caster.into(),
        cast,
        target: AbilityTarget::Entity(victim),
    }])
    .unwrap();
    assert_eq!(
        sim.cast_session(caster, cast).unwrap().selected,
        Some(AbilityTarget::Entity(victim))
    );
    let caster_slot = sim.registry.get(caster).unwrap();
    let operation = sim.operation_store.casts.find(caster_slot, cast).unwrap();
    sim.set_cast_ready(operation, sim.frame);
    sim.area_work_remaining = 0;
    sim.advance_abilities::<false>(&mut 0, &mut false);
    assert_eq!(
        sim.cast_session(caster, cast).unwrap().selected,
        Some(AbilityTarget::Entity(victim))
    );
    assert!(
        sim.ability_diagnostics()
            .iter()
            .any(|d| d.kind == AbilityDiagnosticKind::CaptureBudget)
    );
    assert!(!sim.has_tag(ScopeTarget::Entity(victim), mark));
    let victim_slot = sim.registry.get(victim).unwrap();
    sim.set_cast_capture(operation, vec![(victim_slot, 0, 0)])
        .unwrap();
    sim.set_cast_ready(operation, sim.frame);
    sim.area_work_remaining = 0;
    sim.advance_abilities::<false>(&mut 0, &mut false);
    assert_eq!(
        sim.cast_session(caster, cast).unwrap().selected,
        Some(AbilityTarget::Entity(victim))
    );
    assert_eq!(sim.cast_session(caster, cast).unwrap().captured.len(), 1);
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: credits,
        delta: 10,
    }])
    .unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.has_tag(ScopeTarget::Entity(victim), mark));
}

#[test]
fn targetless_budget_rejection_cancels_and_refunds() {
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use std::sync::Arc;
    let text = "[Counter:Credits]\nScope=House\nMin=0\nMax=100\nInitial=100\n[Tag:Mark]\n[Entity:Caster]\nAbilities=Cast\n[Ability:Cast]\nTriggerMode=Active\nChargeTime=1\nCostMode=Prepay\nCost=Credits(10)\nEffects=Eff_SetTag(Self,Mark,true)\n";
    let compiled = compile_ini("targetless-budget.ini", text).unwrap();
    let template = compiled.symbols.template("Caster").unwrap();
    let credits = compiled.symbols.counter("Credits").unwrap();
    let mark = compiled.symbols.tag("Mark").unwrap();
    let ability = compiled.rules.templates()[template.0 as usize].abilities[0];
    let map = Arc::new(
        StaticMap::from_cells(vec![(
            CellCoord { x: 0, y: 0 },
            TerrainCell {
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            },
        )])
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let pos = Position {
        x: SimFixed::from_bits(1 << 31),
        y: SimFixed::from_bits(1 << 31),
    };
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: pos,
    }])
    .unwrap();
    let caster = sim.entities().next().unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    }])
    .unwrap();
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(90)
    );
    // Inject a depleted frame budget at the public scheduler boundary.
    sim.frame += 1;
    sim.effect_work_remaining = 0;
    let mut derived = 0;
    let mut fused = false;
    sim.advance_abilities::<false>(&mut derived, &mut fused);
    assert!(sim.cast_sessions(caster).is_empty());
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), credits),
        Some(100)
    );
    assert!(!sim.has_tag(ScopeTarget::Entity(caster), mark));
    assert!(sim.ability_cooldown_until(caster, ability).is_none());
}

#[test]
fn capacity_rejection_is_atomic_and_swap_remove_repairs_shared_watchers() {
    let rules = compile_ini("capture-index.ini", "[Entity:Empty]\n")
        .unwrap()
        .rules;
    let mut sim = Sim::new(rules, 1);
    let mut operations = Vec::new();
    for i in 0..256 {
        let caster = SlotHandle {
            slot: i,
            generation: 7,
        };
        let operation = sim.operation_store.insert(OperationRecord {
            ability: AbilityId(0),
            initiator_house: HouseId(0),
            payer: None,
            queue: None,
            trigger: crate::operation_store::TriggerContext::Manual,
            payment: None,
            paid: 0,
            operation_paid: 0,
            clock: Some(WorkClock::new(0, 0, 1_i64 << 32)),
            held: false,
            waiting_on: None,
            charge_complete: true,
            charge_due: None,
            burst_remaining: 1,
            next_shot_due: None,
            refund_committed: false,
        });
        sim.operation_store
            .casts
            .insert(operation, session(caster, operation), AbilityId(0));
        sim.set_cast_capture(operation, group(256)).unwrap();
        operations.push(operation);
    }
    assert_eq!(sim.abilities.capture_count, MAX_CAPTURED_MEMBERSHIPS);
    let first = SlotHandle {
        slot: 0,
        generation: 7,
    };
    let first_operation = operations[0];
    assert_eq!(
        sim.operation_store
            .casts
            .get(first_operation)
            .unwrap()
            .caster,
        first.into()
    );
    let before = sim
        .operation_store
        .casts
        .get(first_operation)
        .unwrap()
        .captured
        .clone();
    assert_eq!(
        sim.set_cast_capture(first_operation, group(257)),
        Err(AbilityDiagnosticKind::CaptureBudget)
    );
    assert_eq!(sim.abilities.capture_count, MAX_CAPTURED_MEMBERSHIPS);
    assert_eq!(
        sim.operation_store
            .casts
            .get(first_operation)
            .unwrap()
            .captured,
        before
    );
    sim.remove_ability_entity(
        SlotHandle {
            slot: 1000,
            generation: 2,
        },
        &[],
    );
    assert_eq!(sim.abilities.capture_count, MAX_CAPTURED_MEMBERSHIPS);
    for i in (1..256).step_by(2) {
        sim.remove_cast(operations[i as usize], false);
    }
    assert_eq!(sim.abilities.capture_count, 128 * 256);
    for i in (0..256).step_by(2) {
        let caster = SlotHandle {
            slot: i,
            generation: 7,
        };
        let operation = operations[i as usize];
        let session = sim.operation_store.casts.get(operation).unwrap();
        assert_eq!(session.caster, caster.into());
        for (capture_index, (&(member, _, _), &index)) in session
            .captured
            .iter()
            .zip(&session.watcher_indices)
            .enumerate()
        {
            let reverse = sim.abilities.watchers[member.slot as usize][index];
            assert!(reverse.member == member && reverse.operation == operation);
            assert_eq!(reverse.capture_index, capture_index);
        }
    }
    sim.set_cast_capture(first_operation, group(257)).unwrap();
    assert_eq!(sim.abilities.capture_count, 128 * 256 + 1);
}
