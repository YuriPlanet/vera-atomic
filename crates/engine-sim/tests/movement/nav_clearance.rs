// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Runtime acceptance: INI-defined locomotors and water-channel fixture.
use super::pathfinding_parity::fixture;

use engine_map::{CellCoord, StaticMap};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

const RULES: &str = "[Locomotor:Narrow]\nMode=Ground\nSpeedPerTick=0.5\nSurfaces=Water\nNavClearance=1\n\
[Locomotor:Wide]\nMode=Ground\nSpeedPerTick=0.5\nSurfaces=Water\nNavClearance=2\n\
[Entity:Narrow]\nLocomotor=Narrow\n[Entity:Wide]\nLocomotor=Wide\n";
const MAP: &str = "[Case]\nName=clearance\nInput=WireMove\nSeed=5062274\nReferenceTickMs=66\nWidth=14\nHeight=11\nFrames=300\n\
Terrain=Water,0,0,2,0,2|Water,0,0,3,0,13|Water,0,0,4,0,2|Water,0,0,5,0,2|Water,0,0,6,0,13|Water,0,0,7,0,13|Water,0,0,8,0,2|Water,0,0,2,10,13|Water,0,0,4,10,13|Water,0,0,5,10,13|Water,0,0,8,10,13\nBuildings=\nWalls=\n";
fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn pos(c: CellCoord) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(c.x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(c.y) << 32) + (1 << 31)),
    }
}
fn start(map: StaticMap, kind: &str, at: CellCoord) -> (Sim, EntityId) {
    let compiled = compile_ini("clearance.ini", RULES).unwrap();
    let template = compiled.symbols.template(kind).unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: pos(at),
    }])
    .unwrap();
    let id = sim.entities().next().unwrap();
    (sim, id)
}
fn run(sim: &mut Sim, id: EntityId, target: CellCoord) -> Vec<CellCoord> {
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target,
        append: false,
    }])
    .unwrap();
    let mut seen = Vec::new();
    for _ in 0..300 {
        seen.push(sim.position(id).unwrap().cell_floor());
        if sim.movement_status(id).unwrap().ready {
            break;
        }
        sim.step(&[]).unwrap();
    }
    seen
}

#[test]
fn narrow_uses_short_channel_and_wide_arrives_via_wide_channel() {
    let map = fixture::Fixture::parse(MAP).map;
    for (kind, wide) in [("Narrow", false), ("Wide", true)] {
        let (mut sim, id) = start(map.clone(), kind, cell(1, 3));
        let seen = run(&mut sim, id, cell(11, 3));
        assert_eq!(seen.last(), Some(&cell(11, 3)), "{kind}: {seen:?}");
        assert_eq!(
            seen.iter().any(|c| c.x >= 3 && c.x <= 9 && c.y == 6),
            wide,
            "{kind}: {seen:?}"
        );
    }
}

#[test]
fn wide_vessel_cannot_cross_single_cell_channel() {
    let narrow_map = MAP
        .replace(
            "|Water,0,0,6,0,13|Water,0,0,7,0,13",
            "|Water,0,0,6,0,2|Water,0,0,7,0,2|Water,0,0,6,10,13|Water,0,0,7,10,13",
        )
        .replace(
            "Water,0,0,3,0,13",
            "Water,0,0,3,0,6|Water,0,0,3,10,13|Water,0,0,4,6,9",
        );
    let map = fixture::Fixture::parse(&narrow_map).map;
    let (mut sim, id) = start(map, "Wide", cell(1, 3));
    let seen = run(&mut sim, id, cell(11, 3));
    assert!(seen.iter().all(|c| c.x < 3), "{seen:?}");
    sim.step(&[Command::Despawn { entity: id }]).unwrap();
    let narrow = compile_ini("clearance.ini", RULES)
        .unwrap()
        .symbols
        .template("Narrow")
        .unwrap();
    sim.step(&[Command::Spawn {
        template: narrow,
        house: HouseId(0),
        position: pos(cell(1, 3)),
    }])
    .unwrap();
    let narrow_id = sim.entities().next().unwrap();
    let seen = run(&mut sim, narrow_id, cell(11, 3));
    assert_eq!(seen.last(), Some(&cell(11, 3)), "{seen:?}");
    assert!(
        seen.iter().any(|c| c.x >= 6 && c.x <= 9 && c.y == 4),
        "{seen:?}"
    );
}
