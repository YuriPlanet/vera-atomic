// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;
use std::sync::Arc;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn setup(lanes: i32) -> (Sim, engine_schema::TemplateId, engine_schema::TemplateId) {
    let rules=engine_schema::compile_ini("travel.ini","[Pathfinding]\nCornerMode=Strict\n[Locomotor:Track]\nMode=Ground\nSpeedPerTick=0.5\nTurnSpeed=0.5\n[Entity:Runner]\nLocomotor=Track\n[Entity:Seal]\nFootprint=Rect(1,1)\n").unwrap();
    let map = StaticMap::from_cells(
        (0..lanes * 16)
            .flat_map(|y| {
                (0..160).map(move |x| {
                    (
                        cell(x, y),
                        TerrainCell {
                            height: 0,
                            ramp: 0,
                            edges: 15,
                            land_type: 0,
                            blocked: lanes > 1 && y % 16 == 15
                                || x == 16 && y % 16 < 9
                                || x == 112 && y % 16 != 4 && y % 16 != 13,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let sim = Sim::try_new_on_map(
        rules.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
    )
    .unwrap();
    (
        sim,
        rules.symbols.template("Runner").unwrap(),
        rules.symbols.template("Seal").unwrap(),
    )
}
fn spawn(template: engine_schema::TemplateId, x: i32, y: i32) -> Command {
    Command::Spawn {
        template,
        house: HouseId(0),
        position: Position::at_cell_center(cell(x, y)),
    }
}
#[derive(Debug, Default)]
struct Run {
    pops: usize,
    legs: usize,
    first: Option<i32>,
    frames: u64,
    reused: usize,
    peak: usize,
    turns: usize,
}
fn run(fine: bool, close: bool, forecast: bool) -> Run {
    let (mut sim, runner, seal) = setup(1);
    sim.movement.disable_guidance = fine;
    sim.movement.disable_forecast = !forecast;
    sim.step(&[spawn(runner, 1, 4)]).unwrap();
    let id = sim.entities().next().unwrap();
    let slot = sim.registry.get(id).unwrap();
    let mut log = Run::default();
    let mut facing = sim.facing_slot(slot);
    let mut blocked = false;
    for tick in 0..620 {
        let commands = if tick == 0 {
            vec![Command::Move {
                house: HouseId(0),
                entities: vec![id],
                target: cell(157, 4),
                append: false,
            }]
        } else if close && tick == 6 {
            let guide = sim
                .movement
                .units
                .get(slot.slot)
                .unwrap()
                .guide
                .as_ref()
                .expect("missing segmented plan");
            let gate = guide
                .gates
                .iter()
                .find(|g| g.to.cell.x == 112)
                .unwrap()
                .to
                .cell;
            blocked = true;
            vec![spawn(seal, gate.x, gate.y)]
        } else {
            vec![]
        };
        sim.step(&commands).unwrap();
        let current = sim.position(id).unwrap().cell_floor();
        let work = sim.movement_work();
        log.pops += work.search_pops;
        log.legs += work.zones.legs;
        log.reused += work.zones.reused;
        log.turns += usize::from(facing != sim.facing_slot(slot));
        facing = sim.facing_slot(slot);
        if blocked {
            log.peak = log.peak.max(work.search_pops);
        }
        if work.zones.rerouted > 0 {
            log.first.get_or_insert(current.x);
        }
        if sim.movement_status(id).is_some_and(|s| s.arrivals == 1) {
            assert_eq!(current, cell(157, 4));
            log.frames = tick + 1;
            return log;
        }
    }
    panic!("did not arrive: {log:?} {:?}", sim.position(id));
}
#[test]
fn long_legs_match_fine_reachability_and_reduce_search() {
    let fine = run(true, false, true);
    let guided = run(false, false, true);
    eprintln!("fine={fine:?} guided={guided:?}");
    assert!(guided.legs >= 2 && guided.reused > 0);
    assert!(guided.pops < fine.pops);
}
#[test]
fn closure_is_seen_before_reaching_the_blocked_exit() {
    let early = run(false, true, true);
    let late = run(false, true, false);
    eprintln!("forecast={early:?} reactive={late:?}");
    assert!(early.first.is_some_and(|x| x < 80));
    assert!(late.first.is_none());
    assert!(early.peak < late.peak);
}

#[test]
fn water_profile_follows_a_one_cell_coast_and_amphibious_can_land() {
    let rules=engine_schema::compile_ini("shore.ini","[Pathfinding]\nCornerMode=Strict\n[Locomotor:Boat]\nMode=Ground\nSpeedPerTick=0.5\nSurfaces=Water\n[Locomotor:Hover]\nMode=Ground\nSpeedPerTick=0.5\nSurfaces=Ground|Water\n[Entity:Boat]\nLocomotor=Boat\n[Entity:Hover]\nLocomotor=Hover").unwrap();
    let water = |CellCoord { x, y }| {
        (x == 41 && (1..=5).contains(&y)) || if x < 41 { y == 1 } else { y == 5 }
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..7)
                .flat_map(|y| {
                    (0..96).map(move |x| {
                        (
                            cell(x, y),
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                edges: 15,
                                blocked: false,
                                land_type: if water(cell(x, y)) { 3 } else { 0 },
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    );
    for (kind, goal) in [("Boat", cell(91, 5)), ("Hover", cell(91, 2))] {
        let mut sim = Sim::try_new_on_map(
            rules.rules.clone(),
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map.clone(),
        )
        .unwrap();
        sim.step(&[spawn(rules.symbols.template(kind).unwrap(), 1, 1)])
            .unwrap();
        let id = sim.entities().next().unwrap();
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![id],
            target: goal,
            append: false,
        }])
        .unwrap();
        for tick in 1..500 {
            let here = sim.position(id).unwrap().cell_floor();
            assert!(kind != "Boat" || water(here), "ashore at {tick}");
            if sim.movement_status(id).unwrap().arrivals == 1 {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.position(id).unwrap().cell_floor(), goal);
    }
}

#[derive(Debug, Default, PartialEq)]
struct Convoy {
    arrived: [u16; 8],
    diverted: usize,
    peak: usize,
    longest_wait: u16,
    turns: usize,
    yields: usize,
    frames: Vec<u64>,
}
fn convoy(workers: usize, forecast: bool) -> Convoy {
    let (mut sim, runner, seal) = setup(8);
    assert!(sim.set_pathfinding_workers(workers));
    sim.movement.disable_forecast = !forecast;
    let spawn_all = (0..8)
        .map(|i| spawn(runner, 1, i * 16 + 4))
        .collect::<Vec<_>>();
    sim.step(&spawn_all).unwrap();
    let ids = sim.entities().collect::<Vec<_>>();
    let mut log = Convoy::default();
    let mut still = [0; 8];
    let mut poses = ids
        .iter()
        .map(|&id| (sim.position(id), sim.facing(id)))
        .collect::<Vec<_>>();
    for tick in 1..=600 {
        let commands = match tick {
            1 => ids
                .iter()
                .enumerate()
                .map(|(i, &id)| Command::Move {
                    house: HouseId(0),
                    entities: vec![id],
                    target: cell(157, i as i32 * 16 + 4),
                    append: false,
                })
                .collect::<Vec<_>>(),
            7 => ids
                .iter()
                .map(|&id| {
                    let slot = sim.registry.get(id).unwrap().slot;
                    let guide = sim
                        .movement
                        .units
                        .get(slot)
                        .unwrap()
                        .guide
                        .as_ref()
                        .unwrap();
                    let gate = guide
                        .gates
                        .iter()
                        .find(|g| g.to.cell.x == 112)
                        .unwrap()
                        .to
                        .cell;
                    spawn(seal, gate.x, gate.y)
                })
                .collect(),
            _ => Vec::new(),
        };
        sim.step(&commands).unwrap();
        let work = sim.movement_work();
        log.frames.push(sim.state_hash());
        log.diverted += work.zones.rerouted;
        log.yields += work.yield_candidate_checks;
        if tick > 6 {
            log.peak = log.peak.max(work.search_pops);
        }
        for (i, &id) in ids.iter().enumerate() {
            if log.arrived[i] != 0 {
                continue;
            }
            let pose = (sim.position(id), sim.facing(id));
            log.turns += usize::from(pose.1 != poses[i].1);
            still[i] = if poses[i] == pose { still[i] + 1 } else { 0 };
            log.longest_wait = log.longest_wait.max(still[i]);
            poses[i] = pose;
            if sim.movement_status(id).unwrap().arrivals == 1 {
                assert_eq!(pose.0.unwrap().cell_floor(), cell(157, i as i32 * 16 + 4));
                log.arrived[i] = tick;
            }
        }
        if !log.arrived.contains(&0) {
            return log;
        }
    }
    panic!("convoy arrivals {:?}", log.arrived)
}
#[test]
fn synchronized_closures_are_spread_and_worker_independent() {
    let mut early = convoy(1, true);
    for workers in [4, 8] {
        assert_eq!(early, convoy(workers, true));
    }
    let mut late = convoy(1, false);
    early.frames.clear();
    late.frames.clear();
    eprintln!("convoy early={early:?} late={late:?}");
    assert_eq!(early.diverted, 8);
    assert!(early.peak < late.peak);
    assert!(early.longest_wait <= late.longest_wait);
}

#[test]
fn directed_deck_closure_diverts_an_approaching_long_route() {
    let rules = engine_schema::compile_ini(
        "deck.ini",
        r#"
[Pathfinding]
CornerMode=Strict
[Locomotor:Drive]
Mode=Ground
SpeedPerTick=0.5
[Entity:Runner]
Locomotor=Drive
[SurfaceSpan:Deck]
SurfaceId=7
From=48,1
To=110,1
Height=2
LandType=Clear
[SurfaceLink:Up]
From=47,1,0
To=48,1,7
[SurfaceLink:Down]
From=110,1,7
To=111,1,0
[Entity:Switch]
Events=Close
[Event:Close]
Event=OnSpawn
Effect=Eff_SetSurfaceSpan(Deck,false,Reject)
"#,
    )
    .unwrap();
    let map = StaticMap::from_cells(
        (0..18)
            .flat_map(|y| {
                (0..160).map(move |x| {
                    (
                        cell(x, y),
                        TerrainCell {
                            height: 0,
                            ramp: 0,
                            edges: 15,
                            land_type: 0,
                            blocked: (48..=110).contains(&x) && y < 17,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let map = Arc::new(map);
    for close in [false, true] {
        let mut sim = Sim::try_new_on_map(
            rules.rules.clone(),
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map.clone(),
        )
        .unwrap();
        sim.step(&[spawn(rules.symbols.template("Runner").unwrap(), 1, 1)])
            .unwrap();
        let id = sim.entities().next().unwrap();
        let slot = sim.registry.get(id).unwrap();
        let goal = cell(157, 1);
        let mut crossed = false;
        let mut detour = false;
        let mut early = false;
        let mut legs = 0;
        for tick in 0..600 {
            let commands = match tick {
                0 => vec![Command::MoveOnSurface {
                    house: HouseId(0),
                    entities: vec![id],
                    target: Node {
                        surface: SurfaceId(0),
                        cell: goal,
                    },
                    append: false,
                }],
                5 if close => vec![spawn(rules.symbols.template("Switch").unwrap(), 0, 0)],
                _ => vec![],
            };
            sim.step(&commands).unwrap();
            let here = sim.position(id).unwrap().cell_floor();
            let work = sim.movement_work();
            if work.zones.queries != [0; 3] || work.zones.deferred > 0 {
                eprintln!("deck tick={tick} stats={:?}", work.zones);
            }
            legs += work.zones.legs;
            early |= here.x < 47 && work.zones.rerouted != 0;
            if !close {
                assert_eq!(
                    here.y, goal.y,
                    "unobstructed approach moved off axis at {tick}"
                );
            }
            detour |= here.y == 17;
            crossed |= sim
                .movement
                .entity_leases(slot)
                .iter()
                .flatten()
                .any(|n| n.surface == SurfaceId(7));
            if sim.movement_status(id).unwrap().arrivals == 1 {
                break;
            }
        }
        eprintln!(
            "close={close} legs={legs} crossed={crossed} detour={detour} early={early} at={:?}",
            sim.position(id)
        );
        assert_eq!(sim.position(id).unwrap().cell_floor(), goal);
        assert!(legs > 0);
        assert_eq!((crossed, detour, early), (!close, close, close));
    }
}

#[test]
fn projected_destination_discards_the_rejected_corridor() {
    // The coarse plan sees an eastbound bridge but its heading mask allows
    // only entry from the north. The nearby bank remains reachable.
    let rules = engine_schema::compile_ini(
        "heading.ini",
        r#"
[Pathfinding]
UnreachableGoal=Project
CornerMode=Strict
[Locomotor:Drive]
Mode=Ground
SpeedPerTick=0.5
[Entity:Runner]
Locomotor=Drive
[SurfaceSpan:Deck]
SurfaceId=7
From=5,0
To=55,0
Height=2
LandType=Clear
[SurfaceLink:Up]
From=4,0,0
To=5,0,7
EntryDirections=S
[SurfaceLink:Down]
From=55,0,7
To=56,0,0
"#,
    )
    .unwrap();
    let map = StaticMap::from_cells(
        (0..3)
            .flat_map(|y| {
                (0..57).map(move |x| {
                    (
                        cell(x, y),
                        TerrainCell {
                            height: 0,
                            ramp: 0,
                            edges: 15,
                            land_type: 0,
                            blocked: (5..56).contains(&x) && y == 0 || x == 56 && y == 1,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let mut sim = Sim::try_new_on_map(
        rules.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
    )
    .unwrap();
    sim.step(&[spawn(rules.symbols.template("Runner").unwrap(), 1, 0)])
        .unwrap();
    let id = sim.entities().next().unwrap();
    let slot = sim.registry.get(id).unwrap();
    sim.step(&[Command::MoveOnSurface {
        house: HouseId(0),
        entities: vec![id],
        target: Node {
            surface: SurfaceId(0),
            cell: cell(56, 0),
        },
        append: false,
    }])
    .unwrap();
    let unit = sim.movement.units.get(slot.slot).unwrap();
    assert_eq!(sim.movement_work().zones.legs, 1);
    let goal = unit
        .projected_goal
        .as_ref()
        .expect("fallback to reachable land")
        .effective;
    assert!(unit.guide.is_none());
    assert_eq!(sim.movement_work().corridor_fallbacks, 1);
    for _ in 0..200 {
        sim.step(&[]).unwrap();
        if sim.movement_status(id).unwrap().arrivals != 0 {
            break;
        }
    }
    assert_eq!(sim.position(id).unwrap().cell_floor(), goal);
}
