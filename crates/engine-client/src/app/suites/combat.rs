// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
//! Fixed 500-frame scripted combat, shield and timed tile-effect replay.
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_net::{Recorder, Replay, ReplayError};
use engine_schema::{Compilation, Symbols, compile_ini};
use engine_sim::{
    AbilityTarget, Command, Diagnostic, HouseId, HouseSetup, Position, RuleTraceRecord,
    ScopeTarget, Sim,
};
use std::{io, sync::Arc};

const RULES: &str = include_str!("../../../tests/fixtures/combat.ini");
const GOLDEN: &str = include_str!("../../../tests/fixtures/combat-hashes.txt");
const FRAMES: usize = 500;
fn compile() -> io::Result<Compilation> {
    compile_ini("combat.ini", RULES).map_err(|e| io::Error::other(format!("{e:?}")))
}
fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (-2..=5)
                .flat_map(|y| {
                    (-2..=5).map(move |x| {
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
        )
        .expect("valid synthetic map"),
    )
}
fn houses() -> Vec<HouseSetup> {
    vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 1,
            alliance: 1,
        },
    ]
}
fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Observations {
    pub initial_health: i64,
    pub initial_instant_target_health: i64,
    pub weapon_followup_mounted: bool,
    pub flight_target_health_at_launch: i64,
    pub shell_seen_in_flight: bool,
    pub flight_target_health_after_arrival: i64,
    pub shell_cleared_after_arrival: bool,
    pub shooter_confirmed_after_shell_release: bool,
    pub initial_fields: usize,
    pub pulse_fields: usize,
    pub pulse_health: i64,
    pub recovered_shield: i64,
    pub pre_impact_shield: i64,
    pub impact_health: i64,
    pub impact_shield: i64,
    pub final_shield: i64,
    pub protected_health: i64,
    pub expired_fields: bool,
    pub rallied: bool,
}
fn expected() -> Observations {
    Observations {
        initial_health: 250,
        initial_instant_target_health: 75,
        weapon_followup_mounted: true,
        flight_target_health_at_launch: 100,
        shell_seen_in_flight: true,
        flight_target_health_after_arrival: 55,
        shell_cleared_after_arrival: true,
        shooter_confirmed_after_shell_release: true,
        initial_fields: 2,
        pulse_fields: 2,
        pulse_health: 230,
        recovered_shield: 10,
        pre_impact_shield: 20,
        impact_health: 200,
        impact_shield: 0,
        final_shield: 150,
        protected_health: 300,
        expired_fields: true,
        rallied: true,
    }
}
fn other(error: impl std::fmt::Debug) -> io::Error {
    io::Error::other(format!("{error:?}"))
}

fn event_result(symbols: &Symbols, diagnostics: &[Diagnostic]) -> io::Result<()> {
    let Some(diagnostic) = diagnostics.first() else {
        return Ok(());
    };
    let reason = format!("frame {}: {:?}", diagnostic.frame, diagnostic.kind);
    Err(io::Error::other(
        match symbols.event_location(diagnostic.rule) {
            Some(location) => format!(
                "{}:{} [{}]: {reason}",
                location.source, location.line, location.section
            ),
            None => format!("event {:?}: {reason}", diagnostic.rule),
        },
    ))
}

pub fn record() -> io::Result<(Replay, Observations)> {
    let (replay, observations, _) = record_with_trace(false)?;
    Ok((replay, observations))
}

pub fn record_with_trace(
    enabled: bool,
) -> io::Result<(Replay, Observations, Vec<RuleTraceRecord>)> {
    record_combat(enabled, false, None, |_| {})
}

pub fn record_with_workers(workers: Option<usize>) -> io::Result<(Replay, Observations)> {
    let (replay, observations, _) = record_combat(false, false, workers, |_| {})?;
    Ok((replay, observations))
}

