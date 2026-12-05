// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A shared 32-house battlefield; observer modes differ only in instrumentation.
use super::{FRAMES, MAX_PLAYERS, offset, spawn, write_hashes};
use engine_client::session::SessionHost;
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::{AbilityId, CounterId, TemplateId, compile_ini};
use engine_sim::{
    Command, EntityId, FrameObserver, FramePhase, FrameStats, HouseId, HouseSetup, MovementWork,
    OperationId, ProductionOrderId, ScopeTarget,
};
use std::{error::Error, io, path::Path, time::Instant};

const HOLD_FRAME: usize = 2;
const RELEASE_FRAME: usize = 100;
const RULES: &str = include_str!("scale_mixed.ini");

#[derive(Clone, Copy)]
struct Layout {
    houses: usize,
    fighters: usize,
    ground: usize,
    air: usize,
    reserve: usize,
    frames: usize,
}

impl Layout {
    fn per_house(self) -> usize {
        2 + 2 * self.fighters + self.ground + self.air + self.reserve
    }
}

struct Members {
    factory: Option<EntityId>,
    caster: Option<EntityId>,
    instant: Vec<EntityId>,
    charged: Vec<EntityId>,
    ground: Vec<EntityId>,
    air: Vec<EntityId>,
    reserve: Vec<EntityId>,
}

#[derive(Default)]
struct PhaseTimes {
    active: Option<(FramePhase, Instant)>,
    samples: Vec<(FramePhase, Vec<u128>)>,
    weapon_candidates: u64,
    weapon_budget_units: u64,
    production_due: u64,
    production_charge_due: u64,
    ability_due: u64,
    ability_charge_due: u64,
    production_lateness: u64,
    production_oldest_due_lateness: Option<u64>,
    production_charge_lateness: u64,
    ability_lateness: u64,
    ability_oldest_due_lateness: Option<u64>,
}

impl PhaseTimes {
    fn new(frames: usize) -> Self {
        let phases = [
            FramePhase::Commands,
            FramePhase::RootEvents,
            FramePhase::Ground,
            FramePhase::VectorBody,
            FramePhase::CellEvents,
            FramePhase::VectorProjectile,
            FramePhase::Economy,
            FramePhase::WeaponValidation,
            FramePhase::Production,
            FramePhase::Abilities,
            FramePhase::Weapons,
            FramePhase::EcaStatus,
            FramePhase::AutoProduction,
        ];
        Self {
            active: None,
            samples: phases
                .into_iter()
                .map(|phase| (phase, Vec::with_capacity(frames)))
                .collect(),
            weapon_candidates: 0,
            weapon_budget_units: 0,
            production_due: 0,
            production_charge_due: 0,
            ability_due: 0,
            ability_charge_due: 0,
            production_lateness: 0,
            production_oldest_due_lateness: None,
            production_charge_lateness: 0,
            ability_lateness: 0,
            ability_oldest_due_lateness: None,
        }
    }
}

impl FrameObserver for PhaseTimes {
    fn transition(&mut self, phase: FramePhase, stats: FrameStats) {
        if let Some((name, start)) = self.active.take() {
            let nanos = start.elapsed().as_nanos();
            self.samples
                .iter_mut()
                .find(|(key, _)| *key == name)
                .expect("known frame phase")
                .1
                .push(nanos);
        }
        if phase != FramePhase::End {
            self.active = Some((phase, Instant::now()));
        } else {
            self.weapon_candidates += stats.weapon_candidates;
            self.weapon_budget_units += stats.weapon_budget_units;
            self.production_due += stats.production_due_processed;
            self.production_charge_due += stats.production_charge_due_processed;
            self.ability_due += stats.ability_due_processed;
            self.ability_charge_due += stats.ability_charge_due_processed;
            self.production_charge_lateness = self
                .production_charge_lateness
                .max(stats.production_charge_due_max_lateness);
            self.production_lateness = self
                .production_lateness
                .max(stats.production_due_max_lateness);
            self.production_oldest_due_lateness = self
                .production_oldest_due_lateness
                .max(stats.production_oldest_due_lateness);
            self.ability_lateness = self.ability_lateness.max(stats.ability_due_max_lateness);
            self.ability_oldest_due_lateness = self
                .ability_oldest_due_lateness
                .max(stats.ability_oldest_due_lateness);
        }
    }
}

