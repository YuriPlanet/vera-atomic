// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, CounterId, TagId, TemplateId, compile_ini};
use engine_sim::{
    Command, EntityId, HouseId, HouseSetup, Position, ProductionDiagnosticKind, RuleTraceEvent,
    RuntimeUnsupported, ScopeTarget, Sim,
};

struct Scenario {
    sim: Sim,
    factory: TemplateId,
    blocker: TemplateId,
    unit_a: TemplateId,
    unit_b: TemplateId,
    abilities: Vec<AbilityId>,
    money: CounterId,
    produced_count: CounterId,
    spawned: TagId,
    produced: TagId,
    source: TagId,
}

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

#[path = "product_limit.rs"]
mod product_limit;

fn scenario() -> Scenario {
    scenario_from(include_str!("../fixtures/production.ini"))
}

fn scenario_from(ini: &str) -> Scenario {
    let compiled = compile_ini("production.ini", ini).unwrap();
    let symbols = &compiled.symbols;
    let factory = symbols.template("Factory").unwrap();
    let abilities = compiled.rules.entities[factory.0 as usize]
        .abilities
        .clone();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    let sim = Sim::try_new_on_map(
        compiled.rules.clone(),
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        map,
    )
    .unwrap();
    Scenario {
        sim,
        factory,
        blocker: symbols.template("Blocker").unwrap(),
        unit_a: symbols.template("UnitA").unwrap(),
        unit_b: symbols.template("UnitB").unwrap(),
        abilities,
        money: symbols.counter("Money").unwrap(),
        produced_count: symbols.counter("Produced").unwrap(),
        spawned: symbols.tag("Spawned").unwrap(),
        produced: symbols.tag("Produced").unwrap(),
        source: symbols.tag("FactorySource").unwrap(),
    }
}

fn spawn(template: TemplateId, house: u32, x: i32, y: i32) -> Command {
    Command::Spawn {
        template,
        house: HouseId(house),
        position: position(x, y),
    }
}

fn request(house: u32, caster: EntityId, ability: AbilityId) -> Command {
    Command::RequestAbility {
        house: HouseId(house),
        caster: caster.into(),
        ability,
    }
}

fn balance(s: &Scenario, house: u32) -> i64 {
    s.sim
        .counter(ScopeTarget::House(HouseId(house)), s.money)
        .unwrap()
}

fn count(s: &Scenario, house: u32) -> i64 {
    s.sim
        .counter(ScopeTarget::House(HouseId(house)), s.produced_count)
        .unwrap()
}

fn unit(s: &Scenario, template: TemplateId) -> Option<EntityId> {
    s.sim
        .entities()
        .find(|&id| s.sim.template(id) == Some(template))
}

#[test]
fn admission_is_atomic_and_bad_player_requests_do_not_stop_the_frame() {
    let mut s = scenario();
    s.sim
        .step(&[spawn(s.factory, 0, 2, 2), spawn(s.factory, 1, 5, 5)])
        .unwrap();
    let factories: Vec<_> = s.sim.entities().collect();
    let [factory, foreign] = factories[..] else {
        panic!("two factories")
    };
    s.sim
        .step(&[
            Command::Despawn { entity: foreign },
            spawn(s.factory, 1, 5, 5),
        ])
        .unwrap();
    let replacement = s.sim.entities().find(|&id| id != factory).unwrap();
    assert_ne!(foreign, replacement);
    s.sim
        .step(&[
            request(99, factory, s.abilities[0]),
            request(0, foreign, s.abilities[0]),
            request(0, replacement, s.abilities[0]),
            Command::AddCounter {
                target: ScopeTarget::House(HouseId(0)),
                counter: s.money,
                delta: 50,
            },
            request(0, factory, s.abilities[0]),
            request(0, factory, s.abilities[1]),
            request(0, factory, s.abilities[0]),
        ])
        .unwrap();
    let queue = s.sim.production_queue(factory);
    assert_eq!(queue.len(), 2);
    assert_eq!(queue[0].ability, s.abilities[0]);
    assert_eq!(queue[1].ability, s.abilities[1]);
    assert_eq!(balance(&s, 0), 100);
    assert_eq!(balance(&s, 1), 250);
    assert!(s.sim.production_queue(replacement).is_empty());
    let kinds: Vec<_> = s
        .sim
        .production_diagnostics()
        .iter()
        .map(|d| d.kind)
        .collect();
    assert!(kinds.contains(&ProductionDiagnosticKind::InvalidHouse));
    assert!(kinds.contains(&ProductionDiagnosticKind::InvalidFactory));
    assert!(kinds.contains(&ProductionDiagnosticKind::NotOwner));
    assert!(kinds.contains(&ProductionDiagnosticKind::QueueFull));
    // Full capacity rejects despite sufficient funds.
    s.sim.step(&[request(0, factory, s.abilities[0])]).unwrap();
    assert_eq!(balance(&s, 0), 100);
    assert_eq!(s.sim.production_queue(factory).len(), 2);
}

