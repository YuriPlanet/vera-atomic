// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-3 A4: retail speed unit conversion and full-trip arrival timing.
use std::{path::Path, sync::Arc};

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Compilation, RuleKind, RuleSources, compile_layers};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, InitialScene, Position, Sim};

const LEPTON: i64 = 1 << 24;

fn pack_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../engine-client/scenarios/skirmish-pack")
}

fn pack() -> Compilation {
    let path = pack_root().join("rules.ini");
    let sources = RuleSources::read(&path).unwrap();
    compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap()
}

fn speed(compiled: &Compilation, name: &str) -> i64 {
    let symbol = compiled
        .symbols
        .iter()
        .find(|symbol| symbol.kind == RuleKind::Locomotor && symbol.name == name)
        .unwrap_or_else(|| panic!("missing locomotor {name}"));
    compiled.rules.locomotors[symbol.id as usize]
        .speed_per_tick
        .unwrap_or_else(|| panic!("{name} has no speed"))
}

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn center(at: CellCoord) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(at.x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits((i64::from(at.y) << 32) + (1_i64 << 31)),
    }
}

#[test]
fn retail_speed_units_quantize_base_values_to_leptons() {
    let compiled = pack();
    for (name, covered) in [
        ("RhinoTrack", 6),
        ("GrizzlyTrack", 7),
        ("Drive4Turn5", 4),
        ("Drive5Turn5", 5),
        ("Drive6Turn10", 6),
        ("FastWheels", 10),
        ("FlakTrack", 8),
        ("Track", 4),
        ("DestroyerHull", 6),
        ("SeaScorpionHull", 8),
        ("HoverHull", 6),
        ("HoverWheels", 10),
        ("HeavyShipHull", 4),
        ("HaulDrive", 3),
    ] {
        let expected = (covered * 256 / 100).min(255) * LEPTON;
        assert_eq!(speed(&compiled, name), expected, "{name}");
    }
    for (name, covered) in [
        ("Foot", 4),
        ("March5", 5),
        ("March6", 6),
        ("March8", 8),
        ("FieldWalk", 3),
        ("Swim5", 5),
        ("Swim6", 6),
    ] {
        let expected = (covered * 256 / 100).min(255) * LEPTON;
        assert_eq!(speed(&compiled, name), expected, "{name}");
    }
    assert_eq!(speed(&compiled, "RhinoTrack"), 15 * LEPTON);

    let profile = RuleSources::read(&pack_root().join("rules/profiles/ifv.ini")).unwrap();
    let with_crew = compile_layers(
        &RuleSources::read(&pack_root().join("rules.ini"))
            .unwrap()
            .layers()
            .chain(profile.layers())
            .collect::<Vec<_>>(),
    )
    .unwrap();
    assert_eq!(speed(&with_crew, "GuestPace"), 15 * LEPTON);

    // Fixed-wing and jumpjet speeds use their own inputs, not the ordinary
    // ground `Speed` value.
    assert_eq!(speed(&compiled, "StrikeFlight"), 35 * LEPTON);
    assert_eq!(speed(&compiled, "LiftJUMPJET"), 30 * LEPTON);
    assert_eq!(speed(&compiled, "LiftSHAD"), 30 * LEPTON);
    assert_eq!(speed(&compiled, "LiftSCHP"), 30 * LEPTON);
    assert_eq!(speed(&compiled, "LiftZEP"), 5 * LEPTON);
    assert_eq!(speed(&compiled, "LiftDISK"), 16 * LEPTON);
    let pick = |name: &str| {
        let id = compiled
            .symbols
            .iter()
            .find(|symbol| symbol.kind == RuleKind::Locomotor && symbol.name == name)
            .unwrap()
            .id as usize;
        &compiled.rules.locomotors[id]
    };
    let strike = pick("StrikeFlight").vector_motion.as_ref().unwrap();
    assert_eq!(strike.min_speed_per_tick, 7 * LEPTON / 2);
    assert_eq!(strike.thrust, 7 * LEPTON / 2);
    assert_eq!(pick("LiftDISK").turn_speed, 4 * LEPTON);

    // Projectile presets keep their quarter-lepton authoring unit and cap at
    // 255 leptons/frame. Stage speed is already an exact lepton fraction.
    assert_eq!(speed(&compiled, "MotionNASAMPrimary"), 255 * LEPTON);
    assert_eq!(speed(&compiled, "MotionGGISecondary"), 76 * LEPTON);
    assert_eq!(speed(&compiled, "MotionAEGISPrimary"), 255 * LEPTON);
    assert_eq!(speed(&compiled, "MotionV3Primary"), 38 * LEPTON);
    assert_eq!(speed(&compiled, "MotionDREDPrimary"), 46 * LEPTON);
}

fn scenario() -> (Sim, engine_schema::Symbols) {
    let compiled = pack();
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..64)
                .flat_map(|y| (0..64).map(move |x| (cell(x, y), terrain)))
                .collect(),
        )
        .unwrap(),
    );
    let sim = Sim::try_start_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 5,
                alliance: 1,
            },
        ],
        map,
        &InitialScene::default(),
        &[],
    )
    .unwrap();
    (sim, compiled.symbols)
}

fn spawn(sim: &mut Sim, symbols: &engine_schema::Symbols, name: &str, at: CellCoord) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(0),
        position: center(at),
    }])
    .unwrap();
    sim.entities().find(|id| !before.contains(id)).unwrap()
}

#[test]
fn heavy_tank_full_trip_arrival_time_uses_quantized_leptons() {
    let (mut sim, symbols) = scenario();
    let start = cell(1, 2);
    let target = cell(11, 2);
    let unit = spawn(&mut sim, &symbols, "HTNK", start);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![unit],
        target,
        append: false,
    }])
    .unwrap();
    let goal = center(target);
    let mut arrival = None;
    for frame in 1..=300 {
        if arrival.is_none() && sim.position(unit) == Some(goal) {
            arrival = Some(frame);
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(arrival, Some(171), "10 cells at 15 leptons/tick");
    assert_eq!(sim.position(unit), Some(goal));
}
