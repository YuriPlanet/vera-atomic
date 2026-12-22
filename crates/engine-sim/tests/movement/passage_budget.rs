// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    Command, HouseId, HouseSetup, MovementDiagnosticKind, Position, Sim, VisibilityError,
};
use std::sync::Arc;

#[test]
fn visibility_budget_exhaustion_retries_are_bounded_and_later_move_arrives() {
    let ini = "[Tag:Cloaked]\n[Tag:Detector]\n\
[Pathfinding]\nPassageRules=Rule(Any,Cloaked,Enemy,Hidden,Cost(1))\n\
[Locomotor:Track]\nMode=Ground\nSpeedPerTick=1\n\
[Entity:Mover]\nLocomotor=Track\n\
[Entity:Hidden]\nOccupiesCell=no\nTags=Cloaked\nVisibility.HiddenTag=Cloaked\nVisibility.DetectorTag=Detector\n\
[Entity:Sensor]\nOccupiesCell=no\nTags=Detector\nVisibility.DetectorArea=Detection\n\
[SearchArea:Detection]\nRadius=4\n";
    let compiled = compile_ini("passage-budget.ini", ini).unwrap();
    let mover = compiled.symbols.template("Mover").unwrap();
    let hidden = compiled.symbols.template("Hidden").unwrap();
    let sensor = compiled.symbols.template("Sensor").unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        height: 0,
        edges: 15,
        land_type: 0,
        blocked: false,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..5)
                .flat_map(|y| (0..40).map(move |x| (CellCoord { x, y }, terrain)))
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        map,
    )
    .unwrap();
    let spawn = |template, house, x, y| Command::Spawn {
        template,
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
            y: SimFixed::from_bits((i64::from(y) << 32) + (1_i64 << 31)),
        },
    };
    let mut initial: Vec<_> = (0..32).map(|x| spawn(mover, 0, x, 0)).collect();
    initial.push(spawn(mover, 0, 0, 4));
    sim.step(&initial).unwrap();
    let movers: Vec<_> = sim.entities().collect();
    assert_eq!(movers.len(), 33);
    let goal = CellCoord { x: 35, y: 2 };
    let mut commands: Vec<_> = movers[..32]
        .iter()
        .map(|&id| Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target: goal,
            append: false,
        })
        .collect();
    commands.extend((0..11).map(|_| spawn(hidden, 1, goal.x, goal.y)));
    commands.extend((0..5500).map(|_| spawn(sensor, 1, goal.x, goal.y - 1)));
    sim.step(&commands).unwrap();
    assert!(
        movers[..32]
            .iter()
            .all(|&id| !sim.movement_status(id).unwrap().ready),
        "all expensive requests must be accepted before the goal is populated"
    );

    // Verify through the public passage API that this authored population
    // exhausts one path query's real 100,000-unit budget.
    let targets: Vec<_> = sim
        .entities()
        .filter(|&id| sim.template(id) == Some(hidden))
        .collect();
    assert_eq!(targets.len(), 11);
    let mut budget = 100_000;
    assert!(targets.into_iter().any(|target| matches!(
        sim.resolve_path_passage(movers[0], target, &mut budget),
        Err(VisibilityError::BudgetExceeded)
    )));

    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![movers[32]],
        target: CellCoord { x: 3, y: 4 },
        append: false,
    }])
    .unwrap();
    let mut budget_frames = Vec::new();
    let mut later_arrived = false;
    for frame in 0..150 {
        sim.step(&[]).unwrap();
        if sim
            .movement_diagnostics()
            .iter()
            .any(|d| d.entity == Some(movers[0]) && d.kind == MovementDiagnosticKind::SearchBudget)
        {
            budget_frames.push(frame);
        }
        later_arrived |= sim.position(movers[32]).unwrap().cell_floor() == CellCoord { x: 3, y: 4 };
    }
    assert!(
        !budget_frames.is_empty(),
        "the queued goal must exhaust its budget"
    );
    assert!(
        budget_frames.len() <= 8 && budget_frames.last().copied().unwrap() < 100,
        "unbounded retry: {budget_frames:?}"
    );
    assert!(
        movers[..32]
            .iter()
            .all(|&id| sim.movement_status(id).unwrap().ready),
        "failed goal did not terminate"
    );
    assert!(later_arrived, "the later ordinary order was starved");
}
