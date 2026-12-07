// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A shared 32-house battlefield; observer modes differ only in instrumentation.
use super::{FRAMES, MAX_PLAYERS, offset, spawn, write_hashes};
use crate::session::SessionHost;
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::{AbilityId, CounterId, IniLayer, TemplateId, compile_ini, compile_layers};
use engine_sim::{
    Command, EntityId, FrameObserver, FramePhase, FrameStats, HouseId, HouseSetup, MovementWork,
    OperationId, ProductionOrderId, ScopeTarget,
};
use std::{error::Error, io, path::Path, time::Instant};

const HOLD_FRAME: usize = 2;
const RELEASE_FRAME: usize = 100;
const RULES: &str = include_str!("scale_mixed.ini");
const FOG_RULES: &str = include_str!("scale_fog.ini");

mod fog;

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
    path_requests: usize,
    search_batches: usize,
    parallel_batches: usize,
    batch_peak: usize,
    fog_movers_observed: usize,
    fog_reveals_expired: usize,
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
    fog_workers: Option<usize>,
) -> Result<Outcome, Box<dyn Error>> {
    let compiled = if fog_workers.is_some() {
        compile_layers(&[
            IniLayer {
                name: "scale-mixed.ini",
                text: RULES,
            },
            IniLayer {
                name: "scale-fog.ini",
                text: FOG_RULES,
            },
        ])
    } else {
        compile_ini("scale-mixed.ini", RULES)
    }
    .map_err(|errors| io::Error::other(format!("mixed combat rules: {errors:?}")))?;
    if fog_workers.is_some()
        && (!compiled.rules.fog_of_war().enabled
            || compiled
                .rules
                .templates()
                .iter()
                .any(|def| def.vision_radius == 0))
    {
        return Err(
            io::Error::other("fog scale rules require enabled fog and nonzero vision").into(),
        );
    }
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
    if let Some(workers) = fog_workers
        && !host.set_pathfinding_workers(workers)
    {
        return Err(io::Error::other("invalid pathfinding worker count").into());
    }
    let (rules_hash, map_hash) = host.scenario_fingerprints();
    let sim = host.sim();
    if fog_workers.is_some() {
        for entity in sim.entities() {
            let house = sim.owner(entity).expect("live owner").0 as usize;
            let cell = sim.position(entity).expect("live position").cell_floor();
            let probe = fog::probe(house);
            let radius = i64::from(
                host.rules().templates()[sim.template(entity).expect("live template").0 as usize]
                    .vision_radius,
            );
            let dx = i64::from(cell.x) - i64::from(probe.x);
            let dy = i64::from(cell.y) - i64::from(probe.y);
            if dx * dx + dy * dy <= radius * radius {
                return Err(io::Error::other(format!(
                    "fog probe has ordinary vision for house {house}"
                ))
                .into());
            }
        }
    }
    if fog_workers.is_some()
        && (sim.fog_mode().is_none()
            || sim.fog_at(HouseId(0), offset(0, 5, 3)) != Some(engine_sim::FogCell::Visible)
            || !(0..layout.houses).all(|house| {
                sim.fog_at(HouseId(house as u32), fog::probe(house))
                    == Some(engine_sim::FogCell::Visible)
            })
            || sim
                .diagnostics()
                .iter()
                .any(|d| d.kind == engine_sim::DiagnosticKind::FogWorkLimit)
            || sim.fog_at(HouseId(0), offset(0, 31, 63)) != Some(engine_sim::FogCell::Unexplored))
    {
        return Err(
            io::Error::other("fog scale scenario lacks isolated initial visibility").into(),
        );
    }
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
    let mut parallel_batches = 0;
    let mut search_batches = 0;
    let mut batch_peak = 0;
    let mut fog_movers_observed = vec![false; layout.houses];
    let mut fog_reveals_expired = 0;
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
        if fog_workers.is_some() {
            if sim
                .diagnostics()
                .iter()
                .any(|d| d.kind == engine_sim::DiagnosticKind::FogWorkLimit)
            {
                return Err(
                    io::Error::other(format!("fog work exhausted at frame {frame}")).into(),
                );
            }
            if frame == 3 {
                fog_reveals_expired = (0..layout.houses)
                    .filter(|&house| {
                        sim.fog_at(HouseId(house as u32), fog::probe(house))
                            == Some(engine_sim::FogCell::Fog)
                    })
                    .count();
            }
        }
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
        parallel_batches += movement.search_parallel_batches;
        search_batches += movement.search_batches;
        batch_peak = batch_peak.max(movement.search_batch_peak);
        movement_totals.2 += movement.search_pops;
        movement_totals.3 += movement.path_cost_checks;
        for (house, row) in rows.iter().enumerate() {
            let wall_end = offset(house, 0, 54).y;
            for ((&entity, crossed), initial) in row
                .ground
                .iter()
                .zip(&mut ground_crossed[house])
                .zip(&initial_ground[house])
            {
                *crossed |= sim
                    .position(entity)
                    .is_some_and(|position| position.cell_floor().y >= wall_end);
                if fog_workers.is_some()
                    && !fog_movers_observed[house]
                    && let Some(position) = sim.position(entity)
                    && Some(position) != *initial
                    && sim.fog_at(HouseId(house as u32), position.cell_floor())
                        == Some(engine_sim::FogCell::Visible)
                {
                    fog_movers_observed[house] = true;
                }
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
        path_requests: movement_totals.1,
        search_batches,
        parallel_batches,
        batch_peak,
        fog_movers_observed: fog_movers_observed
            .into_iter()
            .filter(|visible| *visible)
            .count(),
        fog_reveals_expired,
    })
}

pub(super) fn run_fog(output: &Path, workers: usize) -> Result<(), Box<dyn Error>> {
    fog::run(output, workers)
}

mod report;
use report::report_time;
pub(super) use report::run;

#[cfg(test)]
mod tests;
