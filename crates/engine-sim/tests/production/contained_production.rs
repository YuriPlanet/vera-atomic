// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, CounterId, TemplateId, TriggerMode, compile_ini};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, ScopeTarget, Sim};

const INI: &str = r#"
[Tag:HostTag]
[Tag:Enabled]
[Counter:Money]
Scope=House
Min=0
Max=100
Initial=100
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
[Counter:Attach]
Scope=Entity
Min=0
Max=10
Initial=0
[Counter:Speed]
Scope=Entity
Min=0
Max=10
Initial=0
[Counter:ResumeSpeed]
Scope=Entity
Min=0
Max=10
Initial=0
[Entity:Host]
Tags=HostTag
Container.Capacity=2
[Entity:Enabler]
Tags=Enabled
[Entity:Factory]
Abilities=Build,AutoBuild
Attachment.Offset=Offset3(1,0,0)
Events=EnterEvent,ExitEvent,AttachEvent,StopSpeed,FastSpeed
[Entity:Product]
[Filter:HostFilter]
RequireTags=HostTag
[SearchArea:HostArea]
Radius=3
MaxTargets=1
IndexTag=HostTag
TargetFilter=HostFilter
[Effect:Load]
Op=Eff_EnterContainer(Self,Target)
[Effect:Mount]
Op=Eff_AttachEntity(Self,Target)
[Event:EnterEvent]
Event=OnCounterChanged(Enter)
Effect=Eff_SearchArea(Self,HostArea,Load)
[Event:ExitEvent]
Event=OnCounterChanged(Exit)
Effect=Eff_ExitContainer(Self)
[Event:AttachEvent]
Event=OnCounterChanged(Attach)
Effect=Eff_SearchArea(Self,HostArea,Mount)
[Event:StopSpeed]
Event=OnCounterChanged(Speed)
Effect=Eff_SetModifier(Self,Self,BuildSpeed,0)
[Event:FastSpeed]
Event=OnCounterChanged(ResumeSpeed)
Effect=Eff_SetModifier(Self,Self,BuildSpeed,2)
[QueueManager:Queue]
Capacity=2
ExitOffsets=Offset(1,0),Offset(0,1)
[Ability:Build]
TriggerMode=Active
QueueManager=Queue
ChargeModifier=BuildSpeed
ChargeTime=3
ProduceEntity=Product
CostMode=Prepay
Cost=Money(10)
[Ability:AutoBuild]
TriggerMode=Auto
StartCondition=Cond_OwnerHasEntityWithTag(Enabled)
QueueManager=Queue
ChargeModifier=BuildSpeed
ChargeTime=3
ProduceEntity=Product
CostMode=Prepay
Cost=Money(10)
"#;

struct Case {
    sim: Sim,
    factory: EntityId,
    host: EntityId,
    enabler: TemplateId,
    product: TemplateId,
    build: AbilityId,
    money: CounterId,
    enter: CounterId,
    exit: CounterId,
    attach: CounterId,
    manager: engine_schema::QueueManagerId,
    speed: CounterId,
    resume_speed: CounterId,
}

fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}
fn spawn(template: TemplateId, x: i32, y: i32) -> Command {
    Command::Spawn {
        template,
        house: HouseId(0),
        position: pos(x, y),
    }
}
fn setup() -> Case {
    let c = compile_ini("contained-factory.ini", INI).unwrap();
    let factory_type = c.symbols.template("Factory").unwrap();
    let host_type = c.symbols.template("Host").unwrap();
    let build = *c.rules.templates()[factory_type.0 as usize]
        .abilities
        .iter()
        .find(|id| {
            c.rules.abilities[id.0 as usize]
                .activation
                .triggers
                .is_some_and(TriggerMode::allows_active)
        })
        .unwrap();
    let manager = c.rules.abilities[build.0 as usize].queue_manager.unwrap();
    let enabler = c.symbols.template("Enabler").unwrap();
    let product = c.symbols.template("Product").unwrap();
    let money = c.symbols.counter("Money").unwrap();
    let enter = c.symbols.counter("Enter").unwrap();
    let exit = c.symbols.counter("Exit").unwrap();
    let attach = c.symbols.counter("Attach").unwrap();
    let speed = c.symbols.counter("Speed").unwrap();
    let resume_speed = c.symbols.counter("ResumeSpeed").unwrap();
    let cells = (0..12)
        .flat_map(|y| {
            (0..12).map(move |x| {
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
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    sim.step(&[spawn(host_type, 5, 5), spawn(factory_type, 4, 5)])
        .unwrap();
    let host = sim
        .entities()
        .find(|&e| sim.template(e) == Some(host_type))
        .unwrap();
    let factory = sim
        .entities()
        .find(|&e| sim.template(e) == Some(factory_type))
        .unwrap();
    Case {
        sim,
        factory,
        host,
        enabler,
        product,
        build,
        money,
        enter,
        exit,
        attach,
        manager,
        speed,
        resume_speed,
    }
}
fn order(s: &Case) -> Command {
    Command::RequestAbility {
        house: HouseId(0),
        caster: s.factory.into(),
        ability: s.build,
    }
}
fn toggle(s: &Case, counter: CounterId) -> Command {
    Command::AddCounter {
        target: ScopeTarget::Entity(s.factory),
        counter,
        delta: 1,
    }
}
fn balance(s: &Case) -> i64 {
    s.sim
        .counter(ScopeTarget::House(HouseId(0)), s.money)
        .unwrap()
}
fn product_count(s: &Case) -> usize {
    s.sim
        .entities()
        .filter(|&e| s.sim.template(e) == Some(s.product))
        .count()
}

#[test]
fn container_pauses_work_and_preserves_escrow_without_busy_attempts() {
    let mut s = setup();
    let request = order(&s);
    s.sim.step(&[request]).unwrap();
    assert_eq!(balance(&s), 90);
    let enter = toggle(&s, s.enter);
    s.sim.step(&[enter]).unwrap();
    assert!(s.sim.position(s.factory).is_none());
    let observed = s
        .sim
        .observe_production(
            HouseId(0),
            engine_sim::UiQueueRef::Entity {
                entity: s.factory,
                manager: s.manager,
            },
        )
        .unwrap();
    assert_eq!(
        observed.orders[0].phase,
        engine_sim::UiProductionPhase::Paused
    );
    assert_eq!(observed.orders[0].progress.unwrap().whole, 1);
    for _ in 0..8 {
        s.sim.step(&[]).unwrap();
        assert_eq!(s.sim.production_work().attempts, 0);
        assert_eq!(s.sim.production_queue(s.factory)[0].due_frame, None);
    }
    let request = order(&s);
    s.sim.step(&[request]).unwrap();
    assert_eq!(balance(&s), 90);
    assert_eq!(s.sim.production_queue(s.factory).len(), 1);
    let exit = toggle(&s, s.exit);
    s.sim.step(&[exit]).unwrap();
    assert!(s.sim.position(s.factory).is_some());
    assert_eq!(product_count(&s), 0);
    assert_eq!(
        s.sim.production_queue(s.factory)[0].due_frame,
        Some(s.sim.frame() + 2)
    );
    s.sim.step(&[]).unwrap();
    s.sim.step(&[]).unwrap();
    assert_eq!(product_count(&s), 1);
    assert!(s.sim.production_queue(s.factory).is_empty());
    assert_eq!(balance(&s), 90);
}

#[test]
fn early_exit_resumes_remaining_work_and_replays_identically() {
    let mut a = setup();
    let mut b = setup();
    for s in [&mut a, &mut b] {
        let request = order(s);
        s.sim.step(&[request]).unwrap();
        let due = s.sim.production_queue(s.factory)[0].due_frame.unwrap();
        let enter = toggle(s, s.enter);
        s.sim.step(&[enter]).unwrap();
        assert!(s.sim.position(s.factory).is_none());
        let exit = toggle(s, s.exit);
        s.sim.step(&[exit]).unwrap();
        assert!(s.sim.position(s.factory).is_some());
        assert!(s.sim.frame() < due);
        assert_eq!(
            s.sim.production_queue(s.factory)[0].due_frame,
            Some(due + 1)
        );
        assert_eq!(product_count(s), 0);
    }
    assert_eq!(a.sim.state_hash(), b.sim.state_hash());
    a.sim.step(&[]).unwrap();
    b.sim.step(&[]).unwrap();
    assert_eq!(a.sim.state_hash(), b.sim.state_hash());
    assert_eq!(product_count(&a), 0);
    a.sim.step(&[]).unwrap();
    b.sim.step(&[]).unwrap();
    assert_eq!(a.sim.state_hash(), b.sim.state_hash());
    assert_eq!(product_count(&a), 1);
}

#[test]
fn cancel_in_container_refunds_once_and_leaves_next_order_dormant() {
    let mut s = setup();
    let request = order(&s);
    s.sim.step(&[request.clone(), request]).unwrap();
    assert_eq!(balance(&s), 80);
    let first = s.sim.production_queue(s.factory)[0].id;
    let enter = toggle(&s, s.enter);
    s.sim.step(&[enter]).unwrap();
    assert!(s.sim.position(s.factory).is_none());
    s.sim
        .step(&[Command::CancelOperation {
            house: HouseId(0),
            operation: engine_sim::OperationId::EntityProduction {
                entity: s.factory,
                order: first,
            },
        }])
        .unwrap();
    assert_eq!(balance(&s), 90);
    for _ in 0..5 {
        s.sim.step(&[]).unwrap();
        assert_eq!(s.sim.production_work().attempts, 0);
        assert_eq!(s.sim.production_queue(s.factory)[0].due_frame, None);
    }
    let exit = toggle(&s, s.exit);
    s.sim.step(&[exit]).unwrap();
    assert_eq!(product_count(&s), 0);
    assert_eq!(
        s.sim.production_queue(s.factory)[0].due_frame,
        Some(s.sim.frame() + 3)
    );
    for _ in 0..3 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(product_count(&s), 1);
    assert_eq!(balance(&s), 90);
}

#[test]
fn changing_speed_while_carried_keeps_work_paused_and_uses_current_speed_after_exit() {
    let mut s = setup();
    let request = order(&s);
    s.sim.step(&[request]).unwrap();
    let enter = toggle(&s, s.enter);
    s.sim.step(&[enter]).unwrap();
    let stop = toggle(&s, s.speed);
    s.sim.step(&[stop]).unwrap();
    for _ in 0..5 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(s.sim.production_queue(s.factory)[0].due_frame, None);
    let exit = toggle(&s, s.exit);
    s.sim.step(&[exit]).unwrap();
    for _ in 0..3 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(product_count(&s), 0);
    assert_eq!(s.sim.production_queue(s.factory)[0].due_frame, None);
    let resume = toggle(&s, s.resume_speed);
    s.sim.step(&[resume]).unwrap();
    assert_eq!(
        s.sim.production_queue(s.factory)[0].due_frame,
        Some(s.sim.frame() + 1)
    );
    s.sim.step(&[]).unwrap();
    assert_eq!(product_count(&s), 1);
}

#[test]
fn increasing_speed_in_container_only_takes_effect_after_exit() {
    let mut s = setup();
    let request = order(&s);
    s.sim.step(&[request]).unwrap();
    let enter = toggle(&s, s.enter);
    s.sim.step(&[enter]).unwrap();
    let fast = toggle(&s, s.resume_speed);
    s.sim.step(&[fast]).unwrap();
    for _ in 0..5 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(s.sim.production_queue(s.factory)[0].due_frame, None);
    assert_eq!(product_count(&s), 0);
    let exit = toggle(&s, s.exit);
    s.sim.step(&[exit]).unwrap();
    assert_eq!(
        s.sim.production_queue(s.factory)[0].due_frame,
        Some(s.sim.frame() + 1)
    );
    s.sim.step(&[]).unwrap();
    assert_eq!(product_count(&s), 1);
}

#[test]
fn blocked_container_exit_does_not_resume_or_consume_the_order() {
    let mut s = setup();
    let request = order(&s);
    s.sim.step(&[request]).unwrap();
    let enter = toggle(&s, s.enter);
    s.sim.step(&[enter]).unwrap();
    assert!(s.sim.position(s.factory).is_none());
    let blockers: Vec<_> = [
        (5, 4),
        (6, 5),
        (5, 6),
        (4, 5),
        (6, 4),
        (6, 6),
        (4, 6),
        (4, 4),
    ]
    .into_iter()
    .map(|(x, y)| spawn(s.product, x, y))
    .collect();
    s.sim.step(&blockers).unwrap();
    let blocked = s
        .sim
        .entities()
        .find(|&e| s.sim.template(e) == Some(s.product) && s.sim.position(e) == Some(pos(5, 4)))
        .unwrap();
    let exit_cell = s
        .sim
        .entities()
        .find(|&e| s.sim.template(e) == Some(s.product) && s.sim.position(e) == Some(pos(6, 4)))
        .unwrap();
    let exit = toggle(&s, s.exit);
    s.sim.step(&[exit]).unwrap();
    assert!(s.sim.position(s.factory).is_none());
    assert_eq!(s.sim.production_queue(s.factory)[0].due_frame, None);
    assert_eq!(s.sim.production_work().attempts, 0);
    assert_eq!(balance(&s), 90);
    s.sim
        .step(&[
            Command::Despawn { entity: blocked },
            Command::Despawn { entity: exit_cell },
        ])
        .unwrap();
    let exit = toggle(&s, s.exit);
    s.sim.step(&[exit]).unwrap();
    assert!(s.sim.position(s.factory).is_some());
    assert!(!s.sim.production_queue(s.factory).is_empty());
    for _ in 0..2 {
        s.sim.step(&[]).unwrap();
    }
    assert!(s.sim.production_queue(s.factory).is_empty());
    assert_eq!(balance(&s), 90);
}

#[test]
fn contained_factory_and_its_queued_order_are_destroyed_with_host_refund() {
    let mut s = setup();
    let request = order(&s);
    s.sim.step(&[request]).unwrap();
    let enter = toggle(&s, s.enter);
    s.sim.step(&[enter]).unwrap();
    assert!(s.sim.position(s.factory).is_none());
    s.sim.step(&[Command::Despawn { entity: s.host }]).unwrap();
    assert!(!s.sim.is_alive(s.factory));
    assert_eq!(balance(&s), 100);
    assert_eq!(product_count(&s), 0);
    s.sim.step(&[]).unwrap();
    assert_eq!(balance(&s), 100);
}

#[test]
fn auto_factory_waits_for_exit_and_wakes_without_another_counter_change() {
    let mut s = setup();
    let enter = toggle(&s, s.enter);
    s.sim.step(&[enter]).unwrap();
    assert!(s.sim.position(s.factory).is_none());
    s.sim.step(&[spawn(s.enabler, 1, 1)]).unwrap();
    assert!(s.sim.production_queue(s.factory).is_empty());
    assert_eq!(balance(&s), 100);
    let exit = toggle(&s, s.exit);
    s.sim.step(&[exit]).unwrap();
    assert_eq!(s.sim.production_queue(s.factory).len(), 1);
    assert_eq!(balance(&s), 90);
}

#[test]
fn attached_factory_remains_spatial_and_can_finish_production() {
    let mut s = setup();
    let request = order(&s);
    s.sim.step(&[request]).unwrap();
    let attach = toggle(&s, s.attach);
    s.sim.step(&[attach]).unwrap();
    assert_eq!(s.sim.position(s.factory), Some(pos(6, 5)));
    for _ in 0..4 {
        s.sim.step(&[]).unwrap();
    }
    assert_eq!(product_count(&s), 1);
    assert_eq!(balance(&s), 90);
}
