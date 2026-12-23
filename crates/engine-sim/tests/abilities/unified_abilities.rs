// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

pub mod active_summon_transfer;
pub mod m4c_active_cast;
pub mod m4c_cast_context;
pub mod m4c_status_cost;
pub mod m4c_weapon_cost;
pub mod priority_status_observation;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    AbilityTarget, Command, HouseId, HouseSetup, OperationId, Position, ScopeTarget, Sim,
};
use std::sync::Arc;

fn map() -> Arc<StaticMap> {
    Arc::new(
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
    )
}

#[test]
fn selected_house_order_stays_in_queue_and_does_not_replay_after_caster_loss() {
    let compiled = compile_ini(
        "unified-research-target.ini",
        include_str!("../fixtures/unified_research_target.ini"),
    )
    .unwrap();
    let lab = compiled.symbols.template("Lab").unwrap();
    let ability = compiled.symbols.ability("Research").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let progress = compiled.symbols.counter("Progress").unwrap();
    let research = compiled.symbols.counter("Research").unwrap();
    let manager = compiled.rules.abilities[ability.0 as usize]
        .queue_manager
        .unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: lab,
            house: HouseId(0),
            position: position(1, 1),
        },
        Command::Spawn {
            template: lab,
            house: HouseId(0),
            position: position(5, 5),
        },
    ])
    .unwrap();
    let labs: Vec<_> = sim.entities().collect();
    let request = Command::RequestAbility {
        house: HouseId(0),
        caster: labs[0].into(),
        ability,
    };
    sim.step(&[request.clone(), request]).unwrap();
    let orders = sim.house_production_queue(HouseId(0), manager);
    assert_eq!(orders.len(), 2);
    let second_operation = OperationId::HouseProduction {
        manager,
        order: orders[1].id,
    };
    assert_eq!(
        sim.observe_production_operation(HouseId(0), second_operation)
            .unwrap()
            .cast,
        None
    );
    for _ in 0..4 {
        if sim.cast_sessions(labs[0]).into_iter().next().is_some() {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let cast = sim
        .cast_sessions(labs[0])
        .into_iter()
        .next()
        .expect("first queued selection")
        .id;
    let select = |caster, cast, stage| Command::SelectAbilityTarget {
        stage,
        attempt: 0,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(caster),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 3, y: 3 }),
    };
    sim.step(&[select(labs[0], cast, 0)]).unwrap();
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), progress),
        Some(1)
    );
    assert_eq!(sim.house_production_queue(HouseId(0), manager).len(), 2);
    let operation = OperationId::HouseProduction {
        manager,
        order: orders[0].id,
    };
    let cast_operation = OperationId::Cast {
        caster: labs[0].into(),
        cast,
    };
    sim.step(&[Command::SetOperationHold {
        house: HouseId(0),
        operation: cast_operation,
        held: true,
    }])
    .unwrap();
    sim.step(&[select(labs[0], cast, 1)]).unwrap();
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), research),
        Some(0)
    );
    let view = |sim: &Sim| {
        sim.observe_production(HouseId(0), engine_sim::UiQueueRef::House { manager })
            .unwrap()
    };
    assert!(view(&sim).orders[0].held);
    sim.step(&[Command::SetOperationHold {
        house: HouseId(0),
        operation,
        held: false,
    }])
    .unwrap();
    assert!(!view(&sim).orders[0].held);
    sim.step(&[Command::SetOperationHold {
        house: HouseId(0),
        operation,
        held: true,
    }])
    .unwrap();
    assert!(view(&sim).orders[0].held);
    sim.step(&[Command::SetOperationHold {
        house: HouseId(0),
        operation: cast_operation,
        held: false,
    }])
    .unwrap();
    assert!(!view(&sim).orders[0].held);
    sim.step(&[Command::SetOperationHold {
        house: HouseId(0),
        operation,
        held: true,
    }])
    .unwrap();
    sim.step(&[Command::Despawn { entity: labs[0] }]).unwrap();
    // The first cast already committed its Mark step, so its prepayment is locked.
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(40));
    assert_eq!(sim.house_production_queue(HouseId(0), manager).len(), 1);
    for _ in 0..4 {
        if sim.cast_sessions(labs[1]).into_iter().next().is_some() {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let cast = sim
        .cast_sessions(labs[1])
        .into_iter()
        .next()
        .expect("remaining order reassigned")
        .id;
    assert_eq!(
        sim.observe_production_operation(HouseId(0), second_operation)
            .unwrap()
            .cast,
        Some((labs[1], cast))
    );
    sim.step(&[select(labs[1], cast, 0)]).unwrap();
    sim.step(&[select(labs[1], cast, 1)]).unwrap();
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), progress),
        Some(2)
    );
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), research),
        Some(1)
    );
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(40));
    assert!(sim.house_production_queue(HouseId(0), manager).is_empty());
}

