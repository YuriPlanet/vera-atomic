// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;
use std::sync::Arc;

#[test]
fn projected_destinations_are_distinct_before_either_unit_arrives() {
    let rules = engine_schema::compile_ini(
        "zone-claims.ini",
        "\
[Pathfinding]\nUnreachableGoal=Project\n[Locomotor:L]\nMode=Ground\nSpeedPerTick=0.5\nTurnSpeed=0.5\n\
[Entity:U]\nLocomotor=L\n",
    )
    .unwrap();
    let map = StaticMap::from_cells(
        (0..7)
            .flat_map(|y| {
                (0..11).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            height: 0,
                            blocked: x == 5,
                            edges: 15,
                            land_type: 0,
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
    let template = rules.symbols.template("U").unwrap();
    let spawn = [2, 4].map(|y| Command::Spawn {
        template,
        house: HouseId(0),
        position: straight::center(CellCoord { x: 1, y }),
    });
    sim.step(&spawn).unwrap();
    let units: Vec<_> = sim.entities().collect();
    let orders = [
        (units[0], CellCoord { x: 9, y: 3 }),
        (units[1], CellCoord { x: 10, y: 3 }),
    ]
    .map(|(entity, target)| Command::Move {
        house: HouseId(0),
        entities: vec![entity],
        target,
        append: false,
    });
    sim.step(&orders).unwrap();
    for (index, expected) in [(4, 3), (4, 2)].into_iter().enumerate() {
        let slot = sim.registry.get(units[index]).unwrap().slot;
        let goal = sim
            .movement
            .units
            .get(slot)
            .unwrap()
            .projected_goal
            .unwrap();
        assert_eq!(
            goal.effective,
            CellCoord {
                x: expected.0,
                y: expected.1
            }
        );
        assert_ne!(
            sim.position(units[index]),
            Some(straight::center(goal.effective))
        );
    }
}

#[test]
fn projection_respects_same_house_move_target_without_leaking_other_houses() {
    for other_house in [HouseId(0), HouseId(1)] {
        let rules = engine_schema::compile_ini(
            "zone-move-claim.ini",
            "\
[Pathfinding]\nUnreachableGoal=Project\n[Locomotor:L]\nMode=Ground\nSpeedPerTick=0.5\nTurnSpeed=0.5\n\
[Entity:U]\nLocomotor=L\n",
        )
        .unwrap();
        let map = StaticMap::from_cells(
            (0..3)
                .flat_map(|y| {
                    (0..5).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: x == 3,
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                })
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
        let mut sim = Sim::try_new_on_map(rules.rules, houses, Arc::new(map)).unwrap();
        let template = rules.symbols.template("U").unwrap();
        let spawn = [(HouseId(0), 0), (other_house, 1)].map(|(house, x)| Command::Spawn {
            template,
            house,
            position: straight::center(CellCoord { x, y: 1 }),
        });
        sim.step(&spawn).unwrap();
        let units: Vec<_> = sim.entities().collect();
        let orders = [
            Command::Move {
                house: HouseId(0),
                entities: vec![units[0]],
                target: CellCoord { x: 2, y: 1 },
                append: false,
            },
            Command::Move {
                house: other_house,
                entities: vec![units[1]],
                target: CellCoord { x: 4, y: 1 },
                append: false,
            },
        ];
        sim.step(&orders).unwrap();
        let slot = sim.registry.get(units[1]).unwrap().slot;
        let goal = sim
            .movement
            .units
            .get(slot)
            .unwrap()
            .projected_goal
            .unwrap();
        let expected = if other_house == HouseId(0) {
            CellCoord { x: 2, y: 0 }
        } else {
            CellCoord { x: 2, y: 1 }
        };
        assert_eq!(goal.effective, expected);
        if other_house == HouseId(0) {
            for _ in 0..120 {
                if units
                    .iter()
                    .all(|&id| sim.movement_status(id).unwrap().ready)
                {
                    break;
                }
                sim.step(&[]).unwrap();
            }
            assert_eq!(
                sim.position(units[0]),
                Some(straight::center(CellCoord { x: 2, y: 1 }))
            );
            assert_eq!(sim.position(units[1]), Some(straight::center(expected)));
            assert!(
                units
                    .iter()
                    .all(|&id| sim.movement_status(id).unwrap().ready)
            );
        }
    }
}
