// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Worker parity across a real automatic-weapon budget and observer visibility.
use super::*;
use engine_map::TerrainCell;
use engine_schema::compile_ini;
use std::{cell::Cell, sync::Arc};

const SHOOTERS: usize = 160;
const VISIBLE: usize = 160;
const CLOAKED: usize = 80;
const FOGGED: usize = 80;

thread_local! { static SIGHT_CALLS: Cell<usize> = const { Cell::new(0) }; }
fn fog_probe(operation: crate::FogOperation, begin: bool) {
    if begin && operation == crate::FogOperation::Sight {
        SIGHT_CALLS.with(|count| count.set(count.get() + 1));
    }
}

#[derive(Default)]
struct Observer {
    stats: crate::FrameStats,
}
impl crate::FrameObserver for Observer {
    fn fog_probe(&self) -> Option<fn(crate::FogOperation, bool)> {
        Some(fog_probe)
    }
    fn transition(&mut self, phase: crate::FramePhase, stats: crate::FrameStats) {
        if phase == crate::FramePhase::End {
            self.stats = stats;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Snapshot {
    hash: u64,
    cursor: Option<u32>,
    diagnostics: Vec<WeaponDiagnostic>,
    candidates: u64,
    work: u64,
    recheck: u64,
    detected_health: Option<(i64, i64)>,
    hidden_health: Option<(i64, i64)>,
}

fn run(
    workers: usize,
    fog: bool,
    trace: bool,
    track: bool,
) -> (Vec<Snapshot>, Vec<(u64, u64, u64)>) {
    let rules = format!(
        "[FogOfWar]\nEnabled={}\nShareAllianceVision=no\n\
[Tag:Hidden]\n[Tag:Detector]\n\
[Entity:Shooter]\nOccupiesCell=no\nAbilities=Fire\n\
[Entity:Sensor]\nOccupiesCell=no\nVision.Radius=4\nTags=Detector\nVisibility.DetectorArea=Detection\n\
[Entity:Visible]\nOccupiesCell=no\nVitality.MaxHP=1000000\n\
[Entity:Cloaked]\nOccupiesCell=no\nVitality.MaxHP=1000000\nTags=Hidden\nVisibility.HiddenTag=Hidden\nVisibility.DetectorTag=Detector\n\
[SearchArea:Detection]\nRadius=1\n[SearchArea:Range]\nRadius=15\n\
[Ability:Fire]\nSearchArea=Range\n\
TriggerMode=Auto\nCooldown=1\nEffects=Eff_DealDamage(Target,1)\n",
        if fog { "yes" } else { "no" }
    );
    let rules = if track {
        rules
            .replace(
                "Abilities=Fire",
                "Abilities=Fire\nAim.TurnRate=8\nAim.ReturnRate=4",
            )
            .replace("Cooldown=1", "Cooldown=5")
    } else {
        rules
    };
    let compiled = compile_ini("targeting-parity.ini", &rules).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..16)
                .flat_map(|x| {
                    (0..4).map(move |y| {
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
    );
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 0,
            alliance: 1,
        },
    ];
    let mut sim = Sim::try_new_on_map(compiled.rules, houses, map).unwrap();
    assert!(sim.set_simulation_workers(workers));
    sim.set_rule_trace_enabled(trace);
    let spawn = |name, house, x| Command::Spawn {
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    };
    let mut commands = Vec::new();
    commands.extend((0..SHOOTERS).map(|_| spawn("Shooter", 0, 1)));
    commands.push(spawn("Sensor", 0, 4));
    commands.push(spawn("Cloaked", 1, 4));
    commands.extend((0..CLOAKED).map(|_| spawn("Cloaked", 1, 2)));
    commands.extend((0..VISIBLE).map(|_| spawn("Visible", 1, 6)));
    commands.extend((0..FOGGED).map(|_| spawn("Visible", 1, 12)));
    let mut observer = Observer::default();
    SIGHT_CALLS.with(|count| count.set(0));
    sim.step_observed(&commands, &mut observer).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    if track {
        assert!(
            sim.entities
                .aim_axes
                .values
                .iter()
                .any(|axis| axis.tracking.is_some())
        );
    }
    let detected = ids[SHOOTERS + 1];
    let hidden = ids[SHOOTERS + 2];
    let fogged = *ids.last().unwrap();
    assert_eq!(sim.visible_to(HouseId(0), detected, &mut 100_000), Ok(true));
    assert_eq!(sim.visible_to(HouseId(0), hidden, &mut 100_000), Ok(false));
    assert_eq!(sim.visible_to(HouseId(0), fogged, &mut 100_000), Ok(!fog));
    assert_eq!(SIGHT_CALLS.with(Cell::get) > 0, fog);
    let sample = |sim: &Sim, stats: crate::FrameStats| Snapshot {
        hash: sim.state_hash(),
        cursor: sim.weapons.cursor,
        diagnostics: sim.weapon_diagnostics().to_vec(),
        candidates: stats.weapon_candidates,
        work: stats.weapon_budget_units,
        recheck: stats.weapon_recheck_units,
        detected_health: sim.health(detected),
        hidden_health: sim.health(hidden),
    };
    let metrics = |stats: crate::FrameStats| {
        (
            stats.weapon_selection_parallel_batches,
            stats.weapon_selection_parallel_shooters,
            stats.weapon_selection_peak_workers,
        )
    };
    let mut output = vec![sample(&sim, observer.stats)];
    let mut worker_metrics = vec![metrics(observer.stats)];
    for tick in 0..6 {
        let force = (tick == 0).then(|| Command::ForceAttack {
            house: HouseId(0),
            entities: ids[..24].to_vec(),
            target: crate::AbilityTarget::Entity(detected),
        });
        sim.step_observed(force.as_slice(), &mut observer).unwrap();
        if tick == 0 {
            let target = sim.registry.get(detected).unwrap();
            assert!(
                ids[..24].iter().all(|id| {
                    sim.registry
                        .get(*id)
                        .and_then(|shooter| sim.force_attack_target(shooter))
                        == Some(ForceTarget::Entity(target))
                }),
                "the mixed workload must retain and evaluate admitted force orders"
            );
        }
        output.push(sample(&sim, observer.stats));
        worker_metrics.push(metrics(observer.stats));
    }
    (output, worker_metrics)
}

#[test]
fn capped_target_scans_roll_over_and_match_across_worker_counts() {
    for fog in [false, true] {
        let (reference, serial_metrics) = run(1, fog, false, false);
        assert!(serial_metrics.iter().all(|&metrics| metrics == (0, 0, 0)));
        for workers in [4, 8] {
            let (parallel, metrics) = run(workers, fog, false, false);
            assert_eq!(parallel, reference, "workers={workers}, fog={fog}");
            assert!(
                metrics.iter().any(|&(batches, shooters, peak)| batches > 0
                    && shooters >= workers as u64
                    && peak == workers as u64),
                "must execute real parallel selection for workers={workers}"
            );
        }
        let (traced, trace_metrics) = run(8, fog, true, false);
        assert_eq!(traced, reference, "trace must retain serial semantics");
        assert!(
            trace_metrics.iter().all(|&metrics| metrics == (0, 0, 0)),
            "tracing uses serial selection"
        );
        for sample in &reference {
            assert_eq!(
                sample.work - sample.recheck,
                PER_FRAME as u64,
                "frame budget must be exhausted"
            );
            assert!(sample.recheck > 0 && sample.recheck <= PER_FRAME as u64);
            assert!(sample.candidates > 0);
            assert_eq!(sample.diagnostics.len(), 2);
            assert_eq!(
                sample.diagnostics[0].kind,
                WeaponDiagnosticKind::FrameBudget
            );
            assert_eq!(
                sample.diagnostics[0].entity.map(|id| id.to_wire() as u32),
                sample.cursor
            );
            assert_eq!(
                sample.diagnostics[1],
                WeaponDiagnostic {
                    entity: None,
                    kind: WeaponDiagnosticKind::FrameBudget
                }
            );
        }
        let first = &reference[0];
        assert_eq!(
            first.detected_health.unwrap().0,
            1_000_000 - i64::from(first.cursor.unwrap()),
            "only the fully admitted prefix fires; the budget-exhausted shooter does not"
        );
        assert!(
            reference
                .windows(2)
                .any(|pair| pair[1].cursor < pair[0].cursor),
            "cursor must wrap"
        );
        assert!(
            reference
                .windows(2)
                .any(|pair| pair[1].cursor > pair[0].cursor),
            "cursor must continue in slot order as well as wrap"
        );
        assert!(reference.last().unwrap().detected_health.unwrap().0 < 1_000_000);
        assert_eq!(
            reference.last().unwrap().hidden_health.unwrap().0,
            1_000_000
        );
    }
}

#[test]
fn cooling_axes_spend_the_same_bounded_selection_work_across_workers() {
    let (reference, _) = run(1, true, false, true);
    assert!(
        reference
            .iter()
            .all(|row| row.work - row.recheck <= PER_FRAME as u64)
    );
    for workers in [4, 8] {
        let (observed, metrics) = run(workers, true, false, true);
        assert_eq!(reference, observed);
        assert!(metrics.iter().any(|&(_, _, peak)| peak == workers as u64));
    }
    assert_eq!(run(8, true, true, true).0, reference);
}