fn position(x: i64, y: i64) -> Position {
    Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits((y << 32) + (1 << 31)),
    }
}

#[test]
fn house_research_queue_holds_refunds_and_completes_without_a_product() {
    let compiled = compile_ini(
        "unified-research.ini",
        include_str!("../fixtures/unified_research.ini"),
    )
    .unwrap();
    let lab = compiled.symbols.template("Lab").unwrap();
    let ability = compiled.symbols.ability("Research").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let research = compiled.symbols.counter("Research").unwrap();
    let manager = compiled.rules.abilities[ability.0 as usize]
        .queue_manager
        .unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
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
        map(),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: lab,
            house: HouseId(0),
            position: position(1, 1),
        },
        Command::Spawn {
            template: lab,
            house: HouseId(1),
            position: position(5, 5),
        },
    ])
    .unwrap();
    let labs: Vec<_> = sim.entities().collect();
    let request = Command::RequestAbility {
        house: HouseId(0),
        caster: labs[0].into(),
        ability,
    };
    sim.step(std::slice::from_ref(&request)).unwrap();
    let order = sim.house_production_queue(HouseId(0), manager)[0].id;
    let operation = OperationId::HouseProduction { manager, order };
    sim.step(&[Command::SetOperationHold {
        house: HouseId(0),
        operation,
        held: true,
    }])
    .unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(70));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), research),
        Some(0)
    );
    assert_eq!(sim.house_production_queue(HouseId(0), manager).len(), 1);
    sim.step(&[Command::CancelOperation {
        house: HouseId(0),
        operation,
    }])
    .unwrap();
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), money),
        Some(100)
    );
    assert!(sim.house_production_queue(HouseId(0), manager).is_empty());
    sim.step(&[request]).unwrap();
    for _ in 0..6 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(70));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), research),
        Some(1)
    );
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(1)), money),
        Some(100)
    );
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(1)), research),
        Some(0)
    );
    assert!(sim.house_production_queue(HouseId(0), manager).is_empty());
    assert_eq!(sim.entities().count(), 2);
}