struct Outcome {
    hashes: Vec<u64>,
    step_ns: Vec<u128>,
    snapshot_ns: Vec<u128>,
    snapshot_entities: Vec<usize>,
    phases: PhaseTimes,
    map_hash: u64,
    rules_hash: u64,
    candidates: usize,
    scheduled_peak: usize,
    production_pending_peak: usize,
    move_pending_peak: usize,
    max_lateness: u64,
    instant_shots: i64,
    charged_shots: i64,
    damage: i64,
    ground_moved: usize,
    air_moved: usize,
    research_completed: i64,
    casts_completed: i64,
    products: usize,
    spent: i64,
    production_frame: usize,
}

fn template(symbols: &engine_schema::Symbols, name: &str) -> io::Result<TemplateId> {
    symbols
        .template(name)
        .ok_or_else(|| io::Error::other(format!("missing template {name}")))
}

fn ability(symbols: &engine_schema::Symbols, name: &str) -> io::Result<AbilityId> {
    symbols
        .ability(name)
        .ok_or_else(|| io::Error::other(format!("missing ability {name}")))
}

fn counter(symbols: &engine_schema::Symbols, name: &str) -> io::Result<CounterId> {
    symbols
        .counter(name)
        .ok_or_else(|| io::Error::other(format!("missing counter {name}")))
}

