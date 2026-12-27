// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-3 B3: same-bucket surface arbitration and real event-root ordering.

use engine_map::{CellCoord, StaticMap, SurfaceId, SurfaceNode, TerrainCell};
use engine_schema::{Symbols, compile_ini};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..5)
                .flat_map(|y| {
                    (0..5).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}

fn center(cell: CellCoord) -> Position {
    Position {
        x: engine_math::SimFixed::from_bits((i64::from(cell.x) << 32) + (1 << 31)),
        y: engine_math::SimFixed::from_bits((i64::from(cell.y) << 32) + (1 << 31)),
    }
}

fn gate_node() -> SurfaceNode {
    SurfaceNode {
        surface: SurfaceId(7),
        cell: CellCoord { x: 2, y: 1 },
    }
}

fn same_bucket_rules(exit_first: bool) -> String {
    let (exit_section, close_section) = if exit_first {
        (
            "[Event:ExitRule]
Event=OnCounterChanged(Action)
Effect=Eff_ExitContainer(Self,Blocked=Stay)
",
            "[Event:CloseRule]
Event=OnCounterChanged(Action)
Effect=Eff_SetSurfaceSpan(Gate,false,Reject)
",
        )
    } else {
        (
            "[Event:CloseRule]
Event=OnCounterChanged(Action)
Effect=Eff_SetSurfaceSpan(Gate,false,Reject)
",
            "[Event:ExitRule]
Event=OnCounterChanged(Action)
Effect=Eff_ExitContainer(Self,Blocked=Stay)
",
        )
    };
    format!(
        "\
[SurfaceSpan:HostDeck]
SurfaceId=7
From=1,1
To=1,1
Height=2
LandType=Clear
[SurfaceSpan:Gate]
SurfaceId=7
From=2,1
To=2,1
Height=2
LandType=Clear
[SurfaceSpan:Approach]
SurfaceId=7
From=3,1
To=3,1
Height=2
LandType=Clear
[Tag:HostTag]
[Tag:ChildTag]
[Counter:Action]
Scope=Entity
Min=0
Max=10
Initial=0
[Counter:Exits]
Scope=Global
Min=0
Max=10
Initial=0
[Locomotor:Foot]
Mode=Ground
SpeedPerTick=1
[Entity:Host]
Locomotor=Foot
Tags=HostTag
Container.Capacity=1
[Entity:Child]
Locomotor=Foot
Tags=ChildTag
Counters=Action
Events=Load,ExitRule,CloseRule,Exited
[SearchArea:FindHost]
Radius=4
MaxTargets=1
IndexTag=HostTag
Layer=Ground
SurfaceId=7
[Effect:LoadEffect]
Op=Eff_EnterContainer(Self,Target)
[Event:Load]
Event=OnSpawn
Effect=Eff_SearchArea(Self,FindHost,LoadEffect)
[Event:Exited]
Event=OnExitContainer
Effect=Eff_AddCounter(Global,Exits,1)
{exit_section}{close_section}"
    )
}

struct Fixture {
    sim: Sim,
    symbols: Symbols,
    host: EntityId,
    child: EntityId,
}

fn spawn_contained(rules: &str, exit_first: bool) -> Fixture {
    let compiled = compile_ini("same-bucket.ini", rules).unwrap();
    let symbols = compiled.symbols;
    let host_template = symbols.template("Host").unwrap();
    let child_template = symbols.template("Child").unwrap();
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
        Command::SpawnOnSurface {
            template: host_template,
            house: HouseId(0),
            position: center(CellCoord { x: 1, y: 1 }),
            surface_id: 7,
        },
        Command::SpawnOnSurface {
            template: child_template,
            house: HouseId(0),
            position: center(CellCoord { x: 3, y: 1 }),
            surface_id: 7,
        },
    ])
    .unwrap();
    let host = sim
        .entities()
        .find(|&id| sim.template(id) == Some(host_template))
        .unwrap();
    let child = sim
        .entities()
        .find(|&id| sim.template(id) == Some(child_template))
        .unwrap();
    assert!(
        sim.position(child).is_none(),
        "child must load into the host on spawn ({exit_first})"
    );
    assert!(sim.position(host).is_some());
    Fixture {
        sim,
        symbols,
        host,
        child,
    }
}

fn trigger_action(f: &mut Fixture) {
    let action = f.symbols.counter("Action").unwrap();
    f.sim
        .step(&[Command::AddCounter {
            target: ScopeTarget::Entity(f.child),
            counter: action,
            delta: 1,
        }])
        .unwrap();
}

fn exits(f: &Fixture) -> i64 {
    f.sim
        .counter(ScopeTarget::Global, f.symbols.counter("Exits").unwrap())
        .unwrap()
}

