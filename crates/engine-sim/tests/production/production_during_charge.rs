// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, CounterId, QueueManagerId, TemplateId, compile_ini};
use engine_sim::{
    Command, EntityId, HouseId, HouseSetup, OperationId, Position, ProductionDiagnosticKind,
    ScopeTarget, Sim,
};

const RULES: &str = r#"
[Tag:HostTag]
[Counter:Money]
Scope=House
Min=0
Max=30000
Initial=INITIAL
[Counter:Enter]
Scope=Entity
Min=0
Max=10
Initial=0
[Counter:Exit]
Scope=Entity
Min=0
Max=10
Initial=0
[Counter:Stop]
Scope=Entity
Min=0
Max=10
Initial=0
[Counter:Fast]
Scope=Entity
Min=0
Max=10
Initial=0
[Entity:Host]
Tags=HostTag
Container.Capacity=1
[Entity:Factory]
Abilities=Build
Events=Enter,Exit,Stop,Fast
[Entity:Unit]
[Filter:Host]
RequireTags=HostTag
[SearchArea:Host]
Radius=3
IndexTag=HostTag
TargetFilter=Host
[Effect:Load]
Op=Eff_EnterContainer(Self,Target)
[Event:Enter]
Event=OnCounterChanged(Enter)
Effect=Eff_SearchArea(Self,Host,Load)
[Event:Exit]
Event=OnCounterChanged(Exit)
Effect=Eff_ExitContainer(Self)
[Event:Stop]
Event=OnCounterChanged(Stop)
Effect=Eff_SetModifier(Self,Self,BuildSpeed,0)
[Event:Fast]
Event=OnCounterChanged(Fast)
Effect=Eff_SetModifier(Self,Self,BuildSpeed,2)
[QueueManager:Q]
Scope=SCOPE
Capacity=4
ExitOffsets=Offset(1,0),Offset(0,1)
[Ability:Build]
TriggerMode=Active
QueueManager=Q
ChargeModifier=BuildSpeed
ChargeTime=4
ProduceEntity=Unit
CostMode=DuringCharge
Cost=Money(40)
"#;

#[path = "opening_price.rs"]
mod opening_price;

struct Case {
    sim: Sim,
    factory_type: TemplateId,
    host_type: TemplateId,
    unit_type: TemplateId,
    factory: EntityId,
    ability: AbilityId,
    manager: QueueManagerId,
    money: CounterId,
    enter: CounterId,
    exit: CounterId,
    stop: CounterId,
    fast: CounterId,
}

fn pos(x: i32, y: i32) -> Position {
    let axis = |v: i32| SimFixed::from_bits((i64::from(v) << 32) + (1 << 31));
    Position {
        x: axis(x),
        y: axis(y),
    }
}

fn spawn(template: TemplateId, x: i32, y: i32) -> Command {
    Command::Spawn {
        template,
        house: HouseId(0),
        position: pos(x, y),
    }
}

fn setup(scope: &str, initial: i64) -> Case {
    let ini = RULES
        .replace("SCOPE", scope)
        .replace("INITIAL", &initial.to_string());
    setup_rules(&ini)
}

fn setup_rules(ini: &str) -> Case {
    setup_houses(ini, 1)
}