fn battlefield(
    layout: Layout,
    observed: bool,
    failure_hash_output: Option<&Path>,
) -> Result<Outcome, Box<dyn Error>> {
    let compiled = compile_ini("scale-mixed.ini", RULES)
        .map_err(|errors| io::Error::other(format!("mixed combat rules: {errors:?}")))?;
    let symbols = &compiled.symbols;
    let factory = template(symbols, "Factory")?;
    let caster = template(symbols, "Caster")?;
    let instant = template(symbols, "Instant")?;
    let charged = template(symbols, "Charged")?;
    let ground = template(symbols, "GroundMover")?;
    let air = template(symbols, "AirMover")?;
    let reserve = template(symbols, "Reserve")?;
    let product = template(symbols, "Product")?;
    let build = ability(symbols, "Build")?;
    let research = ability(symbols, "Research")?;
    let pulse = ability(symbols, "Pulse")?;
    let instant_fire = counter(symbols, "InstantFire")?;
    let charged_fire = counter(symbols, "ChargedFire")?;
    let research_done = counter(symbols, "ResearchDone")?;
    let cast_done = counter(symbols, "CastDone")?;
    let produced = counter(symbols, "Produced")?;
    let funds = counter(symbols, "Funds")?;
    let map = StaticMap::from_cells(
        (-128..128)
            .flat_map(|y| {
                (-128..128).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )?;
    let houses = (0..layout.houses)
        .map(|house| HouseSetup {
            side: (house % 2) as u32,
            alliance: house as u32,
        })
        .collect();
    let mut setup = Vec::with_capacity(layout.houses * layout.per_house());
    for house in 0..layout.houses {
        setup.push(spawn(factory, house, offset(house, 5, 3)));
        setup.push(spawn(caster, house, offset(house, 7, 3)));
        for index in 0..2 * layout.fighters {
            let x = if house % 2 == 0 { 20 } else { 0 } + (index % 12) as i32;
            let y = 12 + (index / 12) as i32;
            setup.push(spawn(
                if index < layout.fighters {
                    instant
                } else {
                    charged
                },
                house,
                offset(house, x, y),
            ));
        }
        for index in 0..layout.ground + layout.air + layout.reserve {
            let kind = if index < layout.ground {
                ground
            } else if index < layout.ground + layout.air {
                air
            } else {
                reserve
            };
            let (mut x, mut y) = ((index % 32) as i32, 45 + (index / 32) as i32);
            // Keep a real gate in the otherwise continuous reserve wall.
            if index >= layout.ground + layout.air && (x, y) == (15, 52) {
                (x, y) = (30, 57);
            }
            setup.push(spawn(kind, house, offset(house, x, y)));
        }
    }
    let mut host = SessionHost::new(map, compiled, houses, setup)?;
    let (rules_hash, map_hash) = host.scenario_fingerprints();
    let sim = host.sim();
    let mut rows: Vec<_> = (0..layout.houses)
        .map(|_| Members {
            factory: None,
            caster: None,
            instant: Vec::new(),
            charged: Vec::new(),
            ground: Vec::new(),
            air: Vec::new(),
            reserve: Vec::new(),
        })
        .collect();
    for entity in sim.entities() {
        let row = &mut rows[sim.owner(entity).expect("live owner").0 as usize];
        match sim.template(entity) {
            Some(id) if id == factory => row.factory = Some(entity),
            Some(id) if id == caster => row.caster = Some(entity),
            Some(id) if id == instant => row.instant.push(entity),
            Some(id) if id == charged => row.charged.push(entity),
            Some(id) if id == ground => row.ground.push(entity),
            Some(id) if id == air => row.air.push(entity),
            Some(id) if id == reserve => row.reserve.push(entity),
            _ => return Err(io::Error::other("unexpected setup entity").into()),
        }
    }
    if rows
        .iter()
        .any(|row| row.factory.is_none() || row.caster.is_none())
    {
        return Err(io::Error::other("missing factory or caster").into());
    }
    let initial_ground: Vec<Vec<_>> = rows
        .iter()
        .map(|row| row.ground.iter().map(|&id| sim.position(id)).collect())
        .collect();
    let initial_air: Vec<Vec<_>> = rows
        .iter()
        .map(|row| row.air.iter().map(|&id| sim.position(id)).collect())
        .collect();
    let initial_hp: i64 = rows
        .iter()
        .flat_map(|row| row.instant.iter().chain(&row.charged))
        .map(|&id| sim.health(id).expect("combat unit health").0)
        .sum();
    let initial_fire: Vec<_> = (0..layout.houses)
        .map(|house| {
            let target = ScopeTarget::House(HouseId(house as u32));
            (
                sim.counter(target, instant_fire).unwrap_or(0),
                sim.counter(target, charged_fire).unwrap_or(0),
            )
        })
        .collect();
    let mut orders: Vec<Option<ProductionOrderId>> = vec![None; layout.houses];
    let mut released = false;
    let mut production_frame = None;
    let mut phases = if observed {
        PhaseTimes::new(layout.frames)
    } else {
        PhaseTimes::default()
    };
    let mut hashes = Vec::with_capacity(layout.frames);
    let mut step_ns = Vec::with_capacity(layout.frames);
    let mut snapshot_ns = Vec::with_capacity(layout.frames);
    let mut snapshot_entities = Vec::with_capacity(layout.frames);
    let mut previous = None;
    let mut candidates = 0;
    let mut scheduled_peak = 0;
    let mut production_pending_peak = 0;
    let mut move_pending_peak = 0;
    let mut max_lateness = 0;
    let mut middle_fire = vec![(0, 0); layout.houses];
    let mut first_work = MovementWork::default();
    let mut movement_totals = (0_usize, 0_usize, 0_usize, 0_usize);
    let mut first_positions = Vec::new();
    let mut diagnostic_count = 0;
    let mut diagnostic_samples = Vec::new();
    let mut ground_crossed = vec![vec![false; layout.ground]; layout.houses];
    for frame in 1..=layout.frames {
        let mut commands = Vec::new();
        if frame == 1 {
            for (house, row) in rows.iter().enumerate() {
                let house_id = HouseId(house as u32);
                for (actor, action) in [
                    (row.factory.unwrap(), build),
                    (row.factory.unwrap(), research),
                    (row.caster.unwrap(), pulse),
                ] {
                    commands.push(Command::RequestAbility {
                        house: house_id,
                        caster: actor,
                        ability: action,
                    });
                }
                for members in [&row.ground, &row.air] {
                    commands.push(Command::Move {
                        house: house_id,
                        entities: members.clone(),
                        target: offset(house, 15, 60),
                        append: false,
                    });
                }
            }
        }
        if frame == HOLD_FRAME || frame == RELEASE_FRAME {
            for (house, row) in rows.iter().enumerate() {
                commands.push(Command::SetProductionHold {
                    house: HouseId(house as u32),
                    operation: OperationId::EntityProduction {
                        entity: row.factory.unwrap(),
                        order: orders[house].expect("build admitted"),
                    },
                    held: frame == HOLD_FRAME,
                });
            }
        }
        if frame > RELEASE_FRAME && !released {
            let due = rows.iter().enumerate().all(|(house, row)| {
                host.sim()
                    .production_queue(row.factory.unwrap())
                    .iter()
                    .find(|entry| Some(entry.id) == orders[house])
                    .is_some_and(|entry| entry.due_frame == Some(host.sim().frame() + 1))
            });
            if due {
                commands.extend(rows.iter().map(|row| Command::Despawn {
                    entity: row.reserve[0],
                }));
                released = true;
                production_frame = Some(frame);
            }
        }
        let start = Instant::now();
        if observed {
            host.step_observed(&commands, &mut phases)?;
        } else {
            host.step(&commands)?;
        }
        step_ns.push(start.elapsed().as_nanos());
        let sim = host.sim();
        if frame == 1 {
            for (house, row) in rows.iter().enumerate() {
                orders[house] = sim
                    .production_queue(row.factory.unwrap())
                    .iter()
                    .find(|entry| entry.ability == build)
                    .map(|entry| entry.id);
                if orders[house].is_none() {
                    return Err(io::Error::other("build was not admitted").into());
                }
            }
        }
        let mut counts = vec![0; layout.houses];
        for entity in sim.entities() {
            counts[sim.owner(entity).expect("live owner").0 as usize] += 1;
        }
        if counts.iter().any(|&count| count != layout.per_house()) {
            return Err(
                io::Error::other(format!("mixed frame {frame}: house counts {counts:?}")).into(),
            );
        }
        if released {
            for (house, row) in rows.iter().enumerate() {
                if sim.is_alive(row.reserve[0])
                    || sim.counter(ScopeTarget::House(HouseId(house as u32)), produced) != Some(1)
                {
                    return Err(io::Error::other(format!(
                        "mixed frame {frame}: missing produced notification for house {house}"
                    ))
                    .into());
                }
            }
        }
        if frame == layout.frames / 2 {
            for (house, entry) in middle_fire.iter_mut().enumerate() {
                let target = ScopeTarget::House(HouseId(house as u32));
                *entry = (
                    sim.counter(target, instant_fire).unwrap_or(0),
                    sim.counter(target, charged_fire).unwrap_or(0),
                );
            }
        }
        let movement = sim.movement_work();
        if frame == 1 {
            first_work = movement;
            first_positions = rows
                .iter()
                .map(|row| {
                    (
                        row.ground.first().and_then(|&id| sim.position(id)),
                        row.air.first().and_then(|&id| sim.position(id)),
                    )
                })
                .collect();
        }
        movement_totals.0 += movement.orders_accepted;
        movement_totals.1 += movement.requests;
        movement_totals.2 += movement.search_pops;
        movement_totals.3 += movement.path_cost_checks;
        for (house, row) in rows.iter().enumerate() {
            let wall_end = offset(house, 0, 54).y;
            for (&entity, crossed) in row.ground.iter().zip(&mut ground_crossed[house]) {
                *crossed |= sim
                    .position(entity)
                    .is_some_and(|position| position.cell_floor().y >= wall_end);
            }
        }
        diagnostic_count += sim.movement_diagnostics().len();
        let diagnostic_slots = 8_usize.saturating_sub(diagnostic_samples.len());
        diagnostic_samples.extend(
            sim.movement_diagnostics()
                .iter()
                .take(diagnostic_slots)
                .copied(),
        );
        let work = sim.ability_work();
        candidates += movement.candidate_checks;
        move_pending_peak = move_pending_peak.max(movement.pending);
        scheduled_peak = scheduled_peak.max(work.ready_pending);
        production_pending_peak = production_pending_peak.max(sim.production_work().pending_orders);
        max_lateness = max_lateness.max(work.max_lateness);
        hashes.push(sim.state_hash());
        let start = Instant::now();
        let snapshot = host.snapshot_for(HouseId(0), previous.as_ref());
        snapshot_ns.push(start.elapsed().as_nanos());
        snapshot_entities.push(snapshot.entities.len());
        previous = Some(snapshot);
    }
    let sim = host.sim();
    if !released {
        return Err(io::Error::other("production never became due").into());
    }
    let mut instant_shots = 0;
    let mut charged_shots = 0;
    let mut ground_moved = 0;
    let mut air_moved = 0;
    let mut research_completed = 0;
    let mut casts_completed = 0;
    let mut spent = 0;
    for (house, row) in rows.iter().enumerate() {
        for counter in [
            instant_fire,
            charged_fire,
            research_done,
            cast_done,
            produced,
        ] {
            if sim
                .counter(ScopeTarget::House(HouseId(house as u32)), counter)
                .unwrap_or(0)
                <= 0
            {
                return Err(io::Error::other(format!(
                    "house {house} missing combat/ability evidence for {counter:?}"
                ))
                .into());
            }
        }
        let ground_count = row
            .ground
            .iter()
            .zip(&initial_ground[house])
            .filter(|(id, initial)| sim.position(**id) != **initial)
            .count();
        let air_count = row
            .air
            .iter()
            .zip(&initial_air[house])
            .filter(|(id, initial)| sim.position(**id) != **initial)
            .count();
        let crossed_count = ground_crossed[house]
            .iter()
            .filter(|&&crossed| crossed)
            .count();
        if ground_count == 0 || air_count == 0 || crossed_count == 0 {
            if let Some(path) = failure_hash_output {
                write_hashes(path, &hashes)?;
            }
            let ground_sample = row.ground.first().and_then(|&id| sim.position(id));
            let air_sample = row.air.first().and_then(|&id| sim.position(id));
            println!(
                "movement_failure house={house} ground_moved={ground_count}/{} ground_crossed={crossed_count} air_moved={air_count}/{} target={:?} ground_initial={:?} ground_frame1={:?} ground_final={ground_sample:?} air_initial={:?} air_frame1={:?} air_final={air_sample:?}",
                row.ground.len(),
                row.air.len(),
                offset(house, 15, 60),
                initial_ground[house].first(),
                first_positions[house].0,
                initial_air[house].first(),
                first_positions[house].1,
            );
            println!(
                "movement_failure first_work={first_work:?} accepted_total={} requests_total={} search_pops_total={} path_cost_checks_total={} pending_peak={move_pending_peak} diagnostics_total={diagnostic_count} diagnostics_sample={diagnostic_samples:?} frames={} final_hash={:016x}",
                movement_totals.0,
                movement_totals.1,
                movement_totals.2,
                movement_totals.3,
                hashes.len(),
                hashes.last().copied().unwrap_or(0),
            );
            report_time("step", &mut step_ns);
            report_time("snapshot", &mut snapshot_ns);
            for (phase, values) in &mut phases.samples {
                report_time(&format!("{phase:?}"), values);
            }
            return Err(io::Error::other(format!(
                "house {house} missing ground or air displacement or ground passage"
            ))
            .into());
        }
        ground_moved += ground_count;
        air_moved += air_count;
        let target = ScopeTarget::House(HouseId(house as u32));
        let (middle_instant, middle_charged) = middle_fire[house];
        if middle_instant <= initial_fire[house].0
            || middle_charged <= initial_fire[house].1
            || sim.counter(target, instant_fire).unwrap_or(0) <= middle_instant
            || sim.counter(target, charged_fire).unwrap_or(0) <= middle_charged
        {
            return Err(io::Error::other(format!(
                "house {house} did not sustain both weapon types"
            ))
            .into());
        }
        instant_shots += sim.counter(target, instant_fire).unwrap_or(0) - initial_fire[house].0;
        charged_shots += sim.counter(target, charged_fire).unwrap_or(0) - initial_fire[house].1;
        research_completed += sim.counter(target, research_done).unwrap_or(0);
        casts_completed += sim.counter(target, cast_done).unwrap_or(0);
        let balance = sim.counter(target, funds).unwrap_or(-1);
        if balance != 85 {
            return Err(
                io::Error::other(format!("house {house} unexpected funds {balance}")).into(),
            );
        }
        spent += 100 - balance;
    }
    let final_hp: i64 = rows
        .iter()
        .flat_map(|row| row.instant.iter().chain(&row.charged))
        .map(|&id| sim.health(id).expect("combat unit remains alive").0)
        .sum();
    let products = sim
        .entities()
        .filter(|&id| sim.template(id) == Some(product))
        .count();
    if final_hp >= initial_hp || products != layout.houses {
        return Err(io::Error::other("missing damage or produced entities").into());
    }
    let ground_passage: Vec<_> = ground_crossed
        .iter()
        .map(|row| row.iter().filter(|&&v| v).count())
        .collect();
    println!(
        "movement_work first_work={first_work:?} accepted_total={} requests_total={} search_pops_total={} path_cost_checks_total={} pending_peak={move_pending_peak} ground_crossed_by_house={ground_passage:?} diagnostics_total={diagnostic_count} diagnostics_sample={diagnostic_samples:?}",
        movement_totals.0, movement_totals.1, movement_totals.2, movement_totals.3
    );
    Ok(Outcome {
        hashes,
        step_ns,
        snapshot_ns,
        snapshot_entities,
        phases,
        map_hash,
        rules_hash,
        candidates,
        scheduled_peak,
        production_pending_peak,
        move_pending_peak,
        max_lateness,
        instant_shots,
        charged_shots,
        damage: initial_hp - final_hp,
        ground_moved,
        air_moved,
        research_completed,
        casts_completed,
        products,
        spent,
        production_frame: production_frame.expect("release checked"),
    })
}

fn report_time(name: &str, samples: &mut [u128]) {
    if samples.is_empty() {
        return;
    }
    let sum: u128 = samples.iter().sum();
    samples.sort_unstable();
    let p95 = samples[(samples.len() * 95).div_ceil(100) - 1];
    println!(
        "{name}_mean_ns={} {name}_p95_ns={p95}",
        sum / samples.len() as u128
    );
}

pub(super) fn run(output: &Path, observed: bool) -> Result<(), Box<dyn Error>> {
    let layout = Layout {
        houses: MAX_PLAYERS as usize,
        fighters: 180,
        ground: 130,
        air: 100,
        reserve: 33,
        frames: FRAMES,
    };
    let mut result = battlefield(layout, observed, Some(output))?;
    write_hashes(output, &result.hashes)?;
    println!(
        "profile=mixed-combat-{} frames={} houses={} per_house={} live={} map={:016x} rules={:016x} final_hash={:016x} snapshot_observer=0",
        if observed { "on" } else { "off" },
        layout.frames,
        layout.houses,
        layout.per_house(),
        layout.houses * layout.per_house(),
        result.map_hash,
        result.rules_hash,
        result.hashes[layout.frames - 1]
    );
    println!(
        "movement_candidates={} movement_pending_peak={} ability_scheduled_peak={} production_pending_peak={} ability_work_max_lateness={}",
        result.candidates,
        result.move_pending_peak,
        result.scheduled_peak,
        result.production_pending_peak,
        result.max_lateness
    );
    println!(
        "instant_shots={} charged_shots={} damage={} ground_moved={} air_moved={} research={} casts={} products={} spent={} production_admitted_frame=1 production_completed_frame={}",
        result.instant_shots,
        result.charged_shots,
        result.damage,
        result.ground_moved,
        result.air_moved,
        result.research_completed,
        result.casts_completed,
        result.products,
        result.spent,
        result.production_frame
    );
    if observed {
        println!(
            "weapon_candidates={} weapon_budget_units={} production_ready_attempts={} production_charge_due={} ability_ready_attempts={} ability_charge_due={} production_attempt_max_lateness={} production_oldest_due_lateness={:?} production_charge_max_lateness={} ability_attempt_max_lateness={} ability_oldest_due_lateness={:?}",
            result.phases.weapon_candidates,
            result.phases.weapon_budget_units,
            result.phases.production_due,
            result.phases.production_charge_due,
            result.phases.ability_due,
            result.phases.ability_charge_due,
            result.phases.production_lateness,
            result.phases.production_oldest_due_lateness,
            result.phases.production_charge_lateness,
            result.phases.ability_lateness,
            result.phases.ability_oldest_due_lateness
        );
    }
    report_time("step", &mut result.step_ns);
    report_time("snapshot", &mut result.snapshot_ns);
    println!(
        "snapshot_entities_min={} snapshot_entities_max={}",
        result.snapshot_entities.iter().min().copied().unwrap_or(0),
        result.snapshot_entities.iter().max().copied().unwrap_or(0)
    );
    for (phase, values) in &mut result.phases.samples {
        report_time(&format!("{phase:?}"), values);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn observer_does_not_change_mixed_battle_hashes() {
        let layout = Layout {
            houses: 2,
            fighters: 3,
            ground: 4,
            air: 4,
            reserve: 2,
            frames: 120,
        };
        let plain = battlefield(layout, false, None).unwrap();
        let observed = battlefield(layout, true, None).unwrap();
        assert_eq!(plain.hashes, observed.hashes);
        assert!(plain.phases.samples.is_empty());
        assert!(!observed.phases.samples.is_empty());
        assert!(observed.phases.weapon_candidates > 0);
        assert!(observed.phases.weapon_budget_units > 0);
        assert!(observed.phases.production_due > 0);
        assert!(observed.phases.production_charge_due > 0);
        assert!(observed.phases.ability_due > 0);
        assert!(observed.phases.ability_charge_due > 0);
    }

    #[test]
    fn dense_movers_advance_in_the_same_ini_battlefield() {
        let layout = Layout {
            houses: 2,
            fighters: 3,
            ground: 130,
            air: 100,
            reserve: 33,
            frames: 500,
        };
        let result = battlefield(layout, false, None).unwrap();
        assert!(result.ground_moved >= layout.houses);
        assert!(result.air_moved >= layout.houses);
    }
}
