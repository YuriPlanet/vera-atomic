// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::error::Error;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{TemplateId, compile_ini};
use engine_sim::{
    Command, HouseId, HouseSetup, MAX_ENTITIES, MAX_PLAYERS, PATHS_PER_FRAME, Position, Sim,
};

const FRAMES: usize = 500;
const PER_HOUSE: usize = 625;
const PATROLLERS: usize = 16;

mod active_abilities;
mod conditioned_status;
mod mixed_combat;
mod objects;
mod production;
mod subcell;
mod yielding;

fn center(x: i32, y: i32) -> Position {
    let coordinate = |axis| SimFixed::from_bits((i64::from(axis) << 32) + (1 << 31));
    Position {
        x: coordinate(x),
        y: coordinate(y),
    }
}

fn offset(house: usize, x: i32, y: i32) -> CellCoord {
    CellCoord {
        x: -128 + (house % 8) as i32 * 32 + x,
        y: -128 + (house / 8) as i32 * 64 + y,
    }
}

fn spawn(template: TemplateId, house: usize, cell: CellCoord) -> Command {
    Command::Spawn {
        template,
        house: HouseId(house as u32),
        position: center(cell.x, cell.y),
    }
}

/// Compile the exact original rules used by the selected battlefield profile.
pub fn compiled_rules_for_profile(
    profile: &str,
) -> Result<engine_schema::Compilation, Box<dyn Error>> {
    let fog = match profile {
        "mixed-combat-off" | "mixed-combat-on" => false,
        "fog-1" | "fog-4" => true,
        name if name.starts_with("m54-") => {
            let (name, serial) = name
                .strip_suffix("-serial")
                .map_or((name, false), |name| (name, true));
            let parts: Vec<_> = name.split('-').collect();
            match parts.as_slice() {
                [
                    "m54",
                    scene @ ("mixed" | "fog"),
                    workers @ ("1" | "4" | "8"),
                    "on" | "off",
                ] if !serial || *workers != "1" => *scene == "fog",
                _ => return Err(io::Error::other("invalid m54 profile").into()),
            }
        }
        _ => {
            return Err(
                io::Error::other("runtime rules are unsupported for this scale profile").into(),
            );
        }
    };
    mixed_combat::compiled_rules(fog)
}

/// Export just the public names required to assemble this benchmark's scene.
pub fn export_profile_rules(
    profile: &str,
    strip: engine_schema::vrules::StripMode,
) -> Result<Vec<u8>, Box<dyn Error>> {
    use engine_schema::{RuleKind, vrules};
    if strip == vrules::StripMode::All {
        return Err(io::Error::other(
            "scale profiles require named bindings; --strip-all is unavailable",
        )
        .into());
    }
    let compiled = compiled_rules_for_profile(profile)?;
    let bindings = [
        (RuleKind::Entity, "Factory"),
        (RuleKind::Entity, "Caster"),
        (RuleKind::Entity, "Instant"),
        (RuleKind::Entity, "Charged"),
        (RuleKind::Entity, "GroundMover"),
        (RuleKind::Entity, "AirMover"),
        (RuleKind::Entity, "Reserve"),
        (RuleKind::Entity, "Product"),
        (RuleKind::Ability, "Build"),
        (RuleKind::Ability, "Research"),
        (RuleKind::Ability, "Pulse"),
        (RuleKind::Counter, "InstantFire"),
        (RuleKind::Counter, "ChargedFire"),
        (RuleKind::Counter, "ResearchDone"),
        (RuleKind::Counter, "CastDone"),
        (RuleKind::Counter, "Produced"),
        (RuleKind::Counter, "Funds"),
    ];
    Ok(vrules::export_runtime_rules_with_bindings(
        &compiled, strip, &bindings,
    )?)
}

