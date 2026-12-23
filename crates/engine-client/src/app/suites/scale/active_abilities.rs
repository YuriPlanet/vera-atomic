// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Cross-platform evidence for oversubscribed active ability deadlines.
use super::{FRAMES, MAX_ENTITIES, MAX_PLAYERS, PER_HOUSE, center, write_hashes};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{
    AbilityDiagnosticKind, AbilityTarget, Command, HouseId, HouseSetup,
    MAX_ABILITY_ATTEMPTS_PER_FRAME, ScopeTarget, Sim,
};
use std::{error::Error, io, path::Path, sync::Arc, time::Instant};

const RULES: &str = "\
[Counter:Fired]
Scope=Entity
Min=0
Max=1
Initial=0
[Counter:Focus]
Scope=House
Min=0
Max=1000
Initial=1000
[Counter:ChargeFunds]
Scope=House
Min=0
Max=100000
Initial=100000
[Entity:Caster]
Counters=Fired
Abilities=Pulse,BindGroup
[Entity:Marker]
Counters=Fired
Abilities=Pulse,BindGroup
[Ability:Pulse]
TriggerMode=Active
ChargeTime=3
CostMode=DuringCharge
Cost=ChargeFunds(3)
Effects=Eff_AddCounter(Self,Fired,1)
[Ability:BindGroup]
TriggerMode=Active
CostMode=Prepay
Cost=Focus(1)
CastSteps=Capture,Confirm
[CastStep:Capture]
Input=Cell
CaptureArea=Markers
[CastStep:Confirm]
Input=Cell
Effects=Eff_AddCounter(Self,Fired,1)
[SearchArea:Markers]
Radius=8
MaxTargets=16
IndexTag=Marker
";
const GROUP_SIZE: usize = 16;
const SESSIONS_PER_HOUSE: usize = 128;
const BIND_FRAME: usize = 100;
const SELECT_FRAME: usize = 101;
const INVALIDATE_FRAME: usize = 136;

