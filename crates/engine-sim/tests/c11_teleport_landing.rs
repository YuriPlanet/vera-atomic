// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-4 C11: discrete teleport locomotor crosses closed cells but commits landing atomically.

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, Sim};

const INI: &str = r#"
[Locomotor:Walk]
Mode=Ground
SpeedPerTick=0.5
[Locomotor:Warp]
Mode=Teleport
[Entity:Warp]
Locomotor=Warp
Vision.Radius=4
Vitality.MaxHP=100
[Entity:Walker]
Locomotor=Walk
Vision.Radius=4
Vitality.MaxHP=100
[Entity:Blocker]
Vitality.MaxHP=100
"#;

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..6)
                .flat_map(|y| {
                    (0..12).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: x == 5,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}

fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn spawn(
    sim: &mut Sim,
    template: engine_schema::TemplateId,
    house: u32,
    at: (i32, i32),
) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(house),
        position: pos(at.0, at.1),
    }])
    .unwrap();
    sim.entities().find(|id| !before.contains(id)).unwrap()
}

#[test]
fn teleport_crosses_closed_wall_but_rejects_occupied_landing_atomically() {
    let compiled = compile_ini("c11.ini", INI).unwrap();
    let s = compiled.symbols;
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ],
        map(),
    )
    .unwrap();
    sim.set_presentation_enabled(true);
    let warp = spawn(&mut sim, s.template("Warp").unwrap(), 0, (1, 1));
    let walker = spawn(&mut sim, s.template("Walker").unwrap(), 0, (1, 2));
    let blocker = spawn(&mut sim, s.template("Blocker").unwrap(), 1, (9, 1));
    let start = sim.position(warp).unwrap();
    sim.step(&[
        Command::Move {
            house: HouseId(0),
            entities: vec![warp],
            target: CellCoord { x: 9, y: 1 },
            append: false,
        },
        Command::Move {
            house: HouseId(0),
            entities: vec![walker],
            target: CellCoord { x: 9, y: 2 },
            append: false,
        },
    ])
    .unwrap();
    for _ in 0..30 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.position(warp),
        Some(start),
        "occupied landing rejects full teleport"
    );
    assert_ne!(
        sim.position(walker).unwrap().cell_floor(),
        CellCoord { x: 9, y: 2 },
        "walker cannot cross wall"
    );

    sim.step(&[Command::Despawn { entity: blocker }]).unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![warp],
        target: CellCoord { x: 9, y: 1 },
        append: false,
    }])
    .unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.position(warp).unwrap().cell_floor(),
        CellCoord { x: 9, y: 1 },
        "cleared landing commits in one frame"
    );
    assert!(
        sim.teleport_seq(warp).unwrap_or(0) >= 1,
        "successful landing advances teleport sequence"
    );

    let other = spawn(&mut sim, s.template("Warp").unwrap(), 0, (2, 3));
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![other],
        target: CellCoord { x: 9, y: 1 },
        append: false,
    }])
    .unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    let other_cell = sim.position(other).unwrap().cell_floor();
    assert_ne!(
        other_cell,
        CellCoord { x: 9, y: 1 },
        "second claimant cannot land on occupied cell"
    );
    assert_eq!(
        sim.position(warp).unwrap().cell_floor(),
        CellCoord { x: 9, y: 1 },
        "occupant is not displaced"
    );
}