#[test]
fn insufficient_funds_does_not_claim_a_slot_or_charge_a_partial_fee() {
    let mut s = scenario();
    s.sim.set_rule_trace_enabled(true);
    s.sim.step(&[spawn(s.factory, 0, 2, 2)]).unwrap();
    let factory = s.sim.entities().next().unwrap();
    s.sim
        .step(&[
            Command::AddCounter {
                target: ScopeTarget::House(HouseId(0)),
                counter: s.money,
                delta: -200,
            },
            request(0, factory, s.abilities[0]),
        ])
        .unwrap();
    assert_eq!(balance(&s, 0), 50);
    assert!(s.sim.production_queue(factory).is_empty());
    assert_eq!(
        s.sim.production_diagnostics()[0].kind,
        ProductionDiagnosticKind::InsufficientFunds
    );
    assert!(s.sim.rule_trace().iter().any(|record| {
        record.context.subject == Some(ScopeTarget::Entity(factory))
            && matches!(record.event, RuleTraceEvent::ProductionDiagnostic {
                ability: Some(ability), kind: ProductionDiagnosticKind::InsufficientFunds,
            } if ability == s.abilities[0])
    }));
    s.sim
        .step(&[
            Command::AddCounter {
                target: ScopeTarget::House(HouseId(0)),
                counter: s.money,
                delta: 50,
            },
            request(0, factory, s.abilities[0]),
        ])
        .unwrap();
    assert_eq!(balance(&s, 0), 0);
    assert_eq!(s.sim.production_queue(factory).len(), 1);
    assert_eq!(s.sim.production_queue(factory)[0].id.0, 0);
}

#[test]
fn fifo_starts_the_next_charge_only_after_real_launch_and_retries_blocked_exits() {
    let mut s = scenario();
    s.sim
        .step(&[
            spawn(s.factory, 0, 2, 2),
            spawn(s.blocker, 0, 3, 2),
            spawn(s.blocker, 0, 2, 3),
        ])
        .unwrap();
    let ids: Vec<_> = s.sim.entities().collect();
    let [factory, first_blocker, second_blocker] = ids[..] else {
        panic!("factory and two blockers")
    };
    s.sim
        .step(&[
            request(0, factory, s.abilities[0]),
            request(0, factory, s.abilities[1]),
        ])
        .unwrap();
    let initial = s.sim.production_queue(factory);
    assert_eq!(initial[0].due_frame, Some(s.sim.frame() + 2));
    assert_eq!(initial[1].due_frame, None);
    s.sim.step(&[]).unwrap();
    s.sim.step(&[]).unwrap();
    s.sim.step(&[]).unwrap();
    assert!(unit(&s, s.unit_a).is_none());
    assert_eq!(s.sim.production_queue(factory)[1].due_frame, None);
    s.sim
        .step(&[Command::Despawn {
            entity: second_blocker,
        }])
        .unwrap();
    let a = unit(&s, s.unit_a).unwrap();
    assert_eq!(s.sim.position(a), Some(position(2, 3)));
    let queue = s.sim.production_queue(factory);
    assert_eq!(queue.len(), 1);
    assert_eq!(queue[0].ability, s.abilities[1]);
    assert_eq!(queue[0].due_frame, Some(s.sim.frame() + 2));
    s.sim
        .step(&[Command::Despawn {
            entity: first_blocker,
        }])
        .unwrap();
    assert!(unit(&s, s.unit_b).is_none());
    s.sim.step(&[]).unwrap();
    let b = unit(&s, s.unit_b).unwrap();
    assert_eq!(s.sim.position(b), Some(position(3, 2)));
    assert!(s.sim.production_queue(factory).is_empty());
    assert_eq!(count(&s, 0), 2);
}

