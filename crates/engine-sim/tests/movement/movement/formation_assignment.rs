// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{coord, position};
use engine_map::{StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, MovementDiagnosticKind, Sim};
use std::sync::Arc;

fn terrain(land_type: u8) -> TerrainCell {
    TerrainCell {
        ramp: 0,
        land_type,
        height: 0,
        blocked: false,
        edges: 15,
    }
}

#[test]
fn large_homogeneous_selection_scans_candidates_once_within_budget() {
    let compiled = compile_ini(
        "formation-line.ini",
        "[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=0.5\n[Entity:Unit]\nLocomotor=Walk\n",
    )
    .unwrap();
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
        sim.movement_work().candidate_checks <= 7 * spawns.len(),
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
    let ini = "[Locomotor:Both]\nMode=Ground\nSpeedPerTick=0.5\nSurfaces=Ground|Water\n\
        [Locomotor:Water]\nMode=Ground\nSpeedPerTick=0.5\nSurfaces=Water\n\
        [Entity:Both]\nLocomotor=Both\n\
        [Entity:Water]\nLocomotor=Water\n";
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
        "[Pathfinding]\nGroupFormation=PreserveOffset\n[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Walk\n",
    )
    .unwrap();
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

#[test]
fn gather_compacts_eight_dispersed_units_deterministically() {
    let compiled = compile_ini(
        "s3-gather-eight.ini",
        "[Pathfinding]\nGroupFormation=Gather\nGatherRaySteps=3\n\
         [Locomotor:Walk]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Walk\n",
    )
    .unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let world = Arc::new(
        StaticMap::from_cells(
            (0..30)
                .flat_map(|y| (0..30).map(move |x| (coord(x, y), terrain(0))))
                .collect(),
        )
        .unwrap(),
    );
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let mut first =
        Sim::try_new_on_map(compiled.rules.clone(), houses.clone(), world.clone()).unwrap();
    let mut second = Sim::try_new_on_map(compiled.rules, houses, world).unwrap();
    let spawns: Vec<_> = [
        (2, 2),
        (2, 9),
        (2, 16),
        (9, 2),
        (9, 16),
        (16, 2),
        (16, 9),
        (16, 16),
    ]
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
            target: coord(22, 22),
            append: false,
        }])
        .unwrap();
    second
        .step(&[Command::Move {
            house: HouseId(0),
            entities: reverse,
            target: coord(22, 22),
            append: false,
        }])
        .unwrap();
    assert_eq!(first.movement_work().orders_accepted, 1);
    for _ in 0..300 {
        first.step(&[]).unwrap();
        second.step(&[]).unwrap();
        assert_eq!(first.state_hash(), second.state_hash());
    }
    for id in units {
        let end = first.position(id).unwrap().cell_floor();
        assert!((end.x - 22).abs().max((end.y - 22).abs()) <= 3, "{end:?}");
        assert!(first.movement_status(id).unwrap().ready, "{end:?}");
    }
}

#[test]
fn blocked_destination_fits_twelve_units_outside_the_first_ring() {
    let compiled = compile_ini("s3-blocked-twelve.ini", "[Pathfinding]\nGroupFormation=Gather\nCloseEnoughRadius=0\n[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Walk\n[Entity:Wall]\nFootprint=Rect(1,1)\n").unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let wall = compiled.symbols.template("Wall").unwrap();
    let world = Arc::new(
        StaticMap::from_cells(
            (0..30)
                .flat_map(|y| (0..30).map(move |x| (coord(x, y), terrain(0))))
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
        world,
    )
    .unwrap();
    let mut spawns: Vec<_> = (0..12)
        .map(|i| Command::Spawn {
            template: unit,
            house: HouseId(0),
            position: position(2 + i % 4, 2 + i / 4),
        })
        .collect();
    spawns.push(Command::Spawn {
        template: wall,
        house: HouseId(0),
        position: position(20, 20),
    });
    sim.step(&spawns).unwrap();
    let units: Vec<_> = sim
        .entities()
        .filter(|&id| sim.template(id) == Some(unit))
        .collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: units.clone(),
        target: coord(20, 20),
        append: false,
    }])
    .unwrap();
    assert_eq!(
        sim.movement_work().orders_accepted,
        1,
        "{:?} {:?}",
        sim.movement_diagnostics(),
        sim.movement_work()
    );
    for _ in 0..400 {
        sim.step(&[]).unwrap();
    }
    for id in units {
        let end = sim.position(id).unwrap().cell_floor();
        assert!((end.x - 20).abs() + (end.y - 20).abs() <= 4, "{end:?}");
        assert!(sim.movement_status(id).unwrap().ready, "{end:?}");
    }
}

