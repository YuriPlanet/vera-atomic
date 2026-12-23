// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Evidence for simultaneous installment payments and completed orders at occupied exits.

use super::{FRAMES, MAX_ENTITIES, MAX_PLAYERS, PER_HOUSE, offset, spawn, write_hashes};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{
    Command, HouseId, HouseSetup, MAX_PRODUCTION_ATTEMPTS_PER_FRAME, ScopeTarget, Sim,
};
use std::{error::Error, io, path::Path, sync::Arc, time::Instant};

const FACTORIES_PER_HOUSE: usize = PER_HOUSE / 2;
const INITIAL_MONEY: i64 = 1250;
const INSTALLMENTS: usize = 4;
const RELEASE_FRAMES: [usize; 4] = [80, 190, 300, 415];
const RULES: &str = "\
[Entity:Factory]
Abilities=Build
[Entity:Blocker]
[Entity:Output]
Events=Produced
[Ability:Build]
TriggerMode=Active
ChargeTime=4
CostMode=DuringCharge
Cost=Money(4)
QueueManager=Single
ChargeModifier=BuildSpeed
ProduceEntity=Output
[QueueManager:Single]
Capacity=1
ExitOffsets=Offset(1,0)
[Counter:Money]
Scope=House
Min=0
Max=1250
Initial=1250
[Counter:Produced]
Scope=House
Min=0
Max=625
Initial=0
[Event:Produced]
Event=OnProducedFromFactory
Effect=Eff_AddCounter(CasterHouse,Produced,1)
";