fn record_combat(
    trace: bool,
    presentation: bool,
    workers: Option<usize>,
    mut observe: impl FnMut(&Sim),
) -> io::Result<(Replay, Observations, Vec<RuleTraceRecord>)> {
    let compiled = compile()?;
    let rally = compiled
        .symbols
        .ability("RallySignal")
        .expect("rally ability");
    let rally_tag = compiled.symbols.tag("RallyConfirmed").expect("rally tag");
    let rally_selected = compiled
        .symbols
        .tag("RallySelected")
        .expect("rally selection tag");
    let defender = compiled
        .symbols
        .template("Defender")
        .ok_or_else(|| io::Error::other("missing Defender"))?;
    let protected = compiled
        .symbols
        .template("Protected")
        .ok_or_else(|| io::Error::other("missing Protected"))?;
    let shield = compiled
        .symbols
        .counter("Shield")
        .ok_or_else(|| io::Error::other("missing Shield"))?;
    let impact = compiled
        .symbols
        .counter("Impact")
        .ok_or_else(|| io::Error::other("missing Impact"))?;
    let template = |name| {
        compiled
            .symbols
            .template(name)
            .ok_or_else(|| io::Error::other(format!("missing template {name}")))
    };
    let direct = template("InstantTarget")?;
    let flight = template("FlightTarget")?;
    let shell = template("CombatShell")?;
    let shooter = template("CombatShooter")?;
    let confirmation = compiled
        .symbols
        .tag("CombatConfirmed")
        .ok_or_else(|| io::Error::other("missing CombatConfirmed"))?;
    let setup = vec![
        Command::Spawn {
            template: defender,
            house: HouseId(0),
            position: position(0, 0),
        },
        Command::Spawn {
            template: protected,
            house: HouseId(1),
            position: position(3, 0),
        },
        Command::Spawn {
            template: shooter,
            house: HouseId(0),
            position: position(0, 4),
        },
        Command::Spawn {
            template: direct,
            house: HouseId(1),
            position: position(1, 4),
        },
        Command::Spawn {
            template: flight,
            house: HouseId(1),
            position: position(4, 4),
        },
    ];
    let world = map();
    let houses = houses();
    let mut sim = Sim::try_new_on_map(compiled.rules.clone(), houses.clone(), Arc::clone(&world))
        .map_err(other)?;
    super::set_workers(&mut sim, workers);
    sim.set_rule_trace_enabled(trace);
    sim.set_presentation_enabled(presentation);
    let mut trace_records = Vec::new();
    sim.step(&setup).map_err(other)?;
    trace_records.extend_from_slice(sim.rule_trace());
    observe(&sim);
    event_result(&compiled.symbols, sim.diagnostics())?;
    let unit = sim
        .entities()
        .find(|&id| sim.template(id) == Some(defender))
        .ok_or_else(|| io::Error::other("missing defender"))?;
    let immune = sim
        .entities()
        .find(|&id| sim.template(id) == Some(protected))
        .ok_or_else(|| io::Error::other("missing protected"))?;
    let target_health = |sim: &Sim, target| {
        sim.entities()
            .find(|&id| sim.template(id) == Some(target))
            .and_then(|id| sim.health(id))
            .map(|(health, _)| health)
            .ok_or_else(|| io::Error::other(format!("missing combat target {target:?}")))
    };
    let shell_present = |sim: &Sim| sim.entities().any(|id| sim.template(id) == Some(shell));
    let target = ScopeTarget::Entity(unit);
    let hp = |sim: &Sim| {
        sim.health(unit)
            .map(|v| v.0)
            .ok_or_else(|| io::Error::other("defender died"))
    };
    let charge = |sim: &Sim| {
        sim.counter(target, shield)
            .ok_or_else(|| io::Error::other("missing shield state"))
    };
    let mut observed = Observations {
        initial_health: hp(&sim)?,
        initial_instant_target_health: target_health(&sim, direct)?,
        weapon_followup_mounted: sim
            .entities()
            .any(|id| sim.template(id) == Some(shooter) && sim.status_count(id) == Some(1)),
        initial_fields: sim.active_tile_effects(),
        ..Observations::default()
    };
    let mut recorder = Recorder::new(&compiled.rules, world, houses, setup)?;
    for frame in 1..=FRAMES {
        let commands = match frame {
            160 => vec![Command::RequestAbility {
                house: HouseId(0),
                caster: unit.into(),
                ability: rally,
            }],
            165 => {
                let cast = sim
                    .cast_sessions(unit)
                    .into_iter()
                    .next()
                    .ok_or_else(|| io::Error::other("missing rally cast"))?;
                vec![Command::SelectAbilityTarget {
                    stage: cast.stage,
                    attempt: cast.attempt,
                    house: HouseId(0),
                    caster: engine_sim::AbilityCaster::Entity(unit),
                    cast: cast.id,
                    target: AbilityTarget::Cell(CellCoord { x: 0, y: 0 }),
                }]
            }
            200 => vec![Command::AddCounter {
                target,
                counter: impact,
                delta: 1,
            }],
            _ => Vec::new(),
        };
        recorder.step(&mut sim, &commands)?;
        trace_records.extend_from_slice(sim.rule_trace());
        observe(&sim);
        event_result(&compiled.symbols, sim.diagnostics())?;
        match frame {
            1 => {
                observed.flight_target_health_at_launch = target_health(&sim, flight)?;
                observed.shell_seen_in_flight = shell_present(&sim);
            }
            6 => {
                observed.flight_target_health_after_arrival = target_health(&sim, flight)?;
                observed.shell_cleared_after_arrival = !shell_present(&sim);
                observed.shooter_confirmed_after_shell_release = sim.entities().any(|id| {
                    sim.template(id) == Some(shooter)
                        && sim.has_tag(ScopeTarget::Entity(id), confirmation)
                });
            }
            90 => {
                observed.pulse_health = hp(&sim)?;
                observed.pulse_fields = sim.active_tile_effects();
            }
            100 => observed.expired_fields = sim.active_tile_effects() == 0,
            166 => {
                observed.rallied = sim.has_tag(target, rally_tag)
                    && !sim.has_tag(target, rally_selected)
                    && sim.cast_sessions(unit).into_iter().next().is_none()
            }
            180 => observed.recovered_shield = charge(&sim)?,
            195 => observed.pre_impact_shield = charge(&sim)?,
            200 => {
                observed.impact_health = hp(&sim)?;
                observed.impact_shield = charge(&sim)?;
            }
            500 => {
                observed.final_shield = charge(&sim)?;
                observed.protected_health = sim
                    .health(immune)
                    .ok_or_else(|| io::Error::other("protected unit died"))?
                    .0;
            }
            _ => {}
        }
    }
    if observed != expected() {
        return Err(io::Error::other(format!(
            "combat observations do not match the fixture: {observed:?}"
        )));
    }
    Ok((recorder.finish()?, observed, trace_records))
}
pub fn verify(replay: &Replay) -> Result<Vec<u64>, ReplayError> {
    verify_with_workers(replay, None)
}
pub fn verify_with_workers(
    replay: &Replay,
    workers: Option<usize>,
) -> Result<Vec<u64>, ReplayError> {
    let rules = compile().expect("valid combat fixture").rules;
    match workers {
        Some(workers) => replay.verify_on_map_with_workers(rules, map(), workers),
        None => replay.verify_on_map(rules, map()),
    }
}
pub fn matches_golden(hashes: &[u64]) -> bool {
    hashes
        .iter()
        .map(|h| format!("{h:016x}"))
        .eq(GOLDEN.lines().map(str::to_owned))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_budget_diagnostic_to_the_authored_event() {
        let compiled = compile_ini(
            "loop.ini",
            "[Counter:Loop]\nScope=Global\nMin=0\nMax=100\nInitial=0\n\
             [Event:Repeat]\nEvent=OnCounterChanged(Loop)\nGlobal=yes\n\
             Effect=Eff_AddCounter(Global,Loop,1)\n",
        )
        .unwrap();
        let counter = compiled.symbols.counter("Loop").unwrap();
        let mut sim = Sim::new(compiled.rules, 1);
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::Global,
            counter,
            delta: 1,
        }])
        .unwrap();
        assert_eq!(
            event_result(&compiled.symbols, sim.diagnostics())
                .unwrap_err()
                .to_string(),
            "loop.ini:6 [Event:Repeat]: frame 1: DepthLimit"
        );
    }

    #[test]
    fn combat_replay_has_observed_effects_and_first_changed_frame_200() {
        let (replay, observed) = record().unwrap();
        assert_eq!(observed, expected());
        let hashes = verify(&replay).unwrap();
        assert_eq!(hashes.len(), FRAMES);
        if std::env::var("VERA_UPDATE_GOLDEN").as_deref() == Ok("1") {
            let actual: String = hashes.iter().map(|h| format!("{h:016x}\n")).collect();
            std::fs::write(
                concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/tests/fixtures/combat-hashes.txt"
                ),
                actual,
            )
            .unwrap();
        } else {
            assert!(matches_golden(&hashes));
        }
        let mut changed = replay.clone();
        let Command::AddCounter { delta, .. } = &mut changed.frame_commands_mut(199).unwrap()[0]
        else {
            panic!("expected frame 200 impact")
        };
        *delta = 0;
        assert!(matches!(
            verify(&changed),
            Err(ReplayError::Diverged { frame: 200, .. })
        ));
    }

    #[test]
    fn combat_trace_records_inputs_roles_and_commit_without_changing_the_replay() {
        let (plain, _, disabled) = record_with_trace(false).unwrap();
        let (traced, _, enabled) = record_with_trace(true).unwrap();
        assert_eq!(disabled.capacity(), 0);
        let plain = verify(&plain).unwrap();
        let traced = verify(&traced).unwrap();
        assert_eq!(plain.len(), FRAMES);
        assert_eq!(plain, traced);
        assert!(matches_golden(&traced));
        use engine_sim::{CastTraceOutcome, RuleTraceEvent};
        let cast: Vec<_> = enabled
            .iter()
            .filter(|record| {
                matches!(
                    record.event,
                    RuleTraceEvent::Request { .. }
                        | RuleTraceEvent::Select { .. }
                        | RuleTraceEvent::Stage { .. }
                        | RuleTraceEvent::Outcome { .. }
                )
            })
            .collect();
        assert!(matches!(cast[0].event, RuleTraceEvent::Request { .. }));
        assert!(matches!(cast[1].event, RuleTraceEvent::Select { .. }));
        assert!(matches!(
            cast[2].event,
            RuleTraceEvent::Stage { cell: Some(_), .. }
        ));
        assert!(matches!(
            cast[3].event,
            RuleTraceEvent::Outcome {
                outcome: CastTraceOutcome::Committed,
                ..
            }
        ));
        assert!(enabled.iter().any(|record| record.context.bucket.is_some()
            && matches!(
                record.event,
                RuleTraceEvent::DamageStage { absorbed: 1.., .. }
            )));
    }

    #[test]
    fn combat_presentation_events_preserve_the_existing_golden_replay() {
        use engine_sim::PresentationEvent;

        let mut fired = false;
        let mut launched = false;
        let mut arrived = false;
        let mut damaged = false;
        let (replay, observed, _) = record_combat(false, true, None, |sim| {
            assert_eq!(sim.presentation_dropped(), 0);
            for event in sim.presentation_events() {
                match event {
                    PresentationEvent::WeaponFired { .. } => fired = true,
                    PresentationEvent::ProjectileLaunched { .. } => launched = true,
                    PresentationEvent::ProjectileArrived { .. } => arrived = true,
                    PresentationEvent::DamageApplied { .. } => damaged = true,
                    PresentationEvent::EntityDestroyed { .. }
                    | PresentationEvent::EntityTransformed { .. }
                    | PresentationEvent::Emitted { .. }
                    | PresentationEvent::UnitProduced { .. }
                    | PresentationEvent::Distributed { .. }
                    | PresentationEvent::Assisted { .. }
                    | PresentationEvent::Charge { .. }
                    | PresentationEvent::BlueprintPlaced { .. } => {}
                }
            }
        })
        .unwrap();

        assert!(fired && launched && arrived && damaged);
        assert_eq!(observed, expected());
        assert!(matches_golden(&verify(&replay).unwrap()));
    }
}
