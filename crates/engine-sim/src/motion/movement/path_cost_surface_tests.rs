// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::search::SearchWorkspace;
use engine_map::{SurfaceId, SurfaceNode, TerrainCell};
use std::sync::Arc;

fn node(surface: u16, x: i32, y: i32) -> SurfaceNode {
    SurfaceNode {
        surface: SurfaceId(surface),
        cell: CellCoord { x, y },
    }
}

fn setup() -> (Sim, Vec<engine_schema::TemplateId>) {
    let ini = "[Pathfinding]\nOrthogonalStepCost=10\nDiagonalStepCost=14\nCornerMode=Strict\nEnemyOccupiedCost=20\nCrushableCost=60\nBlockedNeighborPenalty=0\n\
[SurfaceSpan:Deck]\nSurfaceId=7\nFrom=0,0\nTo=2,2\nHeight=2\nLandType=Clear\n\
[Tag:Crush]\n[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\nCrushTags=Crush\n\
[Entity:Mover]\nLocomotor=Track\nComponents=Transform,CommandQueue,EcaHost\nEvents=Touch\n\
[Status:Frozen]\nModifiers=MoveSpeed(0)\n[Event:Freeze]\nEvent=OnSpawn\nEffect=Eff_ApplyStatus(Self,Frozen)\n[Entity:Frozen]\nLocomotor=Track\nComponents=Transform,CommandQueue,EcaHost\nEvents=Freeze\n[Entity:Mobile]\nLocomotor=Track\n[Entity:Crushable]\nTags=Crush\n[Entity:Wall]\n\
[Event:Touch]\nEvent=OnContact\nEffect=Eff_DestroyEntity(Target)\n";
    let compiled = engine_schema::compile_ini("surface-cost.ini", ini).unwrap();
    let templates = ["Mover", "Mobile", "Crushable", "Wall", "Frozen"]
        .map(|name| compiled.symbols.template(name).unwrap())
        .to_vec();
    let terrain = TerrainCell {
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..3)
                .flat_map(|y| (0..3).map(move |x| (CellCoord { x, y }, terrain)))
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
    (
        Sim::try_new_on_map(compiled.rules, houses, map).unwrap(),
        templates,
    )
}

fn spawn(template: engine_schema::TemplateId, house: u32, at: SurfaceNode) -> Command {
    Command::SpawnOnSurface {
        template,
        house: HouseId(house),
        position: Position::at_cell_center(at.cell),
        surface_id: at.surface.0,
    }
}

#[test]
fn node_cost_isolated_by_surface_and_preserves_enemy_cost() {
    let (mut sim, types) = setup();
    sim.step(&[
        spawn(types[0], 0, node(7, 0, 0)),
        spawn(types[1], 1, node(0, 1, 0)),
    ])
    .unwrap();
    let mover = sim.registry.get(sim.entities().next().unwrap()).unwrap();
    let locomotor =
        &sim.rules.locomotors[sim.effective_ground_locomotor(mover).unwrap().unwrap().0 as usize];
    let profile = SearchProfile {
        surfaces: locomotor.surfaces.0,
        corner_mode: sim.rules.pathfinding.corner_mode,
        speed_by_land: &locomotor.speed_by_land,
        nav_clearance: locomotor.nav_clearance,
    };
    let context = PathCostContext {
        mover,
        excluded: &[],
        profile: &profile,
        nonexclusive: false,
        urgency: 0,
        access: sim.ground_access(mover),
    };
    assert_eq!(
        sim.path_cell_cost_node(&context, node(7, 1, 0), &mut 1000, &mut 0),
        Ok(Some((0, 0)))
    );
    assert_eq!(
        sim.path_cell_cost_node(&context, node(0, 1, 0), &mut 1000, &mut 0),
        Ok(Some((200, 0)))
    );
    sim.step(&[spawn(types[1], 1, node(7, 1, 0))]).unwrap();
    let locomotor =
        &sim.rules.locomotors[sim.effective_ground_locomotor(mover).unwrap().unwrap().0 as usize];
    let profile = SearchProfile {
        surfaces: locomotor.surfaces.0,
        corner_mode: sim.rules.pathfinding.corner_mode,
        speed_by_land: &locomotor.speed_by_land,
        nav_clearance: locomotor.nav_clearance,
    };
    let context = PathCostContext {
        mover,
        excluded: &[],
        profile: &profile,
        nonexclusive: false,
        urgency: 0,
        access: sim.ground_access(mover),
    };
    assert_eq!(
        sim.path_cell_cost_node(&context, node(7, 1, 0), &mut 1000, &mut 0),
        Ok(Some((200, 0)))
    );
}

