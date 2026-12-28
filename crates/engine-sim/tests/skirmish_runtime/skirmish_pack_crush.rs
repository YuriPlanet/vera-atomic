// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Exercise the actual shipped skirmish pack through the public INI and sim APIs.
use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Compilation, EventId, EventKind, RuleKind, RuleSources, compile_layers};
use engine_sim::{
    Command, EntityId, HouseId, HouseSetup, Position, RuleTraceEvent, ScopeTarget, Sim,
    TraceRuleOutcome,
};

fn pack() -> Compilation {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../engine-client/scenarios/skirmish-pack/rules.ini");
    let sources = RuleSources::read(&path).unwrap();
    compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap()
}

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn center(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1_i64 << 31)),
    }
}

fn encounter(
    compiled: &Compilation,
    crusher: &str,
    victim_house: HouseId,
    turning: bool,
) -> (Sim, EntityId, EntityId) {
    let map = StaticMap::from_cells(
        (0..5)
            .flat_map(|y| {
                (0..9).map(move |x| {
                    (
                        cell(x, y),
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: if turning {
                                y != 2 && (x, y) != (3, 1)
                            } else {
                                y != 2 || x > 4
                            },
                            // The side pocket has only a north/south entrance.
                            edges: if turning && (x, y) == (3, 1) { 10 } else { 15 },
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules.clone(),
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
            HouseSetup {
                side: 0,
                alliance: 0,
            },
        ],
        Arc::new(map),
    )
    .unwrap();
    sim.set_rule_trace_enabled(true);
    sim.step(&[Command::Spawn {
        template: compiled.symbols.template(crusher).unwrap(),
        house: HouseId(0),
        position: if turning { center(4, 2) } else { center(1, 2) },
    }])
    .unwrap();
    let vehicle = sim.entities().next().unwrap();
    if turning {
        sim.step(&[Command::Spawn {
            template: compiled.symbols.template("E1").unwrap(),
            house: victim_house,
            position: center(3, 2),
        }])
        .unwrap();
    }
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![vehicle],
        target: if turning { cell(0, 2) } else { cell(4, 2) },
        append: false,
    }])
    .unwrap();
    if !turning {
        // A previously clear route becomes occupied while the vehicle approaches.
        sim.step(&[Command::Spawn {
            template: compiled.symbols.template("E1").unwrap(),
            house: victim_house,
            position: center(4, 2),
        }])
        .unwrap();
    }
    let infantry = sim.entities().find(|&entity| entity != vehicle).unwrap();
    (sim, vehicle, infantry)
}

#[test]
fn sample_pack_tanks_prescatter_and_crush_only_enemies() {
    let compiled = pack();
    let crush = EventId(
        compiled
            .symbols
            .iter()
            .find(|symbol| symbol.kind == RuleKind::Event && symbol.name == "Combat_CrushInfantry")
            .expect("the pack defines the crush event")
            .id,
    );
    let (mut sim, vehicle, infantry) = encounter(&compiled, "AMCV", HouseId(1), true);
    let start = sim.position(infantry).unwrap();
    let mut scattered = false;
    for _ in 0..100 {
        sim.step(&[]).unwrap();
        let Some(position) = sim.position(infantry) else {
            panic!(
                "infantry was removed before scattering at frame {}",
                sim.frame()
            );
        };
        if position != start {
            let vehicle_cell = sim.position(vehicle).unwrap().cell_floor();
            assert_eq!(vehicle_cell, cell(4, 2), "pre-contact cell");
            assert_ne!(position.y.to_bits(), start.y.to_bits(), "lateral movement");
            scattered = true;
            break;
        }
    }
    assert!(scattered, "no enemy prescatter");

    for crusher in ["AMCV", "HTNK", "MTNK"] {
        let (mut sim, vehicle, infantry) = encounter(&compiled, crusher, HouseId(1), false);
        let mut crushed_at_contact = false;
        for _ in 0..150 {
            sim.step(&[]).unwrap();
            if !sim.is_alive(infantry) {
                let distance = (sim.position(vehicle).unwrap().cell_floor().x - 4).abs();
                let trace = sim.rule_trace();
                let bucket = trace.iter().find(|record| {
                    record.context.subject == Some(ScopeTarget::Entity(vehicle))
                        && record.context.source == Some(vehicle)
                        && record.context.target == Some(infantry)
                        && matches!(
                            record.event,
                            RuleTraceEvent::Bucket {
                                trigger: Some(EventKind::Contact),
                                ..
                            }
                        )
                });
                crushed_at_contact = distance <= 1
                    && bucket.is_some_and(|bucket| {
                        trace.iter().any(|record| {
                            record.context.bucket == bucket.context.bucket
                                && record.context.subject == Some(ScopeTarget::Entity(vehicle))
                                && record.context.target == Some(infantry)
                                && matches!(
                                    record.event,
                                    RuleTraceEvent::Rule {
                                        rule,
                                        outcome: TraceRuleOutcome::Matched,
                                        ..
                                    } if rule == crush
                                )
                        })
                    });
                assert_eq!(sim.rule_trace_dropped(), 0);
                break;
            }
        }
        assert!(
            crushed_at_contact,
            "{crusher}: blocked enemy was not crushed at contact; vehicle={:?} infantry={:?} motion={:?} diagnostics={:?}",
            sim.position(vehicle),
            sim.position(infantry),
            sim.movement_status(vehicle),
            sim.movement_diagnostics()
        );

        for house in [HouseId(0), HouseId(2)] {
            let (mut sim, _, infantry) = encounter(&compiled, crusher, house, false);
            for _ in 0..150 {
                sim.step(&[]).unwrap();
                assert!(
                    sim.is_alive(infantry),
                    "{crusher}: allied infantry was crushed"
                );
            }
        }
    }
}
