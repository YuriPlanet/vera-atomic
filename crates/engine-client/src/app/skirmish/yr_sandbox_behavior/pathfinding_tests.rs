// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn authored_map_pathfinding_comparison_reaches_the_same_marked_goal() {
    for (scene_name, obstacle) in [
        ("pathfinding-scene.ini", false),
        ("pathfinding-obstacle-scene.ini", true),
    ] {
        let rule_files: &[&str] = if obstacle {
            &[
                "pathfinding-low.ini",
                "pathfinding-geometric.ini",
                "pathfinding-low-strict.ini",
                "pathfinding-geometric-strict.ini",
            ]
        } else {
            &["pathfinding-low.ini", "pathfinding-geometric.ini"]
        };
        for &rules_name in rule_files {
            let scene = SceneFile::read(&scenario_file(scene_name)).unwrap();
            let rules = RuleLayerFile::read(&scenario_file(rules_name)).unwrap();
            let map = crate::app::scenario::map::load_scenario_map(
                &scenario_file("yrsandbox.map"),
                None,
                &scene,
            )
            .unwrap();
            let mut session =
                ScenarioSession::from_map_with_scene(map.map, Some(&rules), &scene).unwrap();
            let host = &mut session.host;
            let tank = entity(host, "HeavyTank");
            let start = CellCoord { x: 82, y: 54 };
            let goal = if obstacle {
                CellCoord { x: 90, y: 54 }
            } else {
                CellCoord { x: 91, y: 70 }
            };
            assert_eq!(host.sim().position(tank).unwrap().cell_floor(), start);
            let mut cells = vec![start];
            let mut headings = Vec::new();
            let mut previous = host.sim().position(tank).unwrap();
            let mut length = 0.0_f64;
            let mut frames = 0;
            for tick in 0..500 {
                let command = (tick == 0).then(|| Command::Move {
                    house: PLAYER,
                    entities: vec![tank],
                    target: goal,
                    append: false,
                });
                host.step(command.as_slice()).unwrap();
                let current = host.sim().position(tank).unwrap();
                let dx = current.x.to_bits() - previous.x.to_bits();
                let dy = current.y.to_bits() - previous.y.to_bits();
                if dx != 0 || dy != 0 {
                    frames += 1;
                    length += (dx as f64).hypot(dy as f64) / (1_u64 << 32) as f64;
                    let heading = host.sim().facing(tank).unwrap();
                    if headings.last() != Some(&heading) {
                        headings.push(heading);
                    }
                }
                let cell = current.cell_floor();
                if cells.last() != Some(&cell) {
                    cells.push(cell);
                }
                previous = current;
                if host
                    .sim()
                    .movement_status(tank)
                    .is_some_and(|status| status.arrivals > 0)
                {
                    break;
                }
            }
            assert!(
                host.sim()
                    .movement_status(tank)
                    .is_some_and(|status| status.arrivals > 0),
                "{scene_name} {rules_name}: no arrival"
            );
            assert_eq!(
                previous.cell_floor(),
                goal,
                "{scene_name} {rules_name}: {cells:?}"
            );
            if obstacle {
                assert!(
                    cells
                        .iter()
                        .all(|cell| ![(83, 53), (85, 54), (85, 55)].contains(&(cell.x, cell.y))),
                    "entered wall: {cells:?}"
                );
                assert!(
                    cells.iter().any(|cell| cell.y != 54),
                    "did not route around wall: {cells:?}"
                );
                let expected_side = if rules_name == "pathfinding-low-strict.ini" {
                    56
                } else {
                    53
                };
                assert!(
                    cells.iter().any(|cell| cell.y == expected_side),
                    "unexpected side: {rules_name} {cells:?}"
                );
                assert!(
                    headings.len() <= 3,
                    "excessive facing changes: {headings:?}"
                );
            } else {
                assert_eq!(
                    headings.len(),
                    1,
                    "open ground changed facing: {headings:?}"
                );
                assert!((length - 337.0_f64.sqrt()).abs() < 0.00001);
            }
            println!(
                "{scene_name} {rules_name}: cells={cells:?} transitions={} moving_frames={frames} travel_cells={length:.6} facing_changes={} facing={headings:?}",
                cells.len() - 1,
                headings.len().saturating_sub(1)
            );
        }
    }
}