#[test]
fn strict_surface_side_does_not_pass_through_crushable_contact() {
    let (mut sim, types) = setup();
    sim.step(&[
        spawn(types[0], 0, node(7, 0, 0)),
        spawn(types[2], 1, node(7, 1, 0)),
        spawn(types[3], 0, node(7, 0, 1)),
    ])
    .unwrap();
    let mover = sim.registry.get(sim.entities().next().unwrap()).unwrap();
    let target = node(7, 1, 1);
    let job = super::super::path_search::PathJob {
        entity: mover,
        house: HouseId(0),
        start: node(7, 0, 0).cell,
        requested: target.cell,
        target: target.cell,
        old_claim: None,
        locomotor: 0,
        nonexclusive: false,
        urgency: 0,
        direct: false,
        dynamic_unreachable: false,
        projected: Ok(target.cell),
        remaining: 10000,
        probe: None,
        diagnose_static: false,
        surface: Some((node(7, 0, 0), target, None)),
    };
    let task = super::super::path_search::PathTask {
        job,
        corridor: None,
        weighted_graph: None,
    };
    let result =
        super::super::path_search::solve(&sim, &task, &mut SearchWorkspace::default(), None);
    assert!(result.result.is_ok());
    assert_eq!(result.route.front_step().unwrap().node, node(7, 1, 0));
}

#[test]
fn surface_failure_diagnosis_distinguishes_congestion_from_static_disconnect() {
    let (mut sim, types) = setup();
    sim.step(&[
        spawn(types[0], 0, node(7, 0, 1)),
        spawn(types[4], 0, node(7, 1, 0)),
        spawn(types[4], 0, node(7, 1, 1)),
        spawn(types[4], 0, node(7, 1, 2)),
    ])
    .unwrap();
    let mover = sim.registry.get(sim.entities().next().unwrap()).unwrap();
    let target = node(7, 2, 1);
    let mut job = super::super::path_search::PathJob {
        entity: mover,
        house: HouseId(0),
        start: node(7, 0, 1).cell,
        requested: target.cell,
        target: target.cell,
        old_claim: None,
        locomotor: 0,
        nonexclusive: false,
        urgency: 0,
        direct: false,
        dynamic_unreachable: false,
        projected: Ok(target.cell),
        remaining: 10000,
        probe: None,
        diagnose_static: true,
        surface: Some((node(7, 0, 1), target, None)),
    };
    let solve = |job| {
        super::super::path_search::solve(
            &sim,
            &super::super::path_search::PathTask {
                job,
                corridor: None,
                weighted_graph: None,
            },
            &mut SearchWorkspace::default(),
            None,
        )
    };
    let congested = solve(job);
    assert_eq!(congested.result, Err(SearchFailure::NoPath));
    assert_eq!(congested.static_unreachable, Some(false));
    job.surface = Some((node(7, 0, 1), node(0, 2, 1), None));
    let disconnected = solve(job);
    assert_eq!(disconnected.result, Err(SearchFailure::NoPath));
    assert_eq!(disconnected.static_unreachable, Some(true));
    job.projected = Err(SearchFailure::NoPath);
    job.remaining = 1;
    let unknown = solve(job);
    assert_eq!(unknown.static_unreachable, None);
    assert_eq!(unknown.remaining, 0);
}

#[test]
fn static_diagnosis_respects_structure_and_crushable_contact() {
    for (kind, expected) in [(3, true), (2, false)] {
        let (mut sim, types) = setup();
        sim.step(&[
            spawn(types[0], 0, node(7, 0, 1)),
            spawn(types[kind], 1, node(7, 1, 0)),
            spawn(types[kind], 1, node(7, 1, 1)),
            spawn(types[kind], 1, node(7, 1, 2)),
        ])
        .unwrap();
        let mover = sim.registry.get(sim.entities().next().unwrap()).unwrap();
        let target = node(7, 2, 1);
        let job = super::super::path_search::PathJob {
            entity: mover,
            house: HouseId(0),
            start: node(7, 0, 1).cell,
            requested: target.cell,
            target: target.cell,
            old_claim: None,
            locomotor: 0,
            nonexclusive: false,
            urgency: 0,
            direct: false,
            dynamic_unreachable: false,
            projected: Err(SearchFailure::NoPath),
            remaining: 10000,
            probe: None,
            diagnose_static: true,
            surface: Some((node(7, 0, 1), target, None)),
        };
        let outcome = super::super::path_search::solve(
            &sim,
            &super::super::path_search::PathTask {
                job,
                corridor: None,
                weighted_graph: None,
            },
            &mut SearchWorkspace::default(),
            None,
        );
        assert_eq!(outcome.static_unreachable, Some(expected));
    }
}
