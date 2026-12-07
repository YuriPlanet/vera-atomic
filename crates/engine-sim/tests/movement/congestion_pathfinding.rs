// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Authored path costs and real contact through public movement commands.
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn fixture(ini: &str, height: i32) -> (Sim, engine_schema::Symbols) {
    let compiled = compile_ini("congestion.ini", ini).unwrap();
    let ground = TerrainCell {
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = StaticMap::from_cells(
        (0..height)
            .flat_map(|y| (0..7).map(move |x| (cell(x, y), ground)))
            .collect(),
    )
    .unwrap();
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
        Sim::try_new_on_map(compiled.rules, houses, Arc::new(map)).unwrap(),
        compiled.symbols,
    )
}

fn spawn(template: engine_schema::TemplateId, house: u32, at: CellCoord) -> Command {
    Command::Spawn {
        template,
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(at.x) << 32) + (1_i64 << 31)),
            y: SimFixed::from_bits((i64::from(at.y) << 32) + (1_i64 << 31)),
        },
    }
}

fn move_to(sim: &mut Sim, entity: EntityId, target: CellCoord) {
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target,
        append: false,
    }])
    .unwrap();
}

#[test]
fn changing_crush_cost_changes_the_route_and_only_real_contact_removes_the_target() {
    for (cost, expected_dead) in [(1, true), (1000, false)] {
        let ini = format!(
            "[Pathfinding]\nDiagonalStepCost=2000\nCrushableCost={cost}\nBlockedNeighborPenalty=0\n\
[Tag:Crushable]\n[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\nCrushTags=Crushable\n\
[Entity:Mover]\nLocomotor=Track\nEvents=Touch\nComponents=Transform,CommandQueue\n\
[Entity:Victim]\nTags=Crushable\n[Event:Touch]\nEvent=OnContact\nEffect=Eff_DestroyEntity(Target)\n"
        );
        let (mut sim, symbols) = fixture(&ini, 3);
        sim.step(&[
            spawn(symbols.template("Mover").unwrap(), 0, cell(1, 1)),
            spawn(symbols.template("Victim").unwrap(), 1, cell(3, 1)),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        move_to(&mut sim, ids[0], cell(5, 1));
        for _ in 0..40 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(!sim.is_alive(ids[1]), expected_dead, "crush cost {cost}");
        assert_eq!(sim.position(ids[0]).unwrap().cell_floor(), cell(5, 1));
    }
}

#[test]
fn structural_seal_waits_without_fine_search_and_resumes_after_removal() {
    let ini = "[Pathfinding]\nBlockedNeighborPenalty=0\nReplanUrgencySteps=0,1,2\n\
[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\n[Entity:Mover]\nLocomotor=Track\nComponents=Transform,CommandQueue\n[Entity:Wall]\nComponents=Transform\n";
    let (mut sim, symbols) = fixture(ini, 1);
    sim.step(&[
        spawn(symbols.template("Mover").unwrap(), 0, cell(0, 0)),
        spawn(symbols.template("Wall").unwrap(), 1, cell(3, 0)),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    move_to(&mut sim, ids[0], cell(6, 0));
    let mut zone_rejections = sim.movement_work().zone_rejects;
    let mut fine_pops = sim.movement_work().search_pops;
    for _ in 0..24 {
        sim.step(&[]).unwrap();
        zone_rejections += sim.movement_work().zone_rejects;
        fine_pops += sim.movement_work().search_pops;
        assert_eq!(sim.position(ids[0]).unwrap().cell_floor(), cell(0, 0));
        assert_eq!(sim.movement_status(ids[0]).unwrap().arrivals, 0);
    }
    assert!(zone_rejections > 0, "structural seal was not observed");
    assert_eq!(fine_pops, 0, "a known seal must not start fine A*");
    sim.step(&[Command::Despawn { entity: ids[1] }]).unwrap();
    for _ in 0..30 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(ids[0]).unwrap().cell_floor(), cell(6, 0));
}

#[test]
fn contact_without_removal_is_not_repeated_and_does_not_wedge_replanning() {
    let ini = "[Pathfinding]\nBlockedNeighborPenalty=0\n[Tag:Crushable]\n\
[Counter:Hits]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\nCrushTags=Crushable\n\
[Entity:Mover]\nLocomotor=Track\nCounters=Hits\nEvents=Touch\nComponents=Transform,CommandQueue,Counters\n\
[Entity:Victim]\nTags=Crushable\n[Event:Touch]\nEvent=OnContact\nEffect=Eff_AddCounter(Self,Hits,1)\n";
    let (mut sim, symbols) = fixture(ini, 1);
    sim.step(&[
        spawn(symbols.template("Mover").unwrap(), 0, cell(0, 0)),
        spawn(symbols.template("Victim").unwrap(), 1, cell(1, 0)),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    move_to(&mut sim, ids[0], cell(6, 0));
    let mut blocked = false;
    for _ in 0..40 {
        sim.step(&[]).unwrap();
        blocked |= sim.movement_work().zone_rejects > 0
            || sim
                .movement_diagnostics()
                .iter()
                .any(|diagnostic| diagnostic.kind == engine_sim::MovementDiagnosticKind::Congested);
    }
    assert!(blocked, "surviving contact did not enter a blocked retry");
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(ids[0]),
            symbols.counter("Hits").unwrap()
        ),
        Some(1)
    );
    assert_eq!(sim.position(ids[0]).unwrap().cell_floor(), cell(0, 0));
    sim.step(&[Command::Despawn { entity: ids[1] }]).unwrap();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(ids[0]).unwrap().cell_floor(), cell(6, 0));
}

#[test]
fn surviving_contact_is_avoided_on_the_next_search_when_a_detour_exists() {
    let ini = "[Pathfinding]\nDiagonalStepCost=2000\nCrushableCost=1\nBlockedNeighborPenalty=0\n[Tag:Crushable]\n\
[Counter:Hits]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\nCrushTags=Crushable\n\
[Entity:Mover]\nLocomotor=Track\nCounters=Hits\nEvents=Touch\nComponents=Transform,CommandQueue,Counters\n\
[Entity:Victim]\nTags=Crushable\n[Event:Touch]\nEvent=OnContact\nEffect=Eff_AddCounter(Self,Hits,1)\n";
    let (mut sim, symbols) = fixture(ini, 3);
    sim.step(&[
        spawn(symbols.template("Mover").unwrap(), 0, cell(0, 1)),
        spawn(symbols.template("Victim").unwrap(), 1, cell(1, 1)),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    move_to(&mut sim, ids[0], cell(5, 1));
    for _ in 0..80 {
        sim.step(&[]).unwrap();
        assert_ne!(sim.position(ids[0]).unwrap().cell_floor(), cell(1, 1));
    }
    assert!(sim.is_alive(ids[1]));
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(ids[0]),
            symbols.counter("Hits").unwrap()
        ),
        Some(1)
    );
    assert_eq!(sim.position(ids[0]).unwrap().cell_floor(), cell(5, 1));
}

#[test]
fn repeated_search_budget_failure_reports_and_preserves_the_next_queued_order() {
    let ini = "[Pathfinding]\nBlockedNeighborPenalty=1\n\
[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\n\
[Entity:Mover]\nLocomotor=Track\nComponents=Transform,CommandQueue\n";
    let compiled = compile_ini("budget.ini", ini).unwrap();
    let terrain = TerrainCell {
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = StaticMap::from_cells(
        (0..128)
            .flat_map(|y| {
                (0..128).map(move |x| {
                    (
                        cell(x, y),
                        TerrainCell {
                            blocked: x == 64 && y < 127,
                            ..terrain
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
    )
    .unwrap();
    sim.step(&[spawn(
        compiled.symbols.template("Mover").unwrap(),
        0,
        cell(0, 0),
    )])
    .unwrap();
    let mover = sim.entities().next().unwrap();
    sim.step(&[
        Command::Move {
            house: HouseId(0),
            entities: vec![mover],
            target: cell(127, 0),
            append: false,
        },
        Command::Move {
            house: HouseId(0),
            entities: vec![mover],
            target: cell(1, 0),
            append: true,
        },
    ])
    .unwrap();
    let mut budget_failures = 0;
    for _ in 0..100 {
        budget_failures += sim
            .movement_diagnostics()
            .iter()
            .filter(|diagnostic| {
                diagnostic.kind == engine_sim::MovementDiagnosticKind::SearchBudget
            })
            .count();
        sim.step(&[]).unwrap();
    }
    assert!(
        budget_failures > 1 && budget_failures <= 8,
        "{budget_failures}"
    );
    assert_eq!(sim.position(mover).unwrap().cell_floor(), cell(1, 0));
}

#[test]
fn occupied_narrow_goal_keeps_the_stopped_ally_and_finishes_next_to_it() {
    let ini = "[Pathfinding]\nBlockedNeighborPenalty=0\n\
[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\n\
[Entity:Mover]\nLocomotor=Track\nComponents=Transform,CommandQueue\n";
    let (mut sim, symbols) = fixture(ini, 1);
    let mover = symbols.template("Mover").unwrap();
    sim.step(&[spawn(mover, 0, cell(0, 0))]).unwrap();
    let first = sim.entities().next().unwrap();
    move_to(&mut sim, first, cell(5, 0));
    sim.step(&[spawn(mover, 0, cell(5, 0))]).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    for _ in 0..30 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(ids[0]).unwrap().cell_floor(), cell(4, 0));
    assert_eq!(sim.position(ids[1]).unwrap().cell_floor(), cell(5, 0));
    assert!(sim.movement_status(ids[0]).unwrap().ready);
}

#[test]
fn near_goal_side_exit_uses_the_blockers_surface_profile() {
    for (mover_profile, blocker_profile, should_yield) in
        [("Both", "Land", false), ("Land", "Both", true)]
    {
        let ini = format!(
            "[Pathfinding]\nBlockedNeighborPenalty=0\nIdleAllyCost=1\n\
[Locomotor:Land]\nMode=GroundTrack\nSpeed=1\nSurfaces=Ground\n\
[Locomotor:Both]\nMode=GroundTrack\nSpeed=1\nSurfaces=Ground|Water\n\
[Entity:Mover]\nLocomotor={mover_profile}\nComponents=Transform,CommandQueue\n\
[Entity:Blocker]\nLocomotor={blocker_profile}\nComponents=Transform,CommandQueue\n"
        );
        let compiled = compile_ini("shore-goal.ini", &ini).unwrap();
        let map = StaticMap::from_cells(
            (0..3)
                .flat_map(|y| {
                    (0..7).map(move |x| {
                        (
                            cell(x, y),
                            TerrainCell {
                                land_type: if y == 1 { 0 } else { 3 },
                                height: 0,
                                blocked: y != 1 && x != 4,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap();
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            Arc::new(map),
        )
        .unwrap();
        sim.step(&[spawn(
            compiled.symbols.template("Mover").unwrap(),
            0,
            cell(0, 1),
        )])
        .unwrap();
        let mover = sim.entities().next().unwrap();
        move_to(&mut sim, mover, cell(4, 1));
        sim.step(&[spawn(
            compiled.symbols.template("Blocker").unwrap(),
            0,
            cell(4, 1),
        )])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let mut yielded = sim.movement_work().yields_awarded > 0;
        for _ in 0..40 {
            sim.step(&[]).unwrap();
            yielded |= sim.movement_work().yields_awarded > 0;
        }
        assert_eq!(
            yielded, should_yield,
            "mover={mover_profile}, blocker={blocker_profile}"
        );
        if should_yield {
            assert_ne!(sim.position(ids[1]).unwrap().cell_floor().y, 1);
        } else {
            assert_eq!(sim.position(ids[0]).unwrap().cell_floor(), cell(3, 1));
            assert_eq!(sim.position(ids[1]).unwrap().cell_floor(), cell(4, 1));
            assert!(sim.movement_status(ids[0]).unwrap().ready);
        }
    }
}

#[test]
fn newly_blocked_static_goal_is_not_reported_as_an_arrival() {
    for house in [0, 1] {
        let ini = "[Pathfinding]\nBlockedGoal=Fail\nBlockedNeighborPenalty=0\n\
[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\n\
[Entity:Mover]\nLocomotor=Track\nComponents=Transform,CommandQueue\n[Entity:Wall]\nComponents=Transform\n";
        let (mut sim, symbols) = fixture(ini, 1);
        sim.step(&[spawn(symbols.template("Mover").unwrap(), 0, cell(0, 0))])
            .unwrap();
        let mover = sim.entities().next().unwrap();
        move_to(&mut sim, mover, cell(4, 0));
        sim.step(&[spawn(symbols.template("Wall").unwrap(), house, cell(4, 0))])
            .unwrap();
        for _ in 0..100 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.movement_status(mover).unwrap().arrivals, 0);
        assert_ne!(sim.position(mover).unwrap().cell_floor(), cell(4, 0));
    }
}

#[test]
fn a_move_can_yield_a_slow_ally_forward_only_once_without_damage() {
    let ini = "[Pathfinding]\nBlockedNeighborPenalty=0\n\
[Locomotor:Fast]\nMode=GroundTrack\nSpeed=1\n\
[Locomotor:Slow]\nMode=GroundTrack\nSpeed=0.25\n\
[Entity:Mover]\nLocomotor=Fast\nComponents=Transform,CommandQueue\n\
[Entity:Blocker]\nLocomotor=Slow\nVitality.MaxHP=100\nComponents=Transform,CommandQueue,Vitality\n";
    let (mut sim, symbols) = fixture(ini, 1);
    sim.step(&[
        spawn(symbols.template("Mover").unwrap(), 0, cell(0, 0)),
        spawn(symbols.template("Blocker").unwrap(), 0, cell(2, 0)),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    move_to(&mut sim, ids[0], cell(6, 0));
    let mut yields = sim.movement_work().yields_awarded;
    for _ in 0..100 {
        sim.step(&[]).unwrap();
        yields += sim.movement_work().yields_awarded;
        assert_ne!(
            sim.position(ids[0]).unwrap().cell_floor(),
            sim.position(ids[1]).unwrap().cell_floor()
        );
    }
    assert_eq!(yields, 1);
    assert_eq!(sim.position(ids[1]).unwrap().cell_floor(), cell(3, 0));
    assert_eq!(sim.health(ids[1]), Some((100, 100)));
}

#[test]
fn forward_yield_never_moves_an_enemy_or_static_blocker() {
    for (name, house) in [("Static", 0), ("Mobile", 1)] {
        let ini = "[Pathfinding]\nBlockedNeighborPenalty=0\n\
[Locomotor:Track]\nMode=GroundTrack\nSpeed=1\n\
[Entity:Mover]\nLocomotor=Track\nComponents=Transform,CommandQueue\n\
[Entity:Mobile]\nLocomotor=Track\nVitality.MaxHP=100\nComponents=Transform,CommandQueue,Vitality\n\
[Entity:Static]\nVitality.MaxHP=100\nComponents=Transform,Vitality\n";
        let (mut sim, symbols) = fixture(ini, 1);
        sim.step(&[
            spawn(symbols.template("Mover").unwrap(), 0, cell(0, 0)),
            spawn(symbols.template(name).unwrap(), house, cell(2, 0)),
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        move_to(&mut sim, ids[0], cell(6, 0));
        for _ in 0..80 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.position(ids[1]).unwrap().cell_floor(),
            cell(2, 0),
            "{name}"
        );
        assert_eq!(sim.health(ids[1]), Some((100, 100)));
    }
}