pub(super) fn run(output: &Path) -> Result<(), Box<dyn Error>> {
    let compiled = compile_ini("scale-production.ini", RULES)
        .map_err(|errors| io::Error::other(format!("production benchmark rules: {errors:?}")))?;
    let factory = compiled.symbols.template("Factory").unwrap();
    let blocker = compiled.symbols.template("Blocker").unwrap();
    let ability = compiled.symbols.ability("Build").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
    let produced = compiled.symbols.counter("Produced").unwrap();
    let rules_hash = compiled.rules.fingerprint();
    let map = Arc::new(StaticMap::from_cells(
        (-128..128)
            .flat_map(|y| {
                (-128..128).map(move |x| {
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
    )?);
    let houses: Vec<_> = (0..MAX_PLAYERS)
        .map(|house| HouseSetup {
            side: house % 2,
            alliance: house,
        })
        .collect();
    let mut sim = Sim::try_new_on_map(compiled.rules, houses, Arc::clone(&map))
        .map_err(|error| io::Error::other(format!("production initialization: {error:?}")))?;
    let mut setup = Vec::with_capacity(MAX_ENTITIES);
    for house in 0..MAX_PLAYERS as usize {
        for index in 0..FACTORIES_PER_HOUSE {
            let x = 2 * (index % 16) as i32;
            let y = (index / 16) as i32;
            setup.push(spawn(factory, house, offset(house, x, y)));
            setup.push(spawn(blocker, house, offset(house, x + 1, y)));
        }
        setup.push(spawn(blocker, house, offset(house, 31, 63)));
    }
    assert_eq!(setup.len(), MAX_ENTITIES);
    sim.step(&setup)
        .map_err(|error| io::Error::other(format!("production setup: {error:?}")))?;
    let factories = sim
        .entities()
        .filter(|&entity| sim.template(entity) == Some(factory));
    let requests: Vec<_> = factories
        .map(|caster| Command::RequestAbility {
            house: sim.owner(caster).unwrap(),
            caster: caster.into(),
            ability,
        })
        .collect();
    let orders = FACTORIES_PER_HOUSE * MAX_PLAYERS as usize;
    assert_eq!(requests.len(), orders);
    let mut releases = [(); RELEASE_FRAMES.len()].map(|_| Vec::new());
    for entity in sim
        .entities()
        .filter(|&entity| sim.template(entity) == Some(blocker))
    {
        let house = sim.owner(entity).unwrap().0 as usize;
        let cell = sim.position(entity).unwrap().cell_floor();
        let origin = offset(house, 0, 0);
        let y = cell.y - origin.y;
        if y < 63 {
            let index = (y * 16 + (cell.x - origin.x) / 2) as usize;
            releases[index % RELEASE_FRAMES.len()].push(Command::Despawn { entity });
        }
    }
    assert_eq!(releases.iter().map(Vec::len).sum::<usize>(), orders);

    let mut times = Vec::with_capacity(FRAMES);
    let mut hashes = Vec::with_capacity(FRAMES);
    let mut waiting_total = 0;
    let mut waiting_peak = 0;
    let mut attempts = 0;
    let mut exit_probes = 0;
    let mut exit_cells = 0;
    let mut exit_deferred_frames = 0;
    let mut finished = 0;
    let mut released = 0;
    let mut minimum_live = MAX_ENTITIES;
    for frame in 1..=FRAMES {
        let commands: &[Command] = if frame == 1 {
            &requests
        } else if let Some(index) = RELEASE_FRAMES.iter().position(|&release| release == frame) {
            &releases[index]
        } else {
            &[]
        };
        if RELEASE_FRAMES.contains(&frame) {
            released += commands.len();
        }
        let start = Instant::now();
        sim.step(commands)
            .map_err(|error| io::Error::other(format!("production frame {frame}: {error:?}")))?;
        times.push(start.elapsed().as_nanos());
        finished = 0;
        let paid_per_order = frame.saturating_sub(1).min(INSTALLMENTS);
        for index in 0..MAX_PLAYERS {
            let target = ScopeTarget::House(HouseId(index));
            assert_eq!(
                sim.counter(target, money),
                Some(INITIAL_MONEY - (paid_per_order * FACTORIES_PER_HOUSE) as i64),
                "wrong installments at frame {frame}, house {index}"
            );
            finished += sim.counter(target, produced).unwrap() as usize;
        }
        if frame < RELEASE_FRAMES[0] {
            assert_eq!(finished, 0, "an occupied exit produced at frame {frame}");
        }
        let waiting = orders - finished;
        let work = sim.production_work();
        assert_eq!(work.pending_orders, waiting, "frame {frame}");
        assert!(work.attempts <= MAX_PRODUCTION_ATTEMPTS_PER_FRAME);
        attempts += work.attempts;
        exit_probes += work.exit_probes;
        exit_cells += work.exit_cell_budget_used;
        exit_deferred_frames += usize::from(work.exit_budget_deferred);
        if frame >= 5 {
            waiting_total += waiting;
            waiting_peak = waiting_peak.max(waiting);
        }
        minimum_live = minimum_live.min(MAX_ENTITIES - released + finished);
        hashes.push(sim.state_hash());
    }
    assert_eq!(finished, orders, "some orders never completed");
    assert_eq!(sim.entities().count(), MAX_ENTITIES);
    write_hashes(output, &hashes)?;
    times.sort_unstable();
    let nanos = |percent| times[(FRAMES * percent / 100) - 1];
    println!(
        "profile=production frames={FRAMES} players={MAX_PLAYERS} live_initial={MAX_ENTITIES} live_min={minimum_live} live_final={MAX_ENTITIES} map={:016x} rules={rules_hash:016x} final_hash={:016x}",
        map.fingerprint(),
        hashes[FRAMES - 1]
    );
    println!(
        "step_p50_ns={} step_p95_ns={} step_p99_ns={} orders={orders} installments_per_order={INSTALLMENTS} completed={finished} attempts={attempts} exit_probes={exit_probes} exit_cell_budget_used={exit_cells} exit_budget_deferred_frames={exit_deferred_frames} due_waiting_total={waiting_total} due_waiting_peak={waiting_peak}",
        nanos(50),
        nanos(95),
        nanos(99)
    );
    Ok(())
}
