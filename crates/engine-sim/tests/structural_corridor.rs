// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

#[test]
fn multi_cell_building_closes_and_reopens_the_canyon_component() {
    for closure in ["WriteOnce", "Exact"] {
        let ini = format!(
            "[Pathfinding]\nSearchClosure={closure}\nUnreachableGoal=Stop\nCornerMode=Strict\n\
             [Locomotor:Drive]\nMode=Ground\nSpeed=32\nTurnRate=128\n\
             [Entity:Tank]\nLocomotor=Drive\n[Entity:Barrier]\nFootprint=Rect(2,3)\n"
        );
        let compiled = compile_ini("canyon.ini", &ini).unwrap();
        let tank = compiled.symbols.template("Tank").unwrap();
        let barrier = compiled.symbols.template("Barrier").unwrap();
        let map = StaticMap::from_cells(
            (0..9)
                .flat_map(|y| {
                    (0..32).map(move |x| {
                        (
                            cell(x, y),
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: x == 15 && !(3..=5).contains(&y),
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
        sim.step(&[
            Command::Spawn {
                template: tank,
                house: HouseId(0),
                position: position(2, 4),
            },
            Command::Spawn {
                template: barrier,
                house: HouseId(0),
                position: position(15, 3),
            },
        ])
        .unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let issue = |entity, target| Command::Move {
            house: HouseId(0),
            entities: vec![entity],
            target,
            append: false,
        };
        sim.step(&[issue(ids[0], cell(29, 4))]).unwrap();
        let mut rejected = sim.movement_work().zone_rejects;
        let mut pops = sim.movement_work().search_pops;
        for _ in 0..20 {
            sim.step(&[]).unwrap();
            rejected += sim.movement_work().zone_rejects;
            pops += sim.movement_work().search_pops;
        }
        assert!(
            rejected > 0,
            "{closure}: structural seal must reject the route"
        );
        assert_eq!(pops, 0, "{closure}: structural seal entered fine A*");
        assert!(sim.position(ids[0]).unwrap().cell_floor().x < 15);

        sim.step(&[Command::Despawn { entity: ids[1] }]).unwrap();
        sim.step(&[issue(ids[0], cell(29, 4))]).unwrap();
        for _ in 0..120 {
            if sim.position(ids[0]) == Some(position(29, 4)) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.position(ids[0]), Some(position(29, 4)), "{closure}");

        sim.step(&[Command::Spawn {
            template: barrier,
            house: HouseId(0),
            position: position(15, 3),
        }])
        .unwrap();
        sim.step(&[issue(ids[0], cell(2, 4))]).unwrap();
        let mut rejected = sim.movement_work().zone_rejects;
        let mut pops = sim.movement_work().search_pops;
        for _ in 0..20 {
            sim.step(&[]).unwrap();
            rejected += sim.movement_work().zone_rejects;
            pops += sim.movement_work().search_pops;
        }
        assert!(
            rejected > 0,
            "{closure}: rebuilt seal must invalidate the component"
        );
        assert_eq!(pops, 0, "{closure}: rebuilt seal entered fine A*");
        assert!(sim.position(ids[0]).unwrap().cell_floor().x > 16);
    }
}
