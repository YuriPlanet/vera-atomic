// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{coord, position};
use engine_map::{StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, MovementDiagnosticKind, Sim};
use std::sync::Arc;

fn terrain(land_type: u8) -> TerrainCell {
    TerrainCell {
        land_type,
        height: 0,
        blocked: false,
        edges: 15,
    }
}

#[test]
fn large_homogeneous_selection_scans_candidates_once_within_budget() {
    let compiled = compile_ini("formation-line.ini", "[Locomotor:Walk]\nMode=Infantry\nSpeed=0.5\n[Entity:Unit]\nLocomotor=Walk\nComponents=Transform,CommandQueue\n").unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let world = Arc::new(
        StaticMap::from_cells((0..=510).map(|x| (coord(x, 0), terrain(0))).collect()).unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world,
    )
    .unwrap();
    let spawns: Vec<_> = (1..=510)
        .map(|x| Command::Spawn {
            template,
            house: HouseId(0),
            position: position(x, 0),
        })
        .collect();
    sim.step(&spawns).unwrap();
    let entities: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities,
        target: coord(0, 0),
        append: false,
    }])
    .unwrap();
    assert_eq!(sim.movement_work().orders_accepted, 1);
    assert!(
        sim.movement_work().candidate_checks < 3_000,
        "{:?}",
        sim.movement_work()
    );
    assert!(!sim.movement_diagnostics().iter().any(|d| matches!(
        d.kind,
        MovementDiagnosticKind::FormationBudget | MovementDiagnosticKind::FormationFull
    )));
}

#[test]
fn flexible_unit_releases_only_water_cell_for_water_only_unit() {
    let ini = "[Locomotor:Both]\nMode=GroundTrack\nSpeed=0.5\nSurfaces=Ground|Water\n\
        [Locomotor:Water]\nMode=GroundTrack\nSpeed=0.5\nSurfaces=Water\n\
        [Entity:Both]\nLocomotor=Both\nComponents=Transform,CommandQueue\n\
        [Entity:Water]\nLocomotor=Water\nComponents=Transform,CommandQueue\n";
    let compiled = compile_ini("formation-surfaces.ini", ini).unwrap();
    let both = compiled.symbols.template("Both").unwrap();
    let water = compiled.symbols.template("Water").unwrap();
    let world = Arc::new(
        StaticMap::from_cells(vec![
            (coord(0, 0), terrain(0)),
            (coord(1, 0), terrain(3)),
            (coord(2, 0), terrain(0)),
        ])
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world,
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: both,
            house: HouseId(0),
            position: position(0, 0),
        },
        Command::Spawn {
            template: water,
            house: HouseId(0),
            position: position(1, 0),
        },
    ])
    .unwrap();
    let entities: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: entities.clone(),
        target: coord(1, 0),
        append: false,
    }])
    .unwrap();
    assert_eq!(sim.movement_work().orders_accepted, 1);
    assert!(!sim.movement_diagnostics().iter().any(|d| matches!(
        d.kind,
        MovementDiagnosticKind::FormationBudget | MovementDiagnosticKind::FormationFull
    )));
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(entities[0]), Some(position(0, 0)));
    assert_eq!(sim.position(entities[1]), Some(position(1, 0)));
    assert!(
        entities
            .iter()
            .all(|&entity| sim.movement_status(entity).unwrap().arrivals == 1)
    );
}

#[test]
fn group_anchor_and_relative_destinations_ignore_selection_order() {
    let compiled = compile_ini(
        "formation-centroid.ini",
        "[Locomotor:Walk]\nMode=Infantry\nSpeed=1\n[Entity:Unit]\nLocomotor=Walk\nComponents=Transform,CommandQueue\n",
    ).unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let world = Arc::new(
        StaticMap::from_cells(
            (0..12)
                .flat_map(|y| (0..12).map(move |x| (coord(x, y), terrain(0))))
                .collect(),
        )
        .unwrap(),
    );
    let mut first = Sim::try_new_on_map(
        compiled.rules.clone(),
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world.clone(),
    )
    .unwrap();
    let mut second = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        world,
    )
    .unwrap();
    let spawns: Vec<_> = [(1, 1), (4, 1), (1, 4)]
        .into_iter()
        .map(|(x, y)| Command::Spawn {
            template,
            house: HouseId(0),
            position: position(x, y),
        })
        .collect();
    first.step(&spawns).unwrap();
    second.step(&spawns).unwrap();
    let units: Vec<_> = first.entities().collect();
    let mut reverse = units.clone();
    reverse.reverse();
    first
        .step(&[Command::Move {
            house: HouseId(0),
            entities: units.clone(),
            target: coord(7, 7),
            append: false,
        }])
        .unwrap();
    second
        .step(&[Command::Move {
            house: HouseId(0),
            entities: reverse,
            target: coord(7, 7),
            append: false,
        }])
        .unwrap();
    for _ in 0..80 {
        first.step(&[]).unwrap();
        second.step(&[]).unwrap();
        assert_eq!(first.state_hash(), second.state_hash());
    }
    assert_eq!(first.position(units[0]), Some(position(7, 7)));
    assert_eq!(first.position(units[1]), Some(position(10, 7)));
    assert_eq!(first.position(units[2]), Some(position(7, 10)));
}
