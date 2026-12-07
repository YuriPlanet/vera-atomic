// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! The same ground profile must not share exclusive structural decisions.
use super::*;

fn exercise(ghost_first: bool) {
    let compiled =
        compile_ini("zone-nonexclusive.ini", &format!("{RULES}\n{EXTRA_RULES}")).unwrap();
    let regular_type = compiled.symbols.template("ZoneRunner").unwrap();
    let ghost_type = compiled.symbols.template("ZoneNonexclusive").unwrap();
    assert_eq!(
        compiled.rules.templates()[regular_type.0 as usize].locomotor,
        compiled.rules.templates()[ghost_type.0 as usize].locomotor,
    );
    let spawn = |name: &str, x, y| InitialEntitySpawn {
        surface_id: 0,
        cell: cell(x, y),
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(0),
        facing: 0,
        health_override: None,
    };
    let scene = InitialScene {
        spawns: vec![
            spawn("ZoneRunner", 1, 1),
            spawn("ZoneNonexclusive", 2, 1),
            spawn("Wall", 35, 8),
        ],
        ..InitialScene::default()
    };
    // Both movers follow the same bent, long ground corridor. Static terrain
    // is connected; the wall seals it only for exclusive occupancy.
    let map = StaticMap::from_cells(
        (0..12)
            .flat_map(|y| {
                (0..64).map(move |x| {
                    let clear = (y == 1 && x <= 20)
                        || (x == 20 && (1..=8).contains(&y))
                        || (y == 8 && x >= 20);
                    (cell(x, y), terrain(0, !clear))
                })
            })
            .collect(),
    )
    .unwrap();
    let mut sim = Sim::try_start_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
        &scene,
        &[],
    )
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let (exclusive, ghost, wall) = (ids[0], ids[1], ids[2]);

    for nonexclusive in [ghost_first, !ghost_first] {
        let mover = if nonexclusive { ghost } else { exclusive };
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![mover],
            target: cell(60, 8),
            append: false,
        }])
        .unwrap();
        let mut rejects = sim.movement_work().zone_rejects;
        let mut crossed = false;
        for _ in 0..1000 {
            let current = sim.position(mover).unwrap().cell_floor();
            crossed |= current == cell(35, 8);
            if nonexclusive && sim.movement_status(mover).unwrap().arrivals > 0 {
                break;
            }
            if !nonexclusive {
                assert_eq!(current, cell(1, 1), "exclusive mover left a sealed zone");
                assert_eq!(sim.movement_status(mover).unwrap().arrivals, 0);
            }
            sim.step(&[]).unwrap();
            rejects += sim.movement_work().zone_rejects;
            if !nonexclusive && rejects > 0 {
                // Keep checking for delayed false movement or arrival.
                for _ in 0..20 {
                    sim.step(&[]).unwrap();
                    assert_eq!(sim.position(mover).unwrap().cell_floor(), cell(1, 1));
                    assert_eq!(sim.movement_status(mover).unwrap().arrivals, 0);
                }
                break;
            }
        }
        if nonexclusive {
            assert!(crossed, "nonexclusive mover did not cross the live wall");
            assert_eq!(sim.position(mover).unwrap().cell_floor(), cell(60, 8));
            assert_eq!(sim.movement_status(mover).unwrap().arrivals, 1);
        } else {
            assert!(rejects > 0, "the structural seal was not detected");
            assert!(!crossed);
            sim.step(&[Command::Stop {
                house: HouseId(0),
                entities: vec![mover],
            }])
            .unwrap();
        }
        assert!(sim.is_alive(wall));
        assert_eq!(sim.position(wall).unwrap().cell_floor(), cell(35, 8));
    }
}

#[test]
fn ground_occupancy_policy_isolated_in_both_query_orders() {
    exercise(false);
    exercise(true);
}