#[test]
fn product_effect_and_payment_wait_together_for_a_free_exit() {
    let compiled = compile_ini(
        "unified-product.ini",
        include_str!("../fixtures/unified_product.ini"),
    )
    .unwrap();
    let factory = compiled.symbols.template("Factory").unwrap();
    let blocker = compiled.symbols.template("Blocker").unwrap();
    let child = compiled.symbols.template("Child").unwrap();
    let ability = compiled.symbols.ability("Build").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let completed = compiled.symbols.counter("Completed").unwrap();
    let linked = compiled.symbols.counter("SpawnLinked").unwrap();
    let ejected = compiled.symbols.counter("Ejected").unwrap();
    let produced = compiled.symbols.counter("Produced").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: factory,
            house: HouseId(0),
            position: position(1, 1),
        },
        Command::Spawn {
            template: blocker,
            house: HouseId(0),
            position: position(2, 1),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: ids[0].into(),
        ability,
    }])
    .unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    let counter = |sim: &Sim, id| sim.counter(ScopeTarget::House(HouseId(0)), id);
    assert_eq!(counter(&sim, money), Some(100));
    assert_eq!(counter(&sim, completed), Some(0));
    assert_eq!(counter(&sim, linked), Some(0));
    assert_eq!(sim.production_queue(ids[0]).len(), 1);
    assert!(sim.entities().all(|id| sim.template(id) != Some(child)));
    sim.step(&[Command::Despawn { entity: ids[1] }]).unwrap();
    for _ in 0..4 {
        if sim.entities().any(|id| sim.template(id) == Some(child)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(counter(&sim, money), Some(70));
    assert_eq!(counter(&sim, completed), Some(1));
    assert_eq!(counter(&sim, linked), Some(1));
    assert_eq!(counter(&sim, ejected), Some(1));
    assert_eq!(counter(&sim, produced), Some(1));
    assert!(sim.production_queue(ids[0]).is_empty());
}

#[test]
fn active_and_queued_ballistic_birth_notify_once_and_reach_their_targets() {
    let compiled = compile_ini(
        "unified-ballistic.ini",
        include_str!("../fixtures/unified_ballistic.ini"),
    )
    .unwrap();
    let caster = compiled.symbols.template("Caster").unwrap();
    let factory = compiled.symbols.template("Factory").unwrap();
    let bolt = compiled.symbols.template("Bolt").unwrap();
    let launch = compiled.symbols.ability("Launch").unwrap();
    let build = compiled.symbols.ability("Build").unwrap();
    let spawned = compiled.symbols.counter("Spawned").unwrap();
    let arrived = compiled.symbols.counter("Arrived").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: caster,
            house: HouseId(0),
            position: position(1, 1),
        },
        Command::Spawn {
            template: factory,
            house: HouseId(0),
            position: position(1, 5),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(&[
        Command::RequestAbility {
            house: HouseId(0),
            caster: ids[0].into(),
            ability: launch,
        },
        Command::RequestAbility {
            house: HouseId(0),
            caster: ids[1].into(),
            ability: build,
        },
    ])
    .unwrap();
    let cast = sim
        .cast_sessions(ids[0])
        .into_iter()
        .next()
        .expect("direct selection")
        .id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(ids[0]),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 6, y: 1 }),
    }])
    .unwrap();
    assert_eq!(
        sim.entities()
            .filter(|&id| sim.template(id) == Some(bolt))
            .count(),
        2
    );
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), spawned),
        Some(2)
    );
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), spawned),
        Some(2)
    );
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), arrived),
        Some(2)
    );
    assert!(sim.entities().all(|id| sim.template(id) != Some(bolt)));
}

#[test]
fn successful_product_that_destroys_its_factory_is_not_refunded() {
    let compiled = compile_ini(
        "unified-self-destroy.ini",
        include_str!("../fixtures/unified_self_destroy.ini"),
    )
    .unwrap();
    let factory = compiled.symbols.template("Factory").unwrap();
    let child = compiled.symbols.template("Child").unwrap();
    let ability = compiled.symbols.ability("Build").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let completed = compiled.symbols.counter("Completed").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: factory,
        house: HouseId(0),
        position: position(1, 1),
    }])
    .unwrap();
    let factory_id = sim.entities().next().unwrap();
    let request = Command::RequestAbility {
        house: HouseId(0),
        caster: factory_id.into(),
        ability,
    };
    sim.step(&[request.clone(), request]).unwrap();
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(70));
    assert_eq!(
        sim.counter(ScopeTarget::House(HouseId(0)), completed),
        Some(1)
    );
    assert_eq!(
        sim.entities()
            .filter(|&id| sim.template(id) == Some(child))
            .count(),
        1
    );
    assert!(sim.entities().all(|id| sim.template(id) != Some(factory)));
}

#[test]
fn produced_event_can_enqueue_after_order_releases_capacity() {
    for composite in [false, true] {
        let fixture = include_str!("../fixtures/unified_enqueue_on_produced.ini");
        let input = if composite {
            fixture.to_owned()
        } else {
            fixture.replace("Effects=Eff_AddCounter(OwnerHouse,Done,1)", "")
        };
        let compiled = compile_ini("unified-enqueue.ini", &input).unwrap();
        let factory = compiled.symbols.template("Factory").unwrap();
        let child = compiled.symbols.template("Child").unwrap();
        let ability = compiled.symbols.ability("Build").unwrap();
        let done = compiled.symbols.counter("Done").unwrap();
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map(),
        )
        .unwrap();
        sim.step(&[Command::Spawn {
            template: factory,
            house: HouseId(0),
            position: position(1, 1),
        }])
        .unwrap();
        let factory_id = sim.entities().next().unwrap();
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: factory_id.into(),
            ability,
        }])
        .unwrap();
        for _ in 0..4 {
            if sim.entities().any(|id| sim.template(id) == Some(child)) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), done),
            Some(i64::from(composite))
        );
        assert_eq!(sim.production_work().produced, 1);
        assert_eq!(
            sim.production_queue(factory_id).len(),
            1,
            "OnProduced must claim the released slot"
        );
        let product = sim
            .entities()
            .find(|&id| sim.template(id) == Some(child))
            .unwrap();
        sim.step(&[Command::Despawn { entity: product }]).unwrap();
        for _ in 0..4 {
            if sim.entities().any(|id| sim.template(id) == Some(child)) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert!(sim.entities().any(|id| sim.template(id) == Some(child)));
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), done),
            Some(i64::from(composite) * 2)
        );
        assert_eq!(
            sim.production_queue(factory_id).len(),
            1,
            "second OnProduced must claim the released slot"
        );
    }
}

