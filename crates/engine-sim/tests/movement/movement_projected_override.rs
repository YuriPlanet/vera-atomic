// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn center(x: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits(1 << 31),
    }
}

#[test]
fn profile_change_discards_old_projection_and_reaches_authored_water_goal() {
    verify_profile_change(false, false);
}

#[test]
fn teleport_override_discards_projection_without_duplicating_entity() {
    verify_profile_change(true, false);
}

#[test]
fn in_transit_patrol_keeps_reserved_step_then_reaches_original_goal() {
    verify_profile_change(false, true);
}

fn verify_profile_change(teleport: bool, patrol: bool) {
    let ini = "[Pathfinding]\nUnreachableGoal=Project\n\
[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Locomotor:Land]\nMode=Ground\nSpeed=0.25\n\
[Locomotor:Amphibious]\nMode=Ground\nSpeed=0.25\nSurfaces=Ground|Water\n\
[Status:Amphibious]\nOverrideLocomotor=Amphibious\n\
[Event:Switch]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_ApplyStatus(Self,Amphibious)\n\
[Entity:Unit]\nComponents=Transform,CommandQueue,Counters,EcaHost\nLocomotor=Land\nCounters=Switch\nEvents=Switch\n";
    let ini = if teleport {
        ini.replace(
            "[Locomotor:Amphibious]\nMode=Ground\nSpeed=0.25\nSurfaces=Ground|Water",
            "[Locomotor:Amphibious]\nMode=Teleport\nSpeed=0.25\nSurfaces=Ground",
        )
    } else {
        ini.to_owned()
    };
    let compiled = compile_ini("projection-override.ini", &ini).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let switch = compiled.symbols.counter("Switch").unwrap();
    let cells = (0..6)
        .map(|x| {
            (
                CellCoord { x, y: 0 },
                TerrainCell {
                    land_type: if (2..=3).contains(&x) { 3 } else { 0 },
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            )
        })
        .collect();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: unit,
        house: HouseId(0),
        position: center(0),
    }])
    .unwrap();
    let entity = sim.entities().next().unwrap();
    let order = if patrol {
        Command::Patrol {
            house: HouseId(0),
            entities: vec![entity],
            points: vec![CellCoord { x: 5, y: 0 }, CellCoord { x: 0, y: 0 }],
            append: false,
        }
    } else {
        Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target: CellCoord { x: 5, y: 0 },
            append: false,
        }
    };
    sim.step(&[order]).unwrap();
    assert!(sim.position(entity).unwrap().x > center(0).x);
    assert!(sim.position(entity).unwrap().x < center(1).x);
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(entity),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    let mut reached = false;
    for _ in 0..80 {
        sim.step(&[]).unwrap();
        if sim.position(entity) == Some(center(5)) {
            reached = true;
            break;
        }
    }
    assert!(reached);
    assert_eq!(sim.movement_status(entity).unwrap().ready, !patrol);
    assert_eq!(sim.entities().count(), 1);
}
