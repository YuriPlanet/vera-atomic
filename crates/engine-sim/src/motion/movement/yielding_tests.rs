// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn occupied_diagonal_sides_never_count_as_a_near_goal_arrival() {
    let compiled = engine_schema::compile_ini(
        "diagonal-goal.ini",
        "[Pathfinding]\nCornerMode=Strict\n[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\n\
[Entity:Mover]\nLocomotor=Track\nComponents=Transform,CommandQueue\n\
[Entity:Wall]\nComponents=Transform\n",
    )
    .unwrap();
    let ground = engine_map::TerrainCell {
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = std::sync::Arc::new(
        StaticMap::from_cells(
            (0..3)
                .flat_map(|y| (0..3).map(move |x| (CellCoord { x, y }, ground)))
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let spawn = |template, x, y| Command::Spawn {
        template,
        house: HouseId(0),
        position: Position::at_cell_center(CellCoord { x, y }),
    };
    let mover = compiled.symbols.template("Mover").unwrap();
    let wall = compiled.symbols.template("Wall").unwrap();
    sim.step(&[spawn(mover, 0, 0)]).unwrap();
    let actor = sim.entities().next().unwrap();
    let target = CellCoord { x: 1, y: 1 };
    sim.step(&[
        Command::Move {
            house: HouseId(0),
            entities: vec![actor],
            target,
            append: false,
        },
        spawn(mover, 1, 1),
        spawn(wall, 1, 0),
        spawn(wall, 0, 1),
    ])
    .unwrap();
    let handle = sim.registry.get(actor).unwrap();
    let unit = sim.movement.units.get_mut(handle.slot).unwrap();
    if let Some(request) = unit.request.take() {
        sim.movement.requests.remove(&request);
    }
    assert!(!sim.should_settle_near_goal(handle));
    assert_eq!(
        sim.position(actor).unwrap().cell_floor(),
        CellCoord { x: 0, y: 0 }
    );
    assert_eq!(sim.movement_status(actor).unwrap().arrivals, 0);
}