#[test]
fn blocked_single_cell_corridor_expands_for_twelve_units() {
    let compiled = compile_ini("s3-blocked-corridor.ini", "[Pathfinding]\nGroupFormation=Gather\n[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Walk\n[Entity:Wall]\nFootprint=Rect(1,1)\n").unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let wall = compiled.symbols.template("Wall").unwrap();
    let world = Arc::new(
        StaticMap::from_cells((0..36).map(|x| (coord(x, 0), terrain(0))).collect()).unwrap(),
    );
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let mut a = Sim::try_new_on_map(compiled.rules.clone(), houses.clone(), world.clone()).unwrap();
    let mut b = Sim::try_new_on_map(compiled.rules, houses, world).unwrap();
    let mut spawns: Vec<_> = (0..12)
        .map(|x| Command::Spawn {
            template: unit,
            house: HouseId(0),
            position: position(x, 0),
        })
        .collect();
    spawns.push(Command::Spawn {
        template: wall,
        house: HouseId(0),
        position: position(24, 0),
    });
    a.step(&spawns).unwrap();
    b.step(&spawns).unwrap();
    let units: Vec<_> = a
        .entities()
        .filter(|&id| a.template(id) == Some(unit))
        .collect();
    let mut reverse = units.clone();
    reverse.reverse();
    a.step(&[Command::Move {
        house: HouseId(0),
        entities: units,
        target: coord(24, 0),
        append: false,
    }])
    .unwrap();
    b.step(&[Command::Move {
        house: HouseId(0),
        entities: reverse,
        target: coord(24, 0),
        append: false,
    }])
    .unwrap();
    assert_eq!(
        a.movement_work().orders_accepted,
        1,
        "{:?} {:?}",
        a.movement_diagnostics(),
        a.movement_work()
    );
    assert_eq!(a.state_hash(), b.state_hash());
    assert!(a.movement_work().candidate_checks < 65_536);
    for _ in 0..800 {
        a.step(&[]).unwrap();
    }
    let remaining: Vec<_> = a
        .entities()
        .filter(|&id| a.template(id) == Some(unit))
        .filter(|&id| {
            a.movement_status(id)
                .is_some_and(|status| status.arrivals == 0)
        })
        .collect();
    assert!(
        remaining.is_empty(),
        "units without arrival: {:?}; diagnostics: {:?}",
        remaining
            .iter()
            .map(|&id| a.position(id).unwrap().cell_floor())
            .collect::<Vec<_>>(),
        a.movement_diagnostics()
    );
}