#[test]
fn cancellation_and_destruction_refund_payer_with_counter_cap_and_reused_slot() {
    let mut s = scenario();
    s.sim.step(&[spawn(s.factory, 0, 2, 2)]).unwrap();
    let factory = s.sim.entities().next().unwrap();
    s.sim
        .step(&[
            request(0, factory, s.abilities[0]),
            request(0, factory, s.abilities[1]),
        ])
        .unwrap();
    let queue = s.sim.production_queue(factory);
    s.sim
        .step(&[
            Command::AddCounter {
                target: ScopeTarget::House(HouseId(0)),
                counter: s.money,
                delta: 230,
            },
            Command::CancelOperation {
                house: HouseId(1),
                operation: engine_sim::OperationId::EntityProduction {
                    entity: factory,
                    order: queue[0].id,
                },
            },
            Command::CancelOperation {
                house: HouseId(0),
                operation: engine_sim::OperationId::EntityProduction {
                    entity: factory,
                    order: queue[0].id,
                },
            },
        ])
        .unwrap();
    assert_eq!(balance(&s, 0), 300);
    assert_eq!(balance(&s, 1), 250);
    assert_eq!(s.sim.production_queue(factory).len(), 1);
    assert_eq!(s.sim.production_queue(factory)[0].id, queue[1].id);
    assert_eq!(
        s.sim.production_queue(factory)[0].due_frame,
        Some(s.sim.frame() + 2)
    );
    s.sim
        .step(&[
            Command::AddCounter {
                target: ScopeTarget::House(HouseId(0)),
                counter: s.money,
                delta: -80,
            },
            Command::Despawn { entity: factory },
            spawn(s.factory, 1, 2, 2),
        ])
        .unwrap();
    let replacement = s.sim.entities().next().unwrap();
    assert_ne!(factory, replacement);
    assert!(s.sim.production_queue(replacement).is_empty());
    assert_eq!(balance(&s, 0), 300);
    assert_eq!(balance(&s, 1), 250);
    s.sim
        .step(&[request(1, replacement, s.abilities[0])])
        .unwrap();
    let new_queue = s.sim.production_queue(replacement);
    assert_eq!(new_queue.len(), 1);
    assert!(new_queue[0].id > queue[1].id);
    assert_eq!(balance(&s, 1), 150);
}

#[test]
fn spawn_settles_before_produced_and_source_and_payer_are_bound_once() {
    let mut s = scenario();
    s.sim
        .step(&[
            spawn(s.factory, 0, 1, 1),
            spawn(s.factory, 1, 5, 5),
            spawn(s.unit_a, 0, 0, 0),
        ])
        .unwrap();
    let factories: Vec<_> = s
        .sim
        .entities()
        .filter(|&id| s.sim.template(id) == Some(s.factory))
        .collect();
    let direct = unit(&s, s.unit_a).unwrap();
    assert!(s.sim.has_tag(ScopeTarget::Entity(direct), s.spawned));
    assert!(!s.sim.has_tag(ScopeTarget::Entity(direct), s.produced));
    assert_eq!(count(&s, 0), 0);
    s.sim
        .step(&[
            request(0, factories[0], s.abilities[1]),
            request(1, factories[1], s.abilities[1]),
        ])
        .unwrap();
    s.sim.step(&[]).unwrap();
    s.sim.step(&[]).unwrap();
    let units: Vec<_> = s
        .sim
        .entities()
        .filter(|&id| s.sim.template(id) == Some(s.unit_b))
        .collect();
    assert_eq!(units.len(), 2);
    for id in units {
        assert!(s.sim.has_tag(ScopeTarget::Entity(id), s.spawned));
        assert!(s.sim.has_tag(ScopeTarget::Entity(id), s.produced));
    }
    for factory in factories {
        assert!(s.sim.has_tag(ScopeTarget::Entity(factory), s.source));
    }
    assert_eq!((count(&s, 0), count(&s, 1)), (1, 1));
    s.sim.step(&[]).unwrap();
    assert_eq!((count(&s, 0), count(&s, 1)), (1, 1));
}

#[test]
fn a_unit_killed_by_on_spawn_never_fires_produced() {
    let mut s = scenario();
    s.sim.step(&[spawn(s.factory, 0, 2, 2)]).unwrap();
    let factory = s.sim.entities().next().unwrap();
    s.sim.step(&[request(0, factory, s.abilities[2])]).unwrap();
    s.sim.step(&[]).unwrap();
    s.sim.step(&[]).unwrap();
    assert_eq!(s.sim.entities().count(), 1);
    assert_eq!(count(&s, 0), 0);
    assert!(s.sim.production_queue(factory).is_empty());
}