#[test]
fn parallel_house_orders_bind_independent_available_casters() {
    let compiled = compile_ini(
        "unified-parallel.ini",
        include_str!("../fixtures/unified_parallel.ini"),
    )
    .unwrap();
    let lab = compiled.symbols.template("Lab").unwrap();
    let ability = compiled.symbols.ability("Research").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let done = compiled.symbols.counter("Done").unwrap();
    let manager = compiled.rules.abilities[ability.0 as usize]
        .queue_manager
        .unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: lab,
            house: HouseId(0),
            position: position(1, 1),
        },
        Command::Spawn {
            template: lab,
            house: HouseId(0),
            position: position(5, 5),
        },
    ])
    .unwrap();
    let labs: Vec<_> = sim.entities().collect();
    let request = Command::RequestAbility {
        house: HouseId(0),
        caster: labs[0].into(),
        ability,
    };
    sim.step(&[request.clone(), request]).unwrap();
    let orders = sim.house_production_queue(HouseId(0), manager);
    assert_eq!(orders.len(), 2);
    for _ in 0..4 {
        if labs
            .iter()
            .all(|&lab| sim.cast_sessions(lab).into_iter().next().is_some())
        {
            break;
        }
        sim.step(&[]).unwrap();
    }
    let casts: Vec<_> = labs
        .iter()
        .map(|&lab| {
            sim.cast_sessions(lab)
                .into_iter()
                .next()
                .expect("each parallel order needs a caster")
                .id
        })
        .collect();
    assert_ne!(casts[0], casts[1]);
    assert_eq!(
        sim.house_production_queue(HouseId(0), manager)
            .iter()
            .map(|o| o.id)
            .collect::<Vec<_>>(),
        orders.iter().map(|o| o.id).collect::<Vec<_>>()
    );
    sim.step(&[
        Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(0),
            caster: engine_sim::AbilityCaster::Entity(labs[0]),
            cast: casts[0],
            target: AbilityTarget::Cell(CellCoord { x: 3, y: 3 }),
        },
        Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(0),
            caster: engine_sim::AbilityCaster::Entity(labs[1]),
            cast: casts[1],
            target: AbilityTarget::Cell(CellCoord { x: 4, y: 4 }),
        },
    ])
    .unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(2));
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(80));
    assert!(sim.house_production_queue(HouseId(0), manager).is_empty());
}

#[test]
fn ordinary_parallel_birth_does_not_complete_another_cast_on_the_factory() {
    let compiled = compile_ini(
        "unified-parallel-mixed.ini",
        include_str!("../fixtures/unified_parallel_mixed.ini"),
    )
    .unwrap();
    let factory = compiled.symbols.template("Factory").unwrap();
    let child = compiled.symbols.template("Child").unwrap();
    let research = compiled.symbols.ability("Research").unwrap();
    let build = compiled.symbols.ability("Build").unwrap();
    let done = compiled.symbols.counter("Done").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: factory,
        house: HouseId(0),
        position: position(1, 1),
    }])
    .unwrap();
    let id = sim.entities().next().unwrap();
    sim.step(&[
        Command::RequestAbility {
            house: HouseId(0),
            caster: id.into(),
            ability: research,
        },
        Command::RequestAbility {
            house: HouseId(0),
            caster: id.into(),
            ability: build,
        },
    ])
    .unwrap();
    for _ in 0..4 {
        if sim.entities().any(|id| sim.template(id) == Some(child)) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.production_work().produced, 1);
    assert_eq!(sim.production_queue(id).len(), 1);
    let cast = sim
        .cast_sessions(id)
        .into_iter()
        .next()
        .expect("research must still await selection")
        .id;
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(0));
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(id),
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 3, y: 3 }),
    }])
    .unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), done), Some(1));
    assert!(sim.production_queue(id).is_empty());
}