#[test]
fn two_units_can_expand_beyond_a_five_by_five_footprint() {
    let compiled = compile_ini("s3-large-footprint.ini", "[Pathfinding]\nGroupFormation=Gather\n[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Walk\n[Entity:Wall]\nFootprint=Rect(5,5)\n").unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let wall = compiled.symbols.template("Wall").unwrap();
    let world = Arc::new(
        StaticMap::from_cells(
            (0..24)
                .flat_map(|y| (0..24).map(move |x| (coord(x, y), terrain(0))))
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
        world,
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: unit,
            house: HouseId(0),
            position: position(2, 2),
        },
        Command::Spawn {
            template: unit,
            house: HouseId(0),
            position: position(3, 2),
        },
        Command::Spawn {
            template: wall,
            house: HouseId(0),
            position: position(10, 10),
        },
    ])
    .unwrap();
    let units: Vec<_> = sim
        .entities()
        .filter(|&id| sim.template(id) == Some(unit))
        .collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: units.clone(),
        target: coord(12, 12),
        append: false,
    }])
    .unwrap();
    assert_eq!(
        sim.movement_work().orders_accepted,
        1,
        "{:?} {:?}",
        sim.movement_diagnostics(),
        sim.movement_work()
    );
    for _ in 0..150 {
        sim.step(&[]).unwrap();
    }
    for unit in units {
        let cell = sim.position(unit).unwrap().cell_floor();
        assert!((cell.x - 12).abs() + (cell.y - 12).abs() >= 3, "{cell:?}");
        assert_eq!(sim.movement_status(unit).unwrap().arrivals, 1);
    }
}

#[test]
fn six_units_cross_a_single_cell_chokepoint_without_losing_orders() {
    let compiled = compile_ini("s3-chokepoint-six.ini", "[Pathfinding]\nGroupFormation=Gather\nGatherRaySteps=6\n[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=0.25\n[Entity:Unit]\nLocomotor=Walk\n").unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let world = Arc::new(
        StaticMap::from_cells((0..30).map(|x| (coord(x, 0), terrain(0))).collect()).unwrap(),
    );
    let houses = vec![HouseSetup {
        side: 0,
        alliance: 0,
    }];
    let mut a = Sim::try_new_on_map(compiled.rules.clone(), houses.clone(), world.clone()).unwrap();
    let mut b = Sim::try_new_on_map(compiled.rules, houses, world).unwrap();
    let spawns: Vec<_> = (0..6)
        .map(|x| Command::Spawn {
            template,
            house: HouseId(0),
            position: position(x, 0),
        })
        .collect();
    a.step(&spawns).unwrap();
    b.step(&spawns).unwrap();
    let units: Vec<_> = a.entities().collect();
    let command = Command::Move {
        house: HouseId(0),
        entities: units.clone(),
        target: coord(20, 0),
        append: false,
    };
    a.step(std::slice::from_ref(&command)).unwrap();
    b.step(&[command]).unwrap();
    assert_eq!(a.movement_work().orders_accepted, 1);
    for _ in 0..800 {
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
        assert_eq!(a.state_hash(), b.state_hash());
    }
    for id in units {
        assert_eq!(
            a.movement_status(id).unwrap().arrivals,
            1,
            "{:?} {:?}",
            a.position(id),
            a.movement_diagnostics()
        );
        assert!(a.position(id).unwrap().cell_floor().x >= 17);
    }
}

#[test]
fn maximum_ray_steps_stop_at_the_map_edge_within_budget() {
    let compiled = compile_ini("s3-long-ray.ini", "[Pathfinding]\nGroupFormation=Gather\nGatherRaySteps=65535\n[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Walk\n").unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let world = Arc::new(
        StaticMap::from_cells((0..12).map(|x| (coord(x, 0), terrain(0))).collect()).unwrap(),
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
    let spawns: Vec<_> = (8..=10)
        .map(|x| Command::Spawn {
            template,
            house: HouseId(0),
            position: position(x, 0),
        })
        .collect();
    sim.step(&spawns).unwrap();
    let units: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: units,
        target: coord(0, 0),
        append: false,
    }])
    .unwrap();
    assert_eq!(
        sim.movement_work().orders_accepted,
        1,
        "{:?}",
        sim.movement_diagnostics()
    );
    assert!(
        sim.movement_work().candidate_checks < 100,
        "{:?}",
        sim.movement_work()
    );
}