#[test]
fn same_frame_exit_contention_and_queue_admission_are_deterministic() {
    fn setup() -> (Scenario, EntityId, EntityId) {
        let mut s = scenario();
        s.sim
            .step(&[
                spawn(s.factory, 0, 2, 2),
                spawn(s.factory, 1, 3, 1),
                spawn(s.blocker, 0, 4, 1),
            ])
            .unwrap();
        let factories: Vec<_> = s
            .sim
            .entities()
            .filter(|&id| s.sim.template(id) == Some(s.factory))
            .collect();
        let (first, second) = (factories[0], factories[1]);
        s.sim
            .step(&[
                request(0, first, s.abilities[0]),
                request(0, first, s.abilities[1]),
                request(1, second, s.abilities[1]),
            ])
            .unwrap();
        (s, first, second)
    }
    let (mut a, first, second) = setup();
    let (mut b, first_b, _) = setup();
    assert_eq!(a.sim.state_hash(), b.sim.state_hash());
    a.sim
        .step(&[Command::AddCounter {
            target: ScopeTarget::House(HouseId(0)),
            counter: a.money,
            delta: 50,
        }])
        .unwrap();
    b.sim
        .step(&[Command::AddCounter {
            target: ScopeTarget::House(HouseId(0)),
            counter: b.money,
            delta: 50,
        }])
        .unwrap();
    // Commands see the still-full queue before the first launch frees a slot.
    a.sim.step(&[request(0, first, a.abilities[0])]).unwrap();
    b.sim.step(&[request(0, first_b, b.abilities[0])]).unwrap();
    assert_eq!(a.sim.state_hash(), b.sim.state_hash());
    assert_eq!(a.sim.production_queue(first).len(), 1);
    assert_eq!(a.sim.production_queue(second).len(), 1);
    assert_eq!(balance(&a, 0), 100);
    assert_eq!(
        a.sim.production_diagnostics()[0].kind,
        ProductionDiagnosticKind::QueueFull
    );
    let winner = unit(&a, a.unit_a).unwrap();
    assert_eq!(a.sim.position(winner), Some(position(3, 2)));
    assert!(unit(&a, a.unit_b).is_none());
    a.sim.step(&[Command::Despawn { entity: winner }]).unwrap();
    let launched = unit(&a, a.unit_b).unwrap();
    assert_eq!(a.sim.owner(launched), Some(HouseId(1)));
    assert_eq!(a.sim.position(launched), Some(position(3, 2)));
}

#[test]
fn unsupported_ability_fields_and_event_enqueue_are_rejected_at_initialization() {
    let fixture = include_str!("../fixtures/production.ini");
    let compiled = compile_ini("production.ini", fixture).unwrap();
    let factory = compiled.symbols.template("Factory").unwrap();
    let error = match Sim::try_new(compiled.rules, 2) {
        Ok(_) => panic!("mapless production accepted"),
        Err(error) => error,
    };
    assert!(
        error
            .unsupported_operations
            .contains(&RuntimeUnsupported::Entity(factory))
    );

    {
        let modified = fixture.replacen(
            "TriggerMode=Active",
            &format!(
                "TriggerMode=Active\nStartCondition={}",
                vec!["Cond_Always()"; 4097].join(",")
            ),
            1,
        );
        let compiled = compile_ini("unsupported.ini", &modified).unwrap();
        let factory = compiled.symbols.template("Factory").unwrap();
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
        let error = match Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map,
        ) {
            Ok(_) => panic!("unsupported production ability accepted"),
            Err(error) => error,
        };
        assert!(
            error
                .unsupported_operations
                .contains(&RuntimeUnsupported::Entity(factory))
        );
    }
    let modified = fixture.replace(
        "Eff_SetTag(Self,Spawned,true)",
        "Eff_EnqueueAbility(OwnerHouse,BuildA)",
    );
    let compiled = compile_ini("unsupported-effect.ini", &modified).unwrap();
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
    let error = match Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    ) {
        Ok(_) => panic!("non-entity enqueue selector accepted"),
        Err(error) => error,
    };
    assert!(
        error
            .unsupported_operations
            .iter()
            .any(|entry| matches!(entry, RuntimeUnsupported::Event(_)))
    );
}