fn setup_houses(ini: &str, count: u8) -> Case {
    let c = compile_ini("production-during-charge.ini", ini).unwrap();
    let factory_type = c.symbols.template("Factory").unwrap();
    let host_type = c.symbols.template("Host").unwrap();
    let unit_type = c.symbols.template("Unit").unwrap();
    let ability = c.symbols.ability("Build").unwrap();
    let manager = c.rules.abilities[ability.0 as usize].queue_manager.unwrap();
    let money = c.symbols.counter("Money").unwrap();
    let enter = c.symbols.counter("Enter").unwrap();
    let exit = c.symbols.counter("Exit").unwrap();
    let stop = c.symbols.counter("Stop").unwrap();
    let fast = c.symbols.counter("Fast").unwrap();
    let cells = (0..24)
        .flat_map(|y| {
            (0..40).map(move |x| {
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
        .collect();
    let mut sim = Sim::try_new_on_map(
        c.rules,
        (0..count)
            .map(|side| HouseSetup {
                side: side.into(),
                alliance: side.into(),
            })
            .collect(),
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    sim.step(&[spawn(factory_type, 4, 5)]).unwrap();
    let factory = sim.entities().next().unwrap();
    Case {
        sim,
        factory_type,
        host_type,
        unit_type,
        factory,
        ability,
        manager,
        money,
        enter,
        exit,
        stop,
        fast,
    }
}

#[test]
fn event_enqueue_reserves_space_without_prepaying() {
    let ini = RULES
        .replace("SCOPE", "Entity")
        .replace("INITIAL", "0")
        .replace(
            "Events=Enter,Exit,Stop,Fast",
            "Events=Enter,Exit,Stop,Fast,AutoQueue",
        )
        + "\n[Event:AutoQueue]\nEvent=OnSpawn\nEffect=Eff_EnqueueAbility(Self,Build)\n";
    let mut s = setup_rules(&ini);
    assert_eq!(s.sim.production_queue(s.factory).len(), 1);
    assert_eq!(money(&s), 0);
    s.sim.step(&[]).unwrap();
    assert_eq!(
        s.sim.production_diagnostics()[0].kind,
        ProductionDiagnosticKind::InsufficientFunds
    );
    let credit = add(ScopeTarget::House(HouseId(0)), s.money, 40);
    s.sim.step(&[credit]).unwrap();
    for _ in 0..3 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(units(&s), 1);
    assert_eq!(money(&s), 0);
}

#[test]
fn cancelling_one_parallel_order_wakes_another_with_the_refund() {
    let ini = RULES
        .replace("SCOPE", "Entity")
        .replace("INITIAL", "10")
        .replace("Capacity=4", "Capacity=4\nConcurrency=2");
    let mut s = setup_rules(&ini);
    s.sim.step(&[request(&s), request(&s)]).unwrap();
    s.sim.step(&[]).unwrap();
    assert_eq!(money(&s), 0);
    assert_eq!(
        s.sim.production_diagnostics()[0].kind,
        ProductionDiagnosticKind::InsufficientFunds
    );
    let first = s.sim.production_queue(s.factory)[0].id;
    s.sim
        .step(&[Command::CancelOperation {
            house: HouseId(0),
            operation: OperationId::EntityProduction {
                entity: s.factory,
                order: first,
            },
        }])
        .unwrap();
    assert_eq!(money(&s), 0);
    assert_eq!(s.sim.production_queue(s.factory).len(), 1);
    let credit = add(ScopeTarget::House(HouseId(0)), s.money, 30);
    s.sim.step(&[credit]).unwrap();
    for _ in 0..3 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(units(&s), 1);
    assert_eq!(money(&s), 0);
}

fn request(s: &Case) -> Command {
    Command::RequestAbility {
        house: HouseId(0),
        caster: s.factory.into(),
        ability: s.ability,
    }
}

fn add(target: ScopeTarget, counter: CounterId, delta: i64) -> Command {
    Command::AddCounter {
        target,
        counter,
        delta,
    }
}

fn money(s: &Case) -> i64 {
    s.sim
        .counter(ScopeTarget::House(HouseId(0)), s.money)
        .unwrap()
}

fn units(s: &Case) -> usize {
    s.sim
        .entities()
        .filter(|&id| s.sim.template(id) == Some(s.unit_type))
        .count()
}

#[test]
fn manual_hold_survives_funding_and_resumes_only_on_command() {
    for scope in ["Entity", "House"] {
        let mut s = setup(scope, 10);
        s.sim.step(&[request(&s)]).unwrap();
        s.sim.step(&[]).unwrap();
        s.sim.step(&[]).unwrap();
        let order = s.sim.production_queue(s.factory)[0].id;
        let operation = if scope == "Entity" {
            OperationId::EntityProduction {
                entity: s.factory,
                order,
            }
        } else {
            OperationId::HouseProduction {
                manager: s.manager,
                order,
            }
        };
        s.sim
            .step(&[Command::SetOperationHold {
                house: HouseId(0),
                operation,
                held: true,
            }])
            .unwrap();
        let credit = add(ScopeTarget::House(HouseId(0)), s.money, 30);
        s.sim.step(&[credit]).unwrap();
        for _ in 0..5 {
            s.sim.step(&[]).unwrap();
        }
        assert_eq!(
            money(&s),
            30,
            "{scope}: credit must not resume a manual hold"
        );
        assert_eq!(units(&s), 0);
        s.sim
            .step(&[Command::SetOperationHold {
                house: HouseId(0),
                operation,
                held: false,
            }])
            .unwrap();
        for _ in 0..5 {
            s.sim.step(&[]).unwrap();
        }
        assert_eq!(money(&s), 0);
        assert_eq!(units(&s), 1);
    }
}

#[test]
fn held_house_order_keeps_payment_across_factory_loss_and_can_refund() {
    let mut s = setup("House", 100);
    s.sim.step(&[request(&s)]).unwrap();
    s.sim.step(&[]).unwrap();
    let order = s.sim.production_queue(s.factory)[0].id;
    let operation = OperationId::HouseProduction {
        manager: s.manager,
        order,
    };
    s.sim
        .step(&[Command::SetOperationHold {
            house: HouseId(0),
            operation,
            held: true,
        }])
        .unwrap();
    let paid = money(&s);
    s.sim
        .step(&[Command::Despawn { entity: s.factory }])
        .unwrap();
    s.sim.step(&[spawn(s.factory_type, 4, 5)]).unwrap();
    for _ in 0..5 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(money(&s), paid);
    assert_eq!(units(&s), 0);
    s.sim
        .step(&[Command::CancelOperation {
            house: HouseId(0),
            operation,
        }])
        .unwrap();
    assert_eq!(money(&s), 100);
    assert_eq!(s.sim.production_work().pending_orders, 0);
}

#[test]
fn held_completed_order_does_not_retry_blocked_exit_until_resumed() {
    let mut s = setup("Entity", 100);
    s.sim
        .step(&[
            spawn(s.host_type, 5, 5),
            spawn(s.host_type, 4, 6),
            request(&s),
        ])
        .unwrap();
    for _ in 0..4 {
        s.sim.step(&[]).unwrap();
    }
    let order = s.sim.production_queue(s.factory)[0].id;
    let operation = OperationId::EntityProduction {
        entity: s.factory,
        order,
    };
    s.sim
        .step(&[Command::SetOperationHold {
            house: HouseId(0),
            operation,
            held: true,
        }])
        .unwrap();
    let blocker = s
        .sim
        .entities()
        .find(|&id| s.sim.template(id) == Some(s.host_type))
        .unwrap();
    s.sim.step(&[Command::Despawn { entity: blocker }]).unwrap();
    for _ in 0..4 {
        s.sim.step(&[]).unwrap();
        assert_eq!(s.sim.production_work().attempts, 0);
        assert_eq!(units(&s), 0);
    }
    s.sim
        .step(&[Command::SetOperationHold {
            house: HouseId(0),
            operation,
            held: false,
        }])
        .unwrap();
    assert_eq!(units(&s), 1);
}

#[test]
fn hold_rejects_wrong_queue_scope_without_changing_order() {
    let mut s = setup("Entity", 100);
    s.sim.step(&[request(&s)]).unwrap();
    let order = s.sim.production_queue(s.factory)[0].id;
    s.sim
        .step(&[Command::SetOperationHold {
            house: HouseId(0),
            operation: OperationId::HouseProduction {
                manager: s.manager,
                order,
            },
            held: true,
        }])
        .unwrap();
    assert_eq!(
        s.sim.production_diagnostics()[0].kind,
        ProductionDiagnosticKind::InvalidOrder
    );
    for _ in 0..5 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(units(&s), 1);
}

#[test]
fn charges_evenly_and_preserves_completed_order_until_exit_is_clear() {
    let mut s = setup("Entity", 100);
    s.sim
        .step(&[
            spawn(s.host_type, 5, 5),
            spawn(s.host_type, 4, 6),
            request(&s),
        ])
        .unwrap();
    assert_eq!(money(&s), 100);
    for expected in [90, 80, 70, 60] {
        s.sim.step(&[]).unwrap();
        assert_eq!(money(&s), expected);
    }
    assert_eq!(units(&s), 0);
    assert_eq!(s.sim.production_queue(s.factory).len(), 1);
    for _ in 0..3 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(money(&s), 60);
    let blocker = s
        .sim
        .entities()
        .find(|&id| s.sim.template(id) == Some(s.host_type))
        .unwrap();
    s.sim.step(&[Command::Despawn { entity: blocker }]).unwrap();
    assert_eq!(units(&s), 1);
    assert_eq!(money(&s), 60);
}

#[test]
fn insufficient_funds_pause_and_credit_wakes_without_losing_progress() {
    let mut s = setup("Entity", 10);
    s.sim.step(&[request(&s)]).unwrap();
    s.sim.step(&[]).unwrap();
    assert_eq!(money(&s), 0);
    s.sim.step(&[]).unwrap();
    assert_eq!(
        s.sim.production_diagnostics()[0].kind,
        ProductionDiagnosticKind::InsufficientFunds
    );
    for _ in 0..5 {
        s.sim.step(&[]).unwrap();
    }
    assert!(s.sim.production_diagnostics().is_empty());
    assert_eq!(s.sim.production_queue(s.factory)[0].due_frame, None);
    let credit = add(ScopeTarget::House(HouseId(0)), s.money, 30);
    s.sim.step(&[credit]).unwrap();
    assert_eq!(money(&s), 20);
    s.sim.step(&[]).unwrap();
    assert_eq!(money(&s), 10);
    s.sim.step(&[]).unwrap();
    assert_eq!(money(&s), 0);
    assert_eq!(units(&s), 1);
}

#[test]
fn partial_payment_refunds_on_cancel_and_factory_destruction() {
    for destroy in [false, true] {
        let mut s = setup("Entity", 100);
        s.sim.step(&[request(&s)]).unwrap();
        s.sim.step(&[]).unwrap();
        assert_eq!(money(&s), 90);
        let order = s.sim.production_queue(s.factory)[0].id;
        let action = if destroy {
            Command::Despawn { entity: s.factory }
        } else {
            Command::CancelOperation {
                house: HouseId(0),
                operation: OperationId::EntityProduction {
                    entity: s.factory,
                    order,
                },
            }
        };
        s.sim.step(&[action]).unwrap();
        assert_eq!(money(&s), 100);
        assert_eq!(s.sim.production_work().pending_orders, 0);
    }
}

#[test]
fn house_queue_retains_partial_payment_across_factory_replacement() {
    let mut s = setup("House", 100);
    s.sim.step(&[request(&s)]).unwrap();
    s.sim.step(&[]).unwrap();
    assert_eq!(money(&s), 90);
    s.sim
        .step(&[Command::Despawn { entity: s.factory }])
        .unwrap();
    for _ in 0..5 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(money(&s), 90);
    assert_eq!(s.sim.house_production_queue(HouseId(0), s.manager).len(), 1);
    s.sim.step(&[spawn(s.factory_type, 4, 5)]).unwrap();
    for _ in 0..4 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(units(&s), 1);
    assert_eq!(money(&s), 60);
}

#[test]
fn house_order_can_refund_its_partial_payment_without_a_live_factory() {
    let mut s = setup("House", 100);
    s.sim.step(&[request(&s)]).unwrap();
    s.sim.step(&[]).unwrap();
    assert_eq!(money(&s), 90);
    let order = s.sim.house_production_queue(HouseId(0), s.manager)[0].id;
    s.sim
        .step(&[
            Command::Despawn { entity: s.factory },
            Command::CancelOperation {
                house: HouseId(0),
                operation: OperationId::HouseProduction {
                    manager: s.manager,
                    order,
                },
            },
        ])
        .unwrap();
    assert_eq!(money(&s), 100);
    assert_eq!(s.sim.production_work().pending_orders, 0);
}

#[test]
fn container_and_speed_changes_pause_installments_until_resumed() {
    let mut s = setup("Entity", 100);
    s.sim
        .step(&[spawn(s.host_type, 5, 5), request(&s)])
        .unwrap();
    let enter = add(ScopeTarget::Entity(s.factory), s.enter, 1);
    s.sim.step(&[enter]).unwrap();
    assert!(s.sim.position(s.factory).is_none());
    let paused = money(&s);
    for _ in 0..5 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(money(&s), paused);
    let stop = add(ScopeTarget::Entity(s.factory), s.stop, 1);
    s.sim.step(&[stop]).unwrap();
    let exit = add(ScopeTarget::Entity(s.factory), s.exit, 1);
    s.sim.step(&[exit]).unwrap();
    // One frame of work settled at entry. Its installment is due on exit,
    // even though the factory's new build speed is zero.
    assert_eq!(money(&s), paused - 10);
    for _ in 0..3 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(money(&s), paused - 10);
    let fast = add(ScopeTarget::Entity(s.factory), s.fast, 1);
    s.sim.step(&[fast]).unwrap();
    for _ in 0..3 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(money(&s), 60);
    assert_eq!(units(&s), 1);
}

#[test]
fn final_installment_settles_when_speed_stops_on_its_due_frame() {
    for scope in ["Entity", "House"] {
        let ini = RULES
            .replace("SCOPE", scope)
            .replace("INITIAL", "100")
            .replace("ChargeTime=4", "ChargeTime=1");
        let mut s = setup_rules(&ini);
        s.sim.step(&[request(&s)]).unwrap();
        let stop = add(ScopeTarget::Entity(s.factory), s.stop, 1);
        s.sim.step(&[stop]).unwrap();
        assert_eq!(money(&s), 60, "scope {scope}");
        assert_eq!(units(&s), 1, "scope {scope}");
    }
}

#[test]
fn elapsed_payment_waits_until_a_contained_factory_exits() {
    for scope in ["Entity", "House"] {
        let ini = RULES
            .replace("SCOPE", scope)
            .replace("INITIAL", "100")
            .replace("ChargeTime=4", "ChargeTime=1");
        let mut s = setup_rules(&ini);
        s.sim
            .step(&[spawn(s.host_type, 5, 5), request(&s)])
            .unwrap();
        let enter = add(ScopeTarget::Entity(s.factory), s.enter, 1);
        s.sim.step(&[enter]).unwrap();
        assert!(s.sim.position(s.factory).is_none(), "scope {scope}");
        for _ in 0..3 {
            s.sim.step(&[]).unwrap();
            assert_eq!(money(&s), 100, "scope {scope}");
        }
        let exit = add(ScopeTarget::Entity(s.factory), s.exit, 1);
        s.sim.step(&[exit]).unwrap();
        assert_eq!(money(&s), 60, "scope {scope}");
        assert_eq!(units(&s), 1, "scope {scope}");
    }
}

#[test]
fn three_hundred_charging_factories_are_not_throttled_by_exit_budget() {
    let mut s = setup("Entity", 30000);
    let spawns: Vec<_> = (0..299)
        .map(|i| spawn(s.factory_type, i % 30, 8 + i / 30))
        .collect();
    s.sim.step(&spawns).unwrap();
    let factories: Vec<_> = s
        .sim
        .entities()
        .filter(|&id| s.sim.template(id) == Some(s.factory_type))
        .collect();
    assert_eq!(factories.len(), 300);
    let requests: Vec<_> = factories
        .into_iter()
        .map(|caster| Command::RequestAbility {
            house: HouseId(0),
            caster: caster.into(),
            ability: s.ability,
        })
        .collect();
    s.sim.step(&requests).unwrap();
    s.sim.step(&[]).unwrap();
    assert_eq!(money(&s), 27000);
    assert_eq!(s.sim.production_work().attempts, 0);
}

mod handoff;
mod track;

fn opening_case() -> Case {
    let ini =
        RULES.replace("SCOPE", "Entity").replace("INITIAL", "100") + "ProductPlacement=Exit(3)\n";
    for value in ["Exit(-1)", "Exit(65536)", "Exit(1,2)", "Target(3)"] {
        assert!(compile_ini("invalid.ini", &ini.replace("Exit(3)", value)).is_err());
    }
    let mut s = setup_rules(&ini);
    s.sim
        .step(&[
            spawn(s.host_type, 5, 5),
            spawn(s.host_type, 4, 6),
            request(&s),
        ])
        .unwrap();
    for _ in 0..4 {
        assert!(s.sim.releasing_product(s.factory).is_none());
        s.sim.step(&[]).unwrap();
    }
    assert!(s.sim.releasing_product(s.factory).is_some());
    assert_eq!(money(&s), 60);
    assert_eq!(units(&s), 0);
    s
}
#[test]
fn exit_delay_is_owned_by_one_completed_order_through_hold_block_and_cancel() {
    let mut s = opening_case();
    let operation = OperationId::EntityProduction {
        entity: s.factory,
        order: s.sim.production_queue(s.factory)[0].id,
    };
    let hold = |held| Command::SetOperationHold {
        house: HouseId(0),
        operation,
        held,
    };
    s.sim.step(&[hold(true)]).unwrap();
    for _ in 0..6 {
        s.sim.step(&[]).unwrap();
        assert!(s.sim.releasing_product(s.factory).is_none());
    }
    s.sim.step(&[hold(false)]).unwrap();
    let deadline = s.sim.production_queue(s.factory)[0].due_frame.unwrap();
    assert_eq!(deadline, s.sim.frame() + 2);
    for _ in 0..5 {
        assert!(s.sim.releasing_product(s.factory).is_some());
        assert_eq!(units(&s), 0);
        assert_eq!(money(&s), 60);
        s.sim.step(&[]).unwrap();
    }
    let entity = s
        .sim
        .entities()
        .find(|&id| s.sim.template(id) == Some(s.host_type))
        .unwrap();
    s.sim.step(&[Command::Despawn { entity }]).unwrap();
    assert_eq!(units(&s), 1);
    assert_eq!(money(&s), 60);
    assert!(s.sim.releasing_product(s.factory).is_none());
    assert!(s.sim.production_queue_is_empty(s.factory));

    let mut s = opening_case();
    let operation = OperationId::EntityProduction {
        entity: s.factory,
        order: s.sim.production_queue(s.factory)[0].id,
    };
    s.sim
        .step(&[Command::CancelOperation {
            house: HouseId(0),
            operation,
        }])
        .unwrap();
    assert_eq!(money(&s), 100);
    assert!(s.sim.releasing_product(s.factory).is_none());
    assert!(s.sim.production_queue_is_empty(s.factory));
}
