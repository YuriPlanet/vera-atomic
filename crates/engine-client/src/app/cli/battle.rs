// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Explicit, offline AI matches. The room sets up a normal pack, not command ownership.
use super::*;
use crate::app::{map_package, session::ScenarioSession};
use crate::session::ai::{AiPlan, MAX_CONFIG_BYTES};
use engine_sim::{HouseId, HouseOutcome};
use std::{
    collections::BTreeMap,
    io::{Read, Write},
};

pub(super) const HELP: &str = "vera-headless battle --map FILE.vascene --pack DIR --room FILE [--ai FILE] --frames N [--record FILE] [--trace FILE] [--sample N] [--counters NAMES]";

pub(super) fn run(args: Vec<OsString>) -> Result<(), Box<dyn Error>> {
    let mut values = BTreeMap::new();
    let mut args = args.into_iter();
    while let Some(key) = args.next() {
        let key = key.into_string().map_err(|_| HELP)?;
        if !matches!(
            key.as_str(),
            "--map"
                | "--pack"
                | "--room"
                | "--ai"
                | "--frames"
                | "--record"
                | "--trace"
                | "--sample"
                | "--counters"
        ) || values
            .insert(key, PathBuf::from(args.next().ok_or(HELP)?))
            .is_some()
        {
            return Err(HELP.into());
        }
    }
    let path = |key: &str| values.get(key).ok_or(HELP);
    let limit = path("--frames")?.to_str().ok_or(HELP)?.parse::<usize>()?;
    if !(1..=engine_net::MAX_RECORDING_FRAMES).contains(&limit) {
        return Err("invalid frame limit".into());
    }
    let settings = crate::ini::read(path("--room")?, 1024 * 1024)?;
    let mut config = cncnet::parse(&settings, "")?;
    let mut bytes = Vec::new();
    std::fs::File::open(path("--map")?)?
        .take(map_package::LIMIT + 1)
        .read_to_end(&mut bytes)?;
    let scene = map_package::Scene::decode(&bytes)?;
    let count = config.players.len();
    let pack = cncnet::pack::Pack::read(path("--pack")?, &scene.parts.typed_layer, count as u32)?;
    pack.assign_sides(&mut config);
    let mut session = ScenarioSession::from_spawn_pack(scene.loaded, &config, &scene.parts, pack)?;
    let h = &mut session.host;
    if let Some(source) = values.get("--ai") {
        let text = crate::ini::read(source, MAX_CONFIG_BYTES)?;
        let plan = AiPlan::compile(
            &source.display().to_string(),
            &text,
            h.rules(),
            h.symbols(),
            h.houses().len(),
        )?;
        if !plan.covers(count) {
            return Err("expected exactly one commander per playing house".into());
        }
        h.configure_ai(Some(plan))?;
    } else if config.spectator {
        cncnet::attach_computers(path("--pack")?, &config, h)?;
    } else {
        return Err("battle requires --ai or an all-computer spectator room".into());
    }
    h.set_ai_starts(scene.parts.starts.values().copied());
    let output = values.get("--record");
    if let Some(output) = output {
        if output.try_exists()? {
            return Err("recording path already exists".into());
        }
        h.start_recording()?;
    }
    let sample = values
        .get("--sample")
        .map(|v| {
            v.to_str()
                .ok_or(HELP)?
                .parse::<std::num::NonZeroU64>()
                .map_err(|_| HELP)
        })
        .transpose()?;
    let mut counters = Vec::new();
    if let Some(raw) = values.get("--counters") {
        for name in raw.to_str().ok_or(HELP)?.split(',') {
            let id = h.symbols().counter(name).ok_or("unknown house counter")?;
            if h.rules().counters[id.0 as usize].scope != engine_schema::Scope::House {
                return Err("not a house counter".into());
            }
            counters.push((name, id))
        }
    }
    let mut trace = if let Some(path) = values.get("--trace") {
        if Some(path) == output {
            return Err("trace and recording need separate paths".into());
        }
        Some(io::BufWriter::new(std::fs::File::create_new(path)?))
    } else {
        None
    };
    let mut outcomes = vec![HouseOutcome::Active; count];
    let mut orders = 0usize;
    let mut rejected = 0usize;
    let mut reasons = BTreeMap::new();
    let mut exhausted = 0usize;
    let mut winner = false;
    for _ in 0..limit {
        h.step(&[])?;
        let work = h.ai_work();
        orders += work.commands;
        rejected += work.rejected;
        if trace.is_some() || work.rejected > 0 {
            for (cmd, rejection) in h.ai_commands() {
                if let Some(reason) = rejection {
                    *reasons.entry(format!("{reason:?}")).or_insert(0usize) += 1;
                }
                if let Some(file) = &mut trace {
                    writeln!(file, "{} {rejection:?} {cmd:?}", h.sim().frame())?;
                }
            }
        }
        exhausted += work.exhausted_commanders;
        for (index, previous) in outcomes.iter_mut().enumerate() {
            let outcome = h
                .sim()
                .house_outcome(HouseId(index as u32))
                .ok_or("unknown player")?;
            if outcome != *previous {
                println!(
                    "frame={} house={index} outcome={outcome:?}",
                    h.sim().frame()
                );
                *previous = outcome;
                winner |= outcome == HouseOutcome::Victorious;
            }
        }
        if sample.is_some_and(|n| h.sim().frame().is_multiple_of(n.get())) {
            let mut units = BTreeMap::new();
            for id in h.sim().entities() {
                if let Some(owner) = h.sim().owner(id)
                    && (owner.0 as usize) < count
                {
                    let template = h.sim().template(id).unwrap();
                    let name = h
                        .symbols()
                        .iter()
                        .find(|e| e.kind == engine_schema::RuleKind::Entity && e.id == template.0)
                        .unwrap();
                    *units.entry((owner.0, &name.name)).or_insert(0usize) += 1;
                    if let Some(file) = &mut trace {
                        let sim = h.sim();
                        let cell = sim.position(id).map(|p| p.cell_floor());
                        write!(
                            file,
                            "{} sample {} {} {id:?} {cell:?}",
                            sim.frame(),
                            owner.0,
                            name.name
                        )?;
                        if h.rules().templates()[template.0 as usize]
                            .route_cycle
                            .is_some()
                        {
                            write!(
                                file,
                                " source={:?} delivery={:?} activity={:?} movement={:?}",
                                sim.gather_resource(id),
                                sim.route_delivery(id),
                                sim.route_activity(id),
                                sim.movement_status(id)
                            )?;
                        }
                        writeln!(file)?;
                    }
                }
            }
            let missions = h
                .ai_missions()
                .into_iter()
                .map(|m| (m.house.0, m.squad, m.step, m.members, m.pending, m.success))
                .collect::<Vec<_>>();
            let resources = (0..count)
                .map(|i| {
                    counters
                        .iter()
                        .map(|&(name, id)| {
                            (
                                name,
                                h.sim()
                                    .counter(engine_sim::ScopeTarget::House(HouseId(i as u32)), id),
                            )
                        })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            println!(
                "frame={} resources={resources:?} units={units:?} squads={missions:?}",
                h.sim().frame()
            );
        }
        if winner || outcomes.iter().all(|s| *s == HouseOutcome::Defeated) {
            break;
        }
    }
    println!(
        "frame={} commands={orders} rejected={rejected} exhausted={exhausted} hash={:016x}",
        h.sim().frame(),
        h.sim().state_hash()
    );
    if let Some(file) = &mut trace {
        file.flush()?;
    }
    if !reasons.is_empty() {
        println!("rejections={reasons:?}")
    }
    if let Some(output) = output {
        let replay = h.finish_recording()?;
        replay.write_file(output)?;
        let replay = engine_net::Replay::read_file(output)?;
        let hashes = h
            .verify(&replay)
            .map_err(|e| io::Error::other(format!("{e:?}")))?;
        println!(
            "verified_frames={} hash={:016x}",
            hashes.len(),
            hashes.last().copied().unwrap_or(0)
        );
    }
    if !winner {
        return Err("no victory before limit or all players defeated".into());
    }
    Ok(())
}