pub(super) fn run(output: &Path) -> Result<(), Box<dyn Error>> {
    let compiled = compile_ini("scale-abilities.ini", RULES)
        .map_err(|errors| io::Error::other(format!("ability benchmark rules: {errors:?}")))?;
    let template = compiled.symbols.template("Caster").expect("scale caster");
    let marker = compiled
        .symbols
        .template("Marker")
        .expect("scale capture marker");
    let counter = compiled.symbols.counter("Fired").expect("effect counter");
    let focus = compiled.symbols.counter("Focus").expect("escrow counter");
    let charge_funds = compiled
        .symbols
        .counter("ChargeFunds")
        .expect("installment counter");
    let ability = compiled.symbols.ability("Pulse").expect("due ability");
    let bind = compiled
        .symbols
        .ability("BindGroup")
        .expect("capture ability");
    let rules_hash = compiled.rules.fingerprint();
    let map = Arc::new(StaticMap::from_cells(
        (0..256)
            .flat_map(|y| {
                (0..256).map(move |x| {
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
    let map_hash = map.fingerprint();
    let houses = (0..MAX_PLAYERS)
        .map(|house| HouseSetup {
            side: house % 2,
            alliance: house,
        })
        .collect();
    let mut sim = Sim::try_new_on_map(compiled.rules, houses, map).map_err(|error| {
        io::Error::other(format!("ability benchmark initialization: {error:?}"))
    })?;
    let setup: Vec<_> = (0..MAX_ENTITIES)
        .map(|i| Command::Spawn {
            template: if i < GROUP_SIZE { marker } else { template },
            house: HouseId((i / PER_HOUSE) as u32),
            position: center((i % 160) as i32, (i / 160) as i32),
        })
        .collect();
    sim.step(&setup)
        .map_err(|error| io::Error::other(format!("ability benchmark setup: {error:?}")))?;
    let casters: Vec<_> = sim.entities().collect();
    assert_eq!(casters.len(), MAX_ENTITIES);
    let bind_inputs: Vec<_> = casters
        .as_chunks::<PER_HOUSE>()
        .0
        .iter()
        .flat_map(|house| {
            house[GROUP_SIZE..GROUP_SIZE + SESSIONS_PER_HOUSE]
                .iter()
                .copied()
        })
        .map(|caster| (caster, sim.owner(caster).expect("live caster has house")))
        .collect();
    let overflow = (*casters.last().unwrap(), HouseId(MAX_PLAYERS - 1));
    let requests: Vec<_> = casters
        .iter()
        .map(|&caster| Command::RequestAbility {
            house: sim.owner(caster).expect("live caster has house"),
            caster: caster.into(),
            ability,
        })
        .collect();
    let mut times = Vec::with_capacity(FRAMES);
    let mut hashes = Vec::with_capacity(FRAMES);
    let mut attempts = 0;
    let mut completed = 0;
    let mut delayed = 0;
    let mut work_peak = 0;
    let mut pending_peak = 0;
    let mut lateness_peak = 0;
    let mut deferred_frames = 0;
    let mut last_completion = 0;
    let mut cleanup_ns = 0;
    let mut capture_rejections = 0;
    for frame in 1..=FRAMES {
        let followup = match frame {
            BIND_FRAME => {
                for &caster in &casters {
                    assert_eq!(sim.counter(ScopeTarget::Entity(caster), counter), Some(1));
                }
                bind_inputs
                    .iter()
                    .chain(std::iter::once(&overflow))
                    .map(|&(caster, house)| Command::RequestAbility {
                        house,
                        caster: caster.into(),
                        ability: bind,
                    })
                    .collect()
            }
            SELECT_FRAME => bind_inputs
                .iter()
                .chain(std::iter::once(&overflow))
                .map(|&(caster, house)| {
                    let pending = sim
                        .cast_sessions(caster)
                        .into_iter()
                        .next()
                        .expect("accepted binding request");
                    Command::SelectAbilityTarget {
                        house,
                        caster: engine_sim::AbilityCaster::Entity(caster),
                        cast: pending.id,
                        stage: pending.stage,
                        attempt: pending.attempt,
                        target: AbilityTarget::Cell(CellCoord { x: 8, y: 0 }),
                    }
                })
                .collect(),
            INVALIDATE_FRAME => {
                for &(caster, _) in &bind_inputs {
                    let session = sim
                        .cast_sessions(caster)
                        .into_iter()
                        .next()
                        .expect("prepared binding");
                    assert_eq!(session.stage, 1);
                    assert_eq!(session.captured.len(), GROUP_SIZE);
                    assert_eq!(session.captured[0].0, casters[0]);
                }
                for house in 0..MAX_PLAYERS {
                    let extra = i64::from(house == overflow.1.0);
                    assert_eq!(
                        sim.counter(ScopeTarget::House(HouseId(house)), focus),
                        Some(1000 - SESSIONS_PER_HOUSE as i64 - extra)
                    );
                }
                let overflowed = sim
                    .cast_sessions(overflow.0)
                    .into_iter()
                    .next()
                    .expect("overflow remains at selection");
                assert_eq!(overflowed.stage, 0);
                assert!(overflowed.captured.is_empty());
                assert_eq!(capture_rejections, 1);
                vec![
                    Command::Despawn { entity: casters[0] },
                    Command::Spawn {
                        template: marker,
                        house: HouseId(0),
                        position: center(0, 0),
                    },
                    Command::CancelOperation {
                        house: overflow.1,
                        operation: engine_sim::OperationId::Cast {
                            caster: overflow.0.into(),
                            cast: overflowed.id,
                        },
                    },
                ]
            }
            _ => Vec::new(),
        };
        let start = Instant::now();
        sim.step(if frame == 1 { &requests } else { &followup })
            .map_err(|error| {
                io::Error::other(format!("ability benchmark frame {frame}: {error:?}"))
            })?;
        let elapsed = start.elapsed().as_nanos();
        times.push(elapsed);
        let work = sim.ability_work();
        assert!(
            work.attempts <= MAX_ABILITY_ATTEMPTS_PER_FRAME,
            "frame {frame}: {work:?}"
        );
        if frame < BIND_FRAME {
            assert_eq!(work.completed, work.attempts, "frame {frame}: {work:?}");
            attempts += work.attempts;
            delayed += work.delayed_attempts;
            pending_peak = pending_peak.max(work.ready_pending);
            lateness_peak = lateness_peak.max(work.max_lateness);
            deferred_frames += usize::from(work.due_deferred);
            if work.completed > 0 {
                last_completion = frame;
            }
        } else if frame == INVALIDATE_FRAME {
            cleanup_ns = elapsed;
            assert!(
                bind_inputs.iter().all(|&(caster, _)| sim
                    .cast_sessions(caster)
                    .into_iter()
                    .next()
                    .is_none())
            );
            assert!(!sim.is_alive(casters[0]));
            assert!(sim.cast_sessions(overflow.0).into_iter().next().is_none());
            for house in 0..MAX_PLAYERS {
                assert_eq!(
                    sim.counter(ScopeTarget::House(HouseId(house)), focus),
                    Some(1000)
                );
            }
        }
        if (2..=4).contains(&frame) {
            assert_eq!(work.charge_updates, MAX_ENTITIES, "frame {frame}: {work:?}");
        }
        if frame == 1 {
            assert_eq!(work.ready_pending, MAX_ENTITIES);
        }
        for diagnostic in sim.ability_diagnostics() {
            assert_eq!(
                diagnostic.kind,
                AbilityDiagnosticKind::CaptureBudget,
                "frame {frame}"
            );
            capture_rejections += 1;
        }
        completed += work.completed;
        work_peak = work_peak.max(work.attempts);
        if completed == MAX_ENTITIES && frame < BIND_FRAME {
            assert_eq!(work.ready_pending, 0);
        }
        hashes.push(sim.state_hash());
    }
    assert_eq!(attempts, MAX_ENTITIES);
    assert_eq!(completed, MAX_ENTITIES);
    assert_eq!(work_peak, MAX_ABILITY_ATTEMPTS_PER_FRAME);
    assert_eq!(pending_peak, MAX_ENTITIES);
    assert!(
        delayed > 0 && lateness_peak > 0 && deferred_frames > 0 && last_completion < BIND_FRAME
    );
    let mut counts = [0; MAX_PLAYERS as usize];
    for caster in sim.entities() {
        counts[sim.owner(caster).expect("live caster").0 as usize] += 1;
    }
    assert_eq!(counts, [PER_HOUSE; MAX_PLAYERS as usize]);
    for house in 0..MAX_PLAYERS {
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(house)), charge_funds),
            Some(100_000 - 3 * PER_HOUSE as i64)
        );
    }
    write_hashes(output, &hashes)?;
    times.sort_unstable();
    let nanos = |percent| times[(FRAMES * percent / 100) - 1];
    println!(
        "profile=abilities frames={FRAMES} players={MAX_PLAYERS} live={MAX_ENTITIES} map={map_hash:016x} rules={rules_hash:016x} final_hash={:016x}",
        hashes[FRAMES - 1]
    );
    println!(
        "simultaneous_charge_installments={MAX_ENTITIES} overlapping_sessions={} captured_members_per_session={GROUP_SIZE} capture_rejections={capture_rejections} cancelled_at_frame={INVALIDATE_FRAME} cancellation_step_ns={cleanup_ns}",
        bind_inputs.len()
    );
    println!(
        "step_p50_ns={} step_p95_ns={} step_p99_ns={} attempts={attempts} completed={completed} work_peak={work_peak} pending_peak={pending_peak} delayed_attempts={delayed} max_lateness_frames={lateness_peak} deferred_frames={deferred_frames} last_completion_frame={last_completion}",
        nanos(50),
        nanos(95),
        nanos(99)
    );
    Ok(())
}
