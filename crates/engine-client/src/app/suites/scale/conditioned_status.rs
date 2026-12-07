// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Cross-platform work and latency evidence for oversubscribed status validation.

use super::{FRAMES, MAX_ENTITIES, MAX_PLAYERS, PER_HOUSE, center, write_hashes};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, MAX_FRAME_STATUS_WORK, Sim};
use std::{error::Error, io, path::Path, time::Instant};

const RULES: &str = "\
[Entity:Scout]
Vitality.MaxHP=10
Statuses=Guard
[Status:Guard]
RemoveValidator=Alive
DisableValidator=Healthy
Modifiers=DamageTaken(0.5)
[Condition:Alive]
Op=Cond_EntityAlive(Self)
[Condition:Healthy]
Op=Cond_ValueGTE(Health,Threshold)
[ValueExpr:Health]
Expr=HP(Self)
[ValueExpr:Threshold]
Expr=5
";

pub(super) fn run(output: &Path) -> Result<(), Box<dyn Error>> {
    let compiled = compile_ini("scale-status.ini", RULES)
        .map_err(|errors| io::Error::other(format!("status benchmark rules: {errors:?}")))?;
    let template = compiled.symbols.template("Scout").expect("scale template");
    let rules_hash = compiled.rules.fingerprint();
    let mut sim = Sim::try_new(compiled.rules, MAX_PLAYERS)
        .map_err(|error| io::Error::other(format!("status benchmark initialization: {error:?}")))?;
    let setup: Vec<_> = (0..MAX_PLAYERS)
        .flat_map(|house| {
            (0..PER_HOUSE).map(move |_| Command::Spawn {
                template,
                house: HouseId(house),
                position: center(0, 0),
            })
        })
        .collect();
    sim.step(&setup)
        .map_err(|error| io::Error::other(format!("status benchmark setup: {error:?}")))?;
    assert_eq!(sim.entities().count(), MAX_ENTITIES);

    let mut times = Vec::with_capacity(FRAMES);
    let mut hashes = Vec::with_capacity(FRAMES);
    let mut work_total = 0;
    let mut work_peak = 0;
    let mut deferred_total = 0;
    let mut deferred_peak = 0;
    let mut exhausted_frames = 0;
    for _ in 0..FRAMES {
        let start = Instant::now();
        sim.step(&[])
            .map_err(|error| io::Error::other(format!("status benchmark step: {error:?}")))?;
        times.push(start.elapsed().as_nanos());
        let work = sim.status_validation_work();
        let deferred = sim.status_validation_pending();
        assert!(work <= MAX_FRAME_STATUS_WORK);
        work_total += work;
        work_peak = work_peak.max(work);
        deferred_total += deferred;
        deferred_peak = deferred_peak.max(deferred);
        exhausted_frames += usize::from(sim.status_validation_diagnostic());
        hashes.push(sim.state_hash());
    }
    assert!(work_total > 0 && deferred_peak > 0 && exhausted_frames > 0);
    assert_eq!(sim.entities().count(), MAX_ENTITIES);
    write_hashes(output, &hashes)?;
    times.sort_unstable();
    let nanos = |percent| times[(FRAMES * percent / 100) - 1];
    println!(
        "profile=status frames={FRAMES} players={MAX_PLAYERS} live={MAX_ENTITIES} rules={rules_hash:016x} final_hash={:016x}",
        hashes[FRAMES - 1]
    );
    println!(
        "step_p50_ns={} step_p95_ns={} step_p99_ns={} validation_work_total={work_total} validation_work_peak={work_peak} deferred_total={deferred_total} deferred_peak={deferred_peak} exhausted_frames={exhausted_frames}",
        nanos(50),
        nanos(95),
        nanos(99)
    );
    Ok(())
}