// Attacker, observer and victim factory are ordered by their spawn slots.
// The observer's OnSpawn must see the victim payer's refund event in the same frame.
fn production_destruction_case(explicit_destroy: bool, merge_debit: bool) {
    let fixture = include_str!("../fixtures/production-lifecycle.ini");
    let mut ini = if explicit_destroy {
        fixture.replace("Eff_DealDamage(Target,1)", "Eff_DestroyEntity(Target)")
    } else {
        fixture.to_owned()
    };
    if merge_debit {
        ini = ini.replace(
            "Effect=Eff_SearchArea(Self,VictimArea,AttackLeaf)",
            "Effect=Eff_SearchArea(Self,VictimArea,AttackLeaf),Eff_AddCounter(OwnerHouse,Money,-100)",
        );
    }
    let compiled = compile_ini("production-lifecycle.ini", &ini).unwrap();
    let factory = compiled.symbols.template("Factory").unwrap();
    let victim_template = compiled.symbols.template("VictimFactory").unwrap();
    let observer_template = compiled.symbols.template("Observer").unwrap();
    let never = compiled.symbols.template("NeverProduced").unwrap();
    let replacement = compiled.symbols.template("Replacement").unwrap();
    let observed = compiled.symbols.tag("Observed").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let abilities = compiled.rules.entities[factory.0 as usize]
        .abilities
        .clone();
    let victim_ability = compiled.rules.entities[victim_template.0 as usize].abilities[0];
    let map = Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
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
    sim.step(&[
        spawn(factory, 0, 1, 1),
        spawn(factory, 0, 5, 1),
        spawn(victim_template, 0, 2, 3),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let [attacking_factory, observing_factory, victim] = ids[..] else {
        panic!("three factories")
    };
    sim.step(&[
        request(0, attacking_factory, abilities[0]),
        request(0, observing_factory, abilities[1]),
        request(0, victim, victim_ability),
    ])
    .unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(0));
    if merge_debit {
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::House(HouseId(0)),
            counter: money,
            delta: 50,
        }])
        .unwrap();
    } else {
        sim.step(&[]).unwrap();
    }
    sim.step(&[]).unwrap();
    assert!(!sim.is_alive(victim));
    assert!(sim.production_queue(victim).is_empty());
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), money),
        Some(if merge_debit { 50 } else { 100 })
    );
    assert!(sim.entities().all(|id| sim.template(id) != Some(never)));
    let observer = sim
        .entities()
        .find(|&id| sim.template(id) == Some(observer_template))
        .unwrap();
    assert_ne!(victim, observer);
    assert_eq!(
        sim.has_tag(ScopeTarget::Entity(observer), observed),
        !merge_debit
    );
    sim.step(&[spawn(replacement, 0, 2, 3)]).unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), money),
        Some(if merge_debit { 50 } else { 100 })
    );
    assert!(sim.entities().all(|id| sim.template(id) != Some(never)));
}

#[test]
fn lethal_damage_refund_event_settles_before_next_same_frame_output() {
    production_destruction_case(false, false);
}

#[test]
fn eca_destroyed_same_due_factory_cannot_launch_or_refund_twice() {
    production_destruction_case(true, false);
}

#[test]
fn eca_destroy_refund_and_same_bucket_debit_merge_before_clamping() {
    production_destruction_case(true, true);
}

#[test]
fn footprint_exit_budget_defers_an_entire_ready_order() {
    let offsets = |first_x| {
        (0..16)
            .flat_map(move |y| (first_x..first_x + 16).map(move |x| format!("Offset({x},{y})")))
            .collect::<Vec<_>>()
            .join(",")
    };
    let ini = format!(
        "\
[Entity:Factory]
Abilities=Build
[Entity:Large]
Footprint={}
[Ability:Build]
TriggerMode=Active
QueueManager=Queue
ChargeTime=1
ProduceEntity=Large
[QueueManager:Queue]
ExitOffsets={}",
        offsets(0),
        offsets(1)
    );
    let compiled = compile_ini("footprint-exit-budget.ini", &ini).unwrap();
    let factory = compiled.symbols.template("Factory").unwrap();
    let large = compiled.symbols.template("Large").unwrap();
    let ability = compiled.symbols.ability("Build").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..32)
                .flat_map(|y| {
                    (0..64).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: (2..=17).contains(&x) && (1..=16).contains(&y),
                                edges: 15,
                            },
                        )
                    })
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
    sim.step(&[spawn(factory, 0, 1, 1), spawn(factory, 0, 40, 1)])
        .unwrap();
    let factories: Vec<_> = sim.entities().collect();
    sim.step(&[
        request(0, factories[0], ability),
        request(0, factories[1], ability),
    ])
    .unwrap();
    let original_due = sim.production_queue(factories[1])[0].due_frame;
    sim.step(&[]).unwrap();
    let work = sim.production_work();
    assert_eq!(work.exit_cell_budget_used, 65_536);
    assert!(work.exit_budget_deferred);
    assert_eq!(
        sim.production_queue(factories[1])[0].due_frame,
        original_due
    );
    assert!(sim.entities().all(|id| sim.template(id) != Some(large)));
    sim.step(&[]).unwrap();
    assert_eq!(sim.production_queue(factories[0]).len(), 1);
    assert!(sim.production_queue(factories[1]).is_empty());
    let child = sim
        .entities()
        .find(|&id| sim.template(id) == Some(large))
        .unwrap();
    assert_eq!(sim.position(child), Some(position(41, 1)));
}
