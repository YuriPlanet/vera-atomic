// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{coord, position};
use engine_map::{StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, ScopeTarget, Sim};
use std::sync::Arc;

fn world(speed: &str) -> (Sim, engine_schema::Symbols) {
    let input = format!(
        "[Pathfinding]\nCornerMode=Strict\n[Counter:Entries]\nScope=Entity\nMin=0\nMax=20\nInitial=0\n\
[Locomotor:T]\nMode=GroundTrack\nSpeed={speed}\n\
[Entity:Tank]\nLocomotor=T\nComponents=Transform,CommandQueue,Counters\nCounters=Entries\nEvents=Entry\n\
[Entity:Block]\nComponents=Transform\n\
[Event:Entry]\nEvent=OnCellEntered\nEffect=Eff_AddCounter(Self,Entries,1)\n"
    );
    let compiled = compile_ini("corner-precision.ini", &input).unwrap();
    let terrain = TerrainCell {
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let cells = (0..2)
        .flat_map(|y| (0..2).map(move |x| (coord(x, y), terrain)))
        .collect();
    let sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    (sim, compiled.symbols)
}

fn spawn(symbols: &engine_schema::Symbols, name: &str, x: i32, y: i32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(0),
        position: position(x, y),
    }
}

#[test]
fn patrol_mixed_sign_corner_keeps_the_actual_occupied_cell() {
    for (from, to, side) in [
        (coord(0, 1), coord(1, 0), coord(1, 1)),
        (coord(1, 0), coord(0, 1), coord(1, 1)),
    ] {
        let (mut sim, symbols) = world("0.7071067812");
        sim.step(&[spawn(&symbols, "Tank", from.x, from.y)])
            .unwrap();
        let actor = sim.entities().next().unwrap();
        sim.step(&[Command::Patrol {
            house: HouseId(0),
            entities: vec![actor],
            points: vec![to, from],
            append: false,
        }])
        .unwrap();
        assert_eq!(sim.position(actor).unwrap().cell_floor(), from);
        assert_eq!(
            sim.counter(
                ScopeTarget::Entity(actor),
                symbols.counter("Entries").unwrap()
            ),
            Some(0)
        );
        sim.step(&[spawn(&symbols, "Block", side.x, side.y)])
            .unwrap();
        let block = sim.entities().find(|&e| e != actor).unwrap();
        assert_ne!(
            sim.position(actor).unwrap().cell_floor(),
            sim.position(block).unwrap().cell_floor()
        );
    }
}

#[test]
fn direct_move_rechecks_both_sides_at_a_two_frame_rounded_corner() {
    let (mut sim, symbols) = world("0.3535533906");
    sim.step(&[spawn(&symbols, "Tank", 0, 1)]).unwrap();
    let actor = sim.entities().next().unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![actor],
        target: coord(1, 0),
        append: false,
    }])
    .unwrap();
    sim.step(&[spawn(&symbols, "Block", 0, 0)]).unwrap();
    assert_eq!(sim.position(actor).unwrap().cell_floor(), coord(0, 1));
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(actor),
            symbols.counter("Entries").unwrap()
        ),
        Some(0)
    );
    sim.step(&[]).unwrap();
    assert_eq!(sim.position(actor).unwrap().cell_floor(), coord(0, 1));
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(actor),
            symbols.counter("Entries").unwrap()
        ),
        Some(0)
    );
}

#[test]
fn one_raw_unit_cannot_escape_diagonal_ownership_but_axis_motion_advances() {
    let input = "[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Locomotor:Fast]\nMode=GroundTrack\nSpeed=0.7071067812\n\
[Locomotor:Slow]\nMode=GroundTrack\nSpeed=0.0000000003\n\
[Status:Slow]\nOverrideLocomotor=Slow\n\
[Event:Switch]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_ApplyStatus(Self,Slow)\n\
[Entity:Tank]\nLocomotor=Fast\nComponents=Transform,CommandQueue,Counters\nCounters=Switch\nEvents=Switch\n\
[Entity:Block]\nComponents=Transform\n";
    let compiled = compile_ini("one-raw-corner.ini", input).unwrap();
    let terrain = TerrainCell {
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let cells = (0..2)
        .flat_map(|y| (0..2).map(move |x| (coord(x, y), terrain)))
        .collect();
    let world = Arc::new(StaticMap::from_cells(cells).unwrap());
    let mut sim = Sim::try_new_on_map(
        compiled.rules.clone(),
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world.clone(),
    )
    .unwrap();
    sim.step(&[spawn(&compiled.symbols, "Tank", 0, 1)]).unwrap();
    let actor = sim.entities().next().unwrap();
    sim.step(&[Command::Patrol {
        house: HouseId(0),
        entities: vec![actor],
        points: vec![coord(1, 0), coord(0, 1)],
        append: false,
    }])
    .unwrap();
    let before = sim.position(actor).unwrap();
    assert_eq!(before.x.to_bits(), (1_i64 << 32) - 1);
    assert_eq!(before.y.to_bits(), 1_i64 << 32);
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(actor),
        counter: compiled.symbols.counter("Switch").unwrap(),
        delta: 1,
    }])
    .unwrap();
    assert_eq!(sim.position(actor), Some(before));
    sim.step(&[spawn(&compiled.symbols, "Block", 1, 1)])
        .unwrap();
    assert_eq!(sim.position(actor), Some(before));

    let mut axis = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world,
    )
    .unwrap();
    axis.step(&[spawn(&compiled.symbols, "Tank", 0, 0)])
        .unwrap();
    let actor = axis.entities().next().unwrap();
    axis.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(actor),
        counter: compiled.symbols.counter("Switch").unwrap(),
        delta: 1,
    }])
    .unwrap();
    axis.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![actor],
        target: coord(1, 0),
        append: false,
    }])
    .unwrap();
    assert_eq!(
        axis.position(actor).unwrap().x.to_bits(),
        position(0, 0).x.to_bits() + 1
    );
}