#[test]
fn gather_rejects_an_isolated_ray_cell_and_finds_a_reachable_slot() {
    let compiled = compile_ini("s3-isolated-ray.ini", "[Pathfinding]\nGroupFormation=Gather\n[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Walk\n").unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let world = Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
                        let mut cell = terrain(0);
                        if (x, y) == (6, 5) {
                            cell.edges = 0;
                        }
                        (coord(x, y), cell)
                    })
                })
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
        world,
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template,
            house: HouseId(0),
            position: position(1, 1),
        },
        Command::Spawn {
            template,
            house: HouseId(0),
            position: position(2, 1),
        },
    ])
    .unwrap();
    let units: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: units.clone(),
        target: coord(5, 5),
        append: false,
    }])
    .unwrap();
    assert_eq!(
        sim.movement_work().orders_accepted,
        1,
        "{:?}",
        sim.movement_diagnostics()
    );
    for _ in 0..100 {
        sim.step(&[]).unwrap();
    }
    for unit in units {
        assert_ne!(sim.position(unit).unwrap().cell_floor(), coord(6, 5));
        assert_eq!(sim.movement_status(unit).unwrap().arrivals, 1);
    }
}

#[test]
fn exhausted_ray_prefers_the_same_direction_within_the_nearest_ring() {
    let compiled = compile_ini("s3-angular-fallback.ini", "[Pathfinding]\nGroupFormation=Gather\nGatherRaySteps=0\n[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=1\n[Entity:Unit]\nLocomotor=Walk\n").unwrap();
    let template = compiled.symbols.template("Unit").unwrap();
    let world = Arc::new(
        StaticMap::from_cells(
            (0..9)
                .flat_map(|y| (0..9).map(move |x| (coord(x, y), terrain(0))))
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
        world,
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template,
            house: HouseId(0),
            position: position(1, 1),
        },
        Command::Spawn {
            template,
            house: HouseId(0),
            position: position(2, 1),
        },
    ])
    .unwrap();
    let units: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: units.clone(),
        target: coord(5, 5),
        append: false,
    }])
    .unwrap();
    for _ in 0..100 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(units[0]).unwrap().cell_floor(), coord(5, 5));
    assert_eq!(sim.position(units[1]).unwrap().cell_floor(), coord(6, 5));
}

fn cold_large_map_profile_gather(detour: bool) {
    let mut ini = String::from("[Pathfinding]\nGroupFormation=Gather\n");
    for i in 1..=9 {
        ini.push_str(&format!("[Locomotor:L{i}]\nMode=Ground\nSpeedPerTick=1\nNavClearance={i}\n[Entity:U{i}]\nLocomotor=L{i}\n"));
    }
    let compiled = compile_ini("s3-cold-large-zone.ini", &ini).unwrap();
    let template = compiled.symbols.template("U9").unwrap();
    let world = Arc::new(
        StaticMap::from_cells(
            (0..260)
                .flat_map(|y| {
                    (0..260).map(move |x| {
                        let mut cell = terrain(0);
                        cell.blocked = detour && (x, y) == (35, 35);
                        (coord(x, y), cell)
                    })
                })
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
        world,
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template,
            house: HouseId(0),
            position: position(20, 20),
        },
        Command::Spawn {
            template,
            house: HouseId(0),
            position: position(21, 20),
        },
    ])
    .unwrap();
    let units: Vec<_> = sim.entities().collect();
    assert_eq!(units.len(), 2);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: units,
        target: coord(50, 50),
        append: false,
    }])
    .unwrap();
    assert_eq!(
        sim.movement_work().orders_accepted,
        1,
        "{:?}",
        sim.movement_diagnostics()
    );
    assert!(sim.movement_work().candidate_checks < 65_536);
}

#[test]
fn cold_large_map_profile_can_gather_on_a_clear_direct_route() {
    cold_large_map_profile_gather(false);
}

#[test]
fn cold_large_map_profile_can_gather_around_a_local_obstacle() {
    cold_large_map_profile_gather(true);
}
