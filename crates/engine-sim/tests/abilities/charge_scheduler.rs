// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{AbilityId, CounterId, TemplateId, compile_ini};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

const RULES: &str = "
[Tag:Done]
[Tag:TransportTag]
[Counter:Money]
Scope=House
Min=0
Max=30000
Initial=30000
[Counter:Pause]
Scope=Entity
Min=0
Max=1
Initial=0
[Counter:Resume]
Scope=Entity
Min=0
Max=1
Initial=0
[Counter:Enter]
Scope=Entity
Min=0
Max=1
Initial=0
[Counter:Exit]
Scope=Entity
Min=0
Max=1
Initial=0
[Counter:Credit]
Scope=Entity
Min=0
Max=1
Initial=0
[Entity:Caster]
Abilities=Cast
Events=Pause,Resume,Enter,Exit,ScheduleCredit,Credit
[Entity:Transport]
Tags=TransportTag
Container.Capacity=1
[Ability:Cast]
TriggerMode=Active
ChargeTime=4
CostMode=DuringCharge
Cost=Money(40)
Effects=Eff_SetTag(Self,Done,yes)
[Filter:Transport]
RequireTags=TransportTag
[SearchArea:Transport]
Radius=2
IndexTag=TransportTag
TargetFilter=Transport
[Effect:Enter]
Op=Eff_EnterContainer(Self,Target)
[Event:Enter]
Event=OnCounterChanged(Enter)
Effect=Eff_SearchArea(Self,Transport,Enter)
[Event:Exit]
Event=OnCounterChanged(Exit)
Effect=Eff_ExitContainer(Self)
[Event:Pause]
Event=OnCounterChanged(Pause)
Effect=Eff_SetModifier(Self,Self,RechargeSpeed,0)
[Event:Resume]
Event=OnCounterChanged(Resume)
Effect=Eff_SetModifier(Self,Self,RechargeSpeed,200%)
[Event:ScheduleCredit]
Event=OnCounterChanged(Credit)
Effect=Eff_SignalAfter(Self,Credit,1)
[Event:Credit]
Event=OnCustomSignal(Credit)
Effect=Eff_AddCounter(OwnerHouse,Money,10)
";

fn position(x: i32, y: i32) -> Position {
    let center = |axis: i32| SimFixed::from_bits((i64::from(axis) << 32) + (1_i64 << 31));
    Position {
        x: center(x),
        y: center(y),
    }
}

fn fixture() -> (Sim, engine_schema::Symbols) {
    let compiled = compile_ini("charge.ini", RULES).unwrap();
    let cells = (0..20)
        .flat_map(|y| {
            (0..20).map(move |x| {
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
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
    let sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    (sim, compiled.symbols)
}

fn spawn(template: TemplateId, x: i32, y: i32) -> Command {
    Command::Spawn {
        template,
        house: HouseId(0),
        position: position(x, y),
    }
}

fn cast(caster: EntityId, ability: AbilityId) -> Command {
    Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    }
}

fn change(caster: EntityId, counter: CounterId) -> Command {
    Command::AddCounter {
        target: ScopeTarget::Entity(caster),
        counter,
        delta: 1,
    }
}

#[test]
fn more_than_the_effect_budget_can_pay_their_installment_at_the_same_frame() {
    let (mut sim, ids) = fixture();
    let template = ids.template("Caster").unwrap();
    let ability = ids.ability("Cast").unwrap();
    let spawns: Vec<_> = (0..15)
        .flat_map(|y| (0..20).map(move |x| spawn(template, x, y)))
        .collect();
    sim.step(&spawns).unwrap();
    let casters: Vec<_> = sim.entities().collect();
    let requests: Vec<_> = casters
        .iter()
        .map(|&caster| cast(caster, ability))
        .collect();
    sim.step(&requests).unwrap();
    sim.step(&[]).unwrap();
    let work = sim.ability_work();
    assert_eq!(work.charge_updates, 300);
    assert_eq!(work.attempts, 0);
    for caster in casters {
        let session = sim.cast_sessions(caster).into_iter().next().unwrap();
        assert_eq!((session.charged_frames, session.paid), (1, 10));
    }
}

#[test]
fn timer_credit_after_the_charge_phase_funds_one_tick_of_progress() {
    let (mut sim, ids) = fixture();
    let template = ids.template("Caster").unwrap();
    let ability = ids.ability("Cast").unwrap();
    let money = ids.counter("Money").unwrap();
    let credit = ids.counter("Credit").unwrap();
    let account = ScopeTarget::House(HouseId(0));
    sim.step(&[spawn(template, 2, 2)]).unwrap();
    let caster = sim.entities().next().unwrap();
    sim.step(&[
        Command::AddCounter {
            target: account,
            counter: money,
            delta: -29995,
        },
        cast(caster, ability),
        change(caster, credit),
    ])
    .unwrap();
    sim.step(&[]).unwrap();
    let held = sim.cast_sessions(caster).into_iter().next().unwrap();
    assert_eq!(
        (held.charged_frames, held.paid, sim.counter(account, money)),
        (0, 0, Some(15))
    );
    sim.step(&[]).unwrap();
    let next = sim.cast_sessions(caster).into_iter().next().unwrap();
    assert_eq!(
        (next.charged_frames, next.paid, sim.counter(account, money)),
        (1, 10, Some(5))
    );
}

#[test]
fn off_map_and_zero_speed_freeze_charge_and_resume_preserves_escrow() {
    let (mut sim, ids) = fixture();
    let template = ids.template("Caster").unwrap();
    let ability = ids.ability("Cast").unwrap();
    let transport = ids.template("Transport").unwrap();
    sim.step(&[spawn(template, 2, 2), spawn(transport, 3, 2)])
        .unwrap();
    let caster = sim.entities().next().unwrap();
    sim.step(&[cast(caster, ability)]).unwrap();
    sim.step(&[change(caster, ids.counter("Enter").unwrap())])
        .unwrap();
    let paid = sim.cast_sessions(caster).into_iter().next().unwrap().paid;
    let off_map = sim.cast_sessions(caster).into_iter().next().unwrap();
    assert!(sim.position(caster).is_none());
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    let held = sim.cast_sessions(caster).into_iter().next().unwrap();
    assert_eq!(
        (held.id, held.charged_frames, held.paid),
        (off_map.id, off_map.charged_frames, paid)
    );
    sim.step(&[
        change(caster, ids.counter("Pause").unwrap()),
        change(caster, ids.counter("Exit").unwrap()),
    ])
    .unwrap();
    assert!(sim.position(caster).is_some());
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.cast_sessions(caster).into_iter().next().unwrap().paid,
        paid
    );
    sim.step(&[change(caster, ids.counter("Resume").unwrap())])
        .unwrap();
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert!(sim.cast_sessions(caster).into_iter().next().is_none());
    assert!(sim.has_tag(ScopeTarget::Entity(caster), ids.tag("Done").unwrap()));
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(0)),
            ids.counter("Money").unwrap()
        ),
        Some(29960)
    );
}