pub fn run_with_rules(
    profile: &str,
    output: &Path,
    compilation: Option<engine_schema::Compilation>,
) -> Result<(), Box<dyn Error>> {
    if compilation.is_some()
        && !matches!(
            profile,
            "mixed-combat-off" | "mixed-combat-on" | "fog-1" | "fog-4"
        )
        && !profile.starts_with("m54-")
    {
        return Err(
            io::Error::other("runtime rules are unsupported for this scale profile").into(),
        );
    }
    let burst = match profile {
        "mixed" => false,
        "burst" => true,
        "abilities" => return active_abilities::run(output),
        "status" => return conditioned_status::run(output),
        "production" => return production::run(output),
        "yielding" => return yielding::run(output),
        "objects" => return objects::run(output),
        "subcell" => return subcell::run(output),
        "mixed-combat-off" => return mixed_combat::run(output, false, compilation),
        "mixed-combat-on" => return mixed_combat::run(output, true, compilation),
        "fog-1" => return mixed_combat::run_fog(output, 1, compilation),
        "fog-4" => return mixed_combat::run_fog(output, 4, compilation),
        profile if profile.starts_with("m54-") => {
            let (profile, serial_weapons) = match profile.strip_suffix("-serial") {
                Some(profile) => (profile, true),
                None => (profile, false),
            };
            let parts: Vec<_> = profile.split('-').collect();
            if let ["m54", scene, workers, observer] = parts.as_slice() {
                let fog = match *scene {
                    "mixed" => false,
                    "fog" => true,
                    _ => return Err(io::Error::other("invalid m54 scene").into()),
                };
                let workers = match *workers {
                    "1" => 1,
                    "4" => 4,
                    "8" => 8,
                    _ => return Err(io::Error::other("expected 1, 4 or 8 workers").into()),
                };
                let observed = match *observer {
                    "off" => false,
                    "on" => true,
                    _ => return Err(io::Error::other("expected observer on or off").into()),
                };
                if serial_weapons && workers == 1 {
                    return Err(
                        io::Error::other("serial control requires 4 or 8 path workers").into(),
                    );
                }
                return mixed_combat::run_matrix(
                    output,
                    fog,
                    workers,
                    observed,
                    serial_weapons,
                    compilation,
                );
            }
            return Err(io::Error::other("invalid m54 profile").into());
        }
        _ => {
            return Err(io::Error::other(
                "expected scale profile mixed, burst, status, production, abilities, yielding, objects, subcell, mixed-combat-off, mixed-combat-on, fog-1, fog-4 or m54-{mixed|fog}-{1|4|8}-{off|on}[-serial]",
            )
            .into());
        }
    };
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
    let compiled = compile_ini("demo.ini", include_str!("../../session/demo.ini"))
        .map_err(|errors| io::Error::other(format!("scale rules: {errors:?}")))?;
    let template = compiled
        .symbols
        .template("Scout")
        .ok_or_else(|| io::Error::other("missing scale template"))?;
    let houses: Vec<_> = (0..MAX_PLAYERS)
        .map(|house| HouseSetup {
            side: house % 2,
            alliance: house,
        })
        .collect();
    let mut sim = Sim::try_new_on_map(compiled.rules.clone(), houses, Arc::clone(&map))
        .map_err(|error| io::Error::other(format!("scale initialization: {error:?}")))?;
    let mut setup = Vec::with_capacity(MAX_ENTITIES);
    for house in 0..MAX_PLAYERS as usize {
        if !burst {
            setup.extend((0..PATROLLERS).map(|i| {
                spawn(
                    template,
                    house,
                    offset(house, 8 + (i % 4) as i32, 36 + (i / 4) as i32),
                )
            }));
        }
        let counts = if burst {
            PER_HOUSE
        } else {
            PER_HOUSE - PATROLLERS
        };
        setup.extend((0..counts).map(|i| {
            spawn(
                template,
                house,
                offset(house, 3 + (i % 25) as i32, 3 + (i / 25) as i32),
            )
        }));
    }
    sim.step(&setup)
        .map_err(|error| io::Error::other(format!("scale setup: {error:?}")))?;
    let mut groups = vec![Vec::new(); MAX_PLAYERS as usize];
    for entity in sim.entities() {
        let house = sim.owner(entity).expect("live member has owner").0 as usize;
        let cell = sim
            .position(entity)
            .expect("live member has position")
            .cell_floor();
        let origin = offset(house, 8, 36);
        if burst
            || ((origin.x..origin.x + 4).contains(&cell.x)
                && (origin.y..origin.y + 4).contains(&cell.y))
        {
            groups[house].push(entity);
        }
    }
    assert!(
        groups
            .iter()
            .all(|members| members.len() == if burst { PER_HOUSE } else { PATROLLERS })
    );
    let mut hashes = Vec::with_capacity(FRAMES);
    let mut times = Vec::with_capacity(FRAMES);
    let mut pending_peak = 0;
    let mut request_total = 0;
    let mut candidates = 0;
    let mut heap_pops = 0;
    let mut diagnostics = 0;
    let mut recreated = 0;
    for frame in 1..=FRAMES {
        let mut commands = Vec::new();
        let mut retired = Vec::new();
        if frame == 1 {
            commands.extend(
                groups
                    .iter()
                    .enumerate()
                    .map(|(house, entities)| Command::Move {
                        house: HouseId(house as u32),
                        entities: entities.clone(),
                        target: if burst {
                            offset(house, 15, 45)
                        } else {
                            offset(house, 17, 45)
                        },
                        append: false,
                    }),
            );
        } else if frame == 2 && !burst {
            commands.extend(
                groups
                    .iter()
                    .enumerate()
                    .map(|(house, entities)| Command::Patrol {
                        house: HouseId(house as u32),
                        entities: entities.clone(),
                        points: vec![
                            offset(house, 21, 48),
                            offset(house, 17, 49),
                            offset(house, 17, 45),
                        ],
                        append: true,
                    }),
            );
        } else if !burst && frame % 50 == 0 {
            for entity in sim.entities() {
                let house = sim.owner(entity).expect("live member has owner").0 as usize;
                let initial = offset(house, 3, 3);
                if sim.position(entity) == Some(center(initial.x, initial.y)) {
                    commands.push(Command::Despawn { entity });
                    commands.push(spawn(template, house, initial));
                    retired.push(entity);
                }
            }
            assert_eq!(commands.len(), MAX_PLAYERS as usize * 2);
        }

        let start = Instant::now();
        sim.step(&commands)
            .map_err(|error| io::Error::other(format!("scale frame {frame}: {error:?}")))?;
        times.push(start.elapsed().as_nanos());
        hashes.push(sim.state_hash());
        let work = sim.movement_work();
        assert!(
            work.requests <= PATHS_PER_FRAME && !work.requests_out_of_order,
            "frame {frame}: {work:?}"
        );
        if burst {
            assert_eq!(
                work.requests, PATHS_PER_FRAME,
                "burst stalled at frame {frame}"
            );
        }
        if frame == 1 || (!burst && frame == 2) {
            assert_eq!(work.orders_accepted, MAX_PLAYERS as usize, "frame {frame}");
        }
        let mut counts = [0; MAX_PLAYERS as usize];
        let mut replaced = [false; MAX_PLAYERS as usize];
        for entity in sim.entities() {
            let house = sim.owner(entity).expect("live member has owner").0 as usize;
            counts[house] += 1;
            if !retired.is_empty() {
                let cell = offset(house, 3, 3);
                replaced[house] |= sim.position(entity) == Some(center(cell.x, cell.y));
            }
        }
        assert_eq!(counts, [PER_HOUSE; MAX_PLAYERS as usize], "frame {frame}");
        if !retired.is_empty() {
            assert!(retired.iter().all(|&entity| !sim.is_alive(entity)));
            assert!(replaced.into_iter().all(|present| present));
            recreated += retired.len();
        }
        request_total += work.requests;
        pending_peak = pending_peak.max(work.pending);
        candidates += work.candidate_checks;
        heap_pops += work.search_pops;
        diagnostics += sim.movement_diagnostics().len();
    }
    let pending = sim.movement_work().pending;
    if burst {
        assert_eq!(request_total, FRAMES * PATHS_PER_FRAME);
        assert!(pending >= MAX_ENTITIES - FRAMES * PATHS_PER_FRAME);
    } else {
        assert_eq!(recreated, FRAMES / 50 * MAX_PLAYERS as usize);
        for (house, group) in groups.iter().enumerate() {
            assert!(
                group.iter().any(|&entity| sim
                    .movement_status(entity)
                    .is_some_and(|status| status.arrivals > 0 && status.cycles > 0)),
                "house {house} did not complete a patrol"
            );
        }
    }
    write_hashes(output, &hashes)?;
    times.sort_unstable();
    let nanos = |percent| times[(FRAMES * percent / 100) - 1];
    println!(
        "profile={profile} frames={FRAMES} players={MAX_PLAYERS} live={MAX_ENTITIES} map={:016x} rules={:016x} final_hash={:016x}",
        map.fingerprint(),
        compiled.rules.fingerprint(),
        hashes[FRAMES - 1]
    );
    println!(
        "step_p50_ns={} step_p95_ns={} step_p99_ns={} requests={request_total} pending={pending} pending_peak={pending_peak} candidate_checks={candidates} search_pops={heap_pops} movement_diagnostics={diagnostics} recreated={recreated}",
        nanos(50),
        nanos(95),
        nanos(99)
    );
    Ok(())
}

fn write_hashes(output: &Path, hashes: &[u64]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)?;
    for hash in hashes {
        writeln!(file, "{hash:016x}")?;
    }
    Ok(())
}
