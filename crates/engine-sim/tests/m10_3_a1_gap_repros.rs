// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-3 A1: reproduce the three known gaps (D2, E2, C4) on the locked baseline.
//!
//! Each test records the baseline behaviour that the later steps must change.
//! Evidence for A1 is printed and asserted so a first difference is locatable.

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, ScopeTarget, Sim,
};
use std::sync::Arc;

fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn flat_map(width: i32, height: i32) -> Arc<StaticMap> {
    let cells = (0..height)
        .flat_map(|y| {
            (0..width).map(move |x| {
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
    Arc::new(StaticMap::from_cells(cells).unwrap())
}

fn spawn(symbols: &Symbols, name: &str, house: u32, x: i32, y: i32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: pos(x, y),
    }
}

fn entities_of(sim: &Sim, symbols: &Symbols, name: &str) -> Vec<EntityId> {
    let template = symbols.template(name).unwrap();
    sim.entities()
        .filter(|&e| sim.template(e) == Some(template))
        .collect()
}

// ---------------------------------------------------------------------------
// D2: automatic production admission work starves a later factory.
// ---------------------------------------------------------------------------

fn d2_ini() -> String {
    let guards = vec!["Cond_Always()"; 4095].join(",");
    format!(
        "\
[Tag:Missing]
[Tag:FactoryWar]
[Entity:NAWEAP]
Tags=FactoryWar
Abilities=BlockedAuto
[Entity:NAWEAPReady]
Tags=FactoryWar
Abilities=ReadyAuto
[Entity:HTNK]
[Counter:Money]
Scope=House
Min=0
Max=100000
Initial=10000
[Ability:BlockedAuto]
TriggerMode=Auto
StartCondition={guards},Cond_OwnerHasEntityWithTag(Missing)
QueueManager=Line
ChargeTime=500
CostMode=Prepay
Cost=Money(10)
ProduceEntity=HTNK
[Ability:ReadyAuto]
TriggerMode=Auto
StartCondition=Cond_Always()
QueueManager=Line
ChargeTime=500
CostMode=Prepay
Cost=Money(10)
ProduceEntity=HTNK
[QueueManager:Line]
Capacity=1
ExitOffsets=Offset(1,0),Offset(0,1)
"
    )
}

fn d2_sim(blocking_factories: i32) -> (Sim, Symbols, EntityId) {
    let compiled = compile_ini("m10-3-d2.ini", &d2_ini()).unwrap();
    let symbols = compiled.symbols;
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        flat_map(32, 32),
    )
    .unwrap();
    let mut commands: Vec<_> = (0..blocking_factories)
        .map(|i| spawn(&symbols, "NAWEAP", 0, i % 8, i / 8))
        .collect();
    commands.push(spawn(&symbols, "NAWEAPReady", 0, 12, 12));
    sim.step(&commands).unwrap();
    let last = *entities_of(&sim, &symbols, "NAWEAPReady").last().unwrap();
    (sim, symbols, last)
}

#[test]
fn d2_baseline_continuous_income_can_starve_the_last_factory() {
    // 17 blocked factories each spend 1 mount + 4095 tautologies + 1 failing
    // condition: 17 * 4097 > AUTO_WORK_PER_FRAME (65_536).
    for blocking in [15, 17] {
        let (mut sim, symbols, last) = d2_sim(blocking);
        let money = symbols.counter("Money").unwrap();
        let mut ordered_at = None;
        for frame in 2..=300u64 {
            // Continuous wake: one credit per frame from frame 2 to 300.
            let commands = [Command::AddCounter {
                target: ScopeTarget::House(HouseId(0)),
                counter: money,
                delta: 1,
            }];
            sim.step(&commands).unwrap();
            if !sim.production_queue(last).is_empty() && ordered_at.is_none() {
                ordered_at = Some(frame);
            }
        }
        println!(
            "D2 blocking_factories={blocking} ordered_at={ordered_at:?} queue={} diagnostics={:?}",
            sim.production_queue(last).len(),
            sim.diagnostics()
        );
        if blocking == 17 {
            assert_eq!(
                ordered_at, None,
                "baseline A1 records the D2 gap: last factory is still idle at frame 300"
            );
            assert!(sim.diagnostics().is_empty());
        } else {
            assert_eq!(
                ordered_at,
                Some(2),
                "control without budget exhaustion orders on frame 2"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// E2: two Eff_PlaceEntity in one cast are not one atomic team.
// ---------------------------------------------------------------------------

fn e2_ini() -> String {
    "\
[Tag:Present]
[Counter:Money]
Scope=House
Min=0
Max=100
Initial=10
[Entity:Caster]
Abilities=Cast
[Entity:Blocker]
[Entity:Pickup]
OccupiesCell=no
Tags=Present
[Ability:Cast]
TriggerMode=Active
CostMode=PayOnCast
Cost=Money(1)
Effects=Eff_PlaceEntity(Pool),Eff_PlaceEntity(Pool)
[CellPlacement:Pool]
Template=Pickup
House=0
LandTypes=Clear
CountTag=Present
MaxExisting=2
MaxCandidates=3
Seed=7
Order=RowMajor
"
    .to_string()
}

fn e2_case(free_cells: usize) -> (usize, i64) {
    let compiled = compile_ini("m10-3-e2.ini", &e2_ini()).unwrap();
    let symbols = compiled.symbols;
    let cells = (0..3)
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
        .collect();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    let mut commands = vec![spawn(&symbols, "Caster", 0, 0, 0)];
    // The caster occupies cell 0. Blocking cells 1.. leaves 2 / 1 / 0 free.
    for i in 0..(2 - free_cells) {
        commands.push(spawn(&symbols, "Blocker", 0, 1 + i as i32, 0));
    }
    sim.step(&commands).unwrap();
    let caster = entities_of(&sim, &symbols, "Caster")[0];
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster,
        ability: symbols.ability("Cast").unwrap(),
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    let placed = entities_of(&sim, &symbols, "Pickup").len();
    let money = sim
        .counter(
            ScopeTarget::House(HouseId(0)),
            symbols.counter("Money").unwrap(),
        )
        .unwrap();
    (placed, money)
}

#[test]
fn e2_baseline_placement_runs_two_independent_effects() {
    // available cells 2 / 1 / 0 relative to the caster footprint at cell 0.
    let results = [2, 1, 0].map(e2_case);
    println!("E2 available_cells=2,1,0 -> placed/balance={results:?}");
    assert_eq!(
        results,
        [(2, 9), (1, 9), (0, 10)],
        "baseline A1 records the E2 gap: 2/1/0 spawned and 1/1/0 paid"
    );
}

// ---------------------------------------------------------------------------
// C4: one vehicle carrying two passengers registers only one direct kill.
// ---------------------------------------------------------------------------

fn c4_ini() -> &'static str {
    "\
[Tag:Combatant]
[Tag:HostTag]
[Tag:UnitTag]
[Counter:Money]
Scope=House
Min=0
Max=100000
Initial=0
[Counter:StandardPrice]
Scope=Entity
Min=0
Max=100000
Initial=0
[Counter:CombatXP]
Scope=Entity
Min=0
Max=100000
Initial=0
[Entity:Host]
Tags=Combatant,HostTag
Counters=StandardPrice
Container.Capacity=2
Vitality.MaxHP=50
[Entity:Unit]
Tags=Combatant,UnitTag
Counters=StandardPrice
Events=Enter
[Entity:Shooter]
Counters=CombatXP
Events=Shoot,GainXP
[Filter:FindHost]
RequireTags=HostTag
[Filter:FindUnit]
AllowRelation=Self,Ally
RequireTags=UnitTag
[Filter:FindHostForAttack]
AllowRelation=Enemy
RequireTags=HostTag
[SearchArea:EnterArea]
Radius=3
MaxTargets=1
TargetFilter=FindHost
IndexTag=HostTag
[SearchArea:ShootArea]
Radius=8
MaxTargets=1
TargetFilter=FindHostForAttack
[Event:Enter]
Event=OnSpawn
Effect=Eff_SearchArea(Self,EnterArea,EnterHost)
[Effect:EnterHost]
Op=Eff_EnterContainer(Self,Target)
[Event:Shoot]
Event=OnSpawn
Effect=Eff_SearchArea(Self,ShootArea,HitHost)
[Effect:HitHost]
Op=Eff_DealDamage(Target,100)
[Event:GainXP]
Event=OnPostDealDamage
Condition=Cond_ValueLT(HP(Target),1),Cond_HasTag(Target,Combatant)
Effect=Eff_AddCounter(Self,CombatXP,Counter(Target,StandardPrice))
"
}

#[test]
fn c4_baseline_vehicle_with_two_passengers_registers_one_kill() {
    let compiled = compile_ini("m10-3-c4.ini", c4_ini()).unwrap();
    let symbols = compiled.symbols;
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
        flat_map(16, 16),
    )
    .unwrap();
    sim.step(&[
        spawn(&symbols, "Host", 0, 2, 0),
        spawn(&symbols, "Unit", 0, 1, 0),
        spawn(&symbols, "Unit", 0, 2, 1),
    ])
    .unwrap();
    let host = entities_of(&sim, &symbols, "Host")[0];
    let units = entities_of(&sim, &symbols, "Unit");
    assert_eq!(units.len(), 2);
    let price = symbols.counter("StandardPrice").unwrap();
    sim.step(&[
        Command::AddCounter {
            target: ScopeTarget::Entity(host),
            counter: price,
            delta: 20,
        },
        Command::AddCounter {
            target: ScopeTarget::Entity(units[0]),
            counter: price,
            delta: 10,
        },
        Command::AddCounter {
            target: ScopeTarget::Entity(units[1]),
            counter: price,
            delta: 10,
        },
    ])
    .unwrap();
    // Both passengers must be inside before the shooter kills the host.
    let contained: Vec<_> = sim.container_templates(host).collect();
    println!("C4 before kill: host={host:?} units={units:?} contained={contained:?}");
    sim.step(&[spawn(&symbols, "Shooter", 1, 8, 0)]).unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    let shooter = entities_of(&sim, &symbols, "Shooter")[0];
    let xp = sim.counter(
        ScopeTarget::Entity(shooter),
        symbols.counter("CombatXP").unwrap(),
    );
    let alive_host = sim.is_alive(host);
    let alive_units: Vec<_> = units.iter().map(|&u| sim.is_alive(u)).collect();
    println!("C4 after kill: host_alive={alive_host} units_alive={alive_units:?} combat_xp={xp:?}");
    assert!(!alive_host, "host should be destroyed");
    assert_eq!(
        alive_units,
        vec![false, false],
        "passengers are cleared with the host"
    );
    assert_eq!(
        xp,
        Some(20),
        "baseline A1 records the C4 gap: only the vehicle's price is attributed"
    );
    // Keep AbilityTarget referenced so the import surface stays explicit.
    let _ = AbilityTarget::Cell(CellCoord { x: 0, y: 0 });
}