#[test]
fn same_bucket_close_and_exit_use_merged_surface_state_in_any_rule_order() {
    let mut results = Vec::new();
    for exit_first in [true, false] {
        let rules = same_bucket_rules(exit_first);
        let mut f = spawn_contained(&rules, exit_first);
        trigger_action(&mut f);
        assert!(!f.sim.surface_enabled(gate_node()));
        assert!(
            f.sim.position(f.child).is_none(),
            "merged close must block the exit reservation before placement"
        );
        assert_eq!(exits(&f), 0);
        assert!(f.sim.is_alive(f.host));
        assert!(f.sim.is_alive(f.child));
        results.push(f.sim.state_hash());
    }
    assert_eq!(results[0], results[1]);
}

const ROOT_RULES: &str = "\
[SurfaceSpan:HostDeck]
SurfaceId=7
From=1,1
To=1,1
Height=2
LandType=Clear
[SurfaceSpan:Gate]
SurfaceId=7
From=2,1
To=2,1
Height=2
LandType=Clear
[SurfaceSpan:Approach]
SurfaceId=7
From=3,1
To=3,1
Height=2
LandType=Clear
[Tag:HostTag]
[Tag:ChildTag]
[Counter:Exits]
Scope=Global
Min=0
Max=10
Initial=0
[Locomotor:Foot]
Mode=Ground
SpeedPerTick=1
[Entity:Host]
Locomotor=Foot
Tags=HostTag
Container.Capacity=1
[Entity:Child]
Locomotor=Foot
Tags=ChildTag
Events=Load,ExitSignal,Exited
[Entity:Clock]
OccupiesCell=no
Events=Arm,CloseSignal
[SearchArea:FindHost]
Radius=4
MaxTargets=1
IndexTag=HostTag
Layer=Ground
SurfaceId=7
[Effect:LoadEffect]
Op=Eff_EnterContainer(Self,Target)
[Event:Load]
Event=OnSpawn
Effect=Eff_SearchArea(Self,FindHost,LoadEffect),Eff_SignalAfter(Self,ExitSignal,1)
[Event:ExitSignal]
Event=OnCustomSignal(ExitSignal)
Effect=Eff_ExitContainer(Self,Blocked=Stay)
[Event:Exited]
Event=OnExitContainer
Effect=Eff_AddCounter(Global,Exits,1)
[Event:Arm]
Event=OnSpawn
Effect=Eff_SignalAfter(Self,CloseSignal,1)
[Event:CloseSignal]
Event=OnCustomSignal(CloseSignal)
Effect=Eff_SetSurfaceSpan(Gate,false,Destroy)
";

fn spawn_root_order(clock_first: bool) -> Fixture {
    let compiled = compile_ini("root-order.ini", ROOT_RULES).unwrap();
    let symbols = compiled.symbols;
    let host_template = symbols.template("Host").unwrap();
    let child_template = symbols.template("Child").unwrap();
    let clock_template = symbols.template("Clock").unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    sim.step(&[Command::SpawnOnSurface {
        template: host_template,
        house: HouseId(0),
        position: center(CellCoord { x: 1, y: 1 }),
        surface_id: 7,
    }])
    .unwrap();
    let host = sim
        .entities()
        .find(|&id| sim.template(id) == Some(host_template))
        .unwrap();
    let child_spawn = Command::SpawnOnSurface {
        template: child_template,
        house: HouseId(0),
        position: center(CellCoord { x: 3, y: 1 }),
        surface_id: 7,
    };
    let clock_spawn = Command::Spawn {
        template: clock_template,
        house: HouseId(0),
        position: center(CellCoord { x: 4, y: 4 }),
    };
    sim.step(&if clock_first {
        [clock_spawn, child_spawn]
    } else {
        [child_spawn, clock_spawn]
    })
    .unwrap();
    let child = sim
        .entities()
        .find(|&id| sim.template(id) == Some(child_template))
        .unwrap();
    assert!(sim.position(child).is_none(), "child loaded");
    Fixture {
        sim,
        symbols,
        host,
        child,
    }
}

#[test]
fn different_event_roots_follow_real_timer_order_exit_then_close_and_close_then_exit() {
    // Exit timer belongs to the earlier child slot, so exit runs first.
    let mut exit_first = spawn_root_order(false);
    for _ in 0..3 {
        exit_first.sim.step(&[]).unwrap();
    }
    assert!(!exit_first.sim.surface_enabled(gate_node()));
    assert_eq!(exits(&exit_first), 1);
    assert!(exit_first.sim.is_alive(exit_first.host));
    assert!(!exit_first.sim.is_alive(exit_first.child));

    // Close timer belongs to the earlier clock slot, so close runs first.
    let mut close_first = spawn_root_order(true);
    for _ in 0..3 {
        close_first.sim.step(&[]).unwrap();
    }
    assert!(!close_first.sim.surface_enabled(gate_node()));
    assert_eq!(exits(&close_first), 0);
    assert!(close_first.sim.is_alive(close_first.host));
    assert!(close_first.sim.is_alive(close_first.child));
    assert!(close_first.sim.position(close_first.child).is_none());
}
