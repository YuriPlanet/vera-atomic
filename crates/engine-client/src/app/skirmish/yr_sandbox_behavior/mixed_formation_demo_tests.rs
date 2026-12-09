// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn sandbox_mixed_formation_scene_loads_and_moves() {
    let scene = SceneFile::read(&scenario_file("mixed-formation-demo-scene.ini")).unwrap();
    let rules = RuleLayerFile::read(&scenario_file("mixed-formation-demo-rules.ini")).unwrap();
    let map =
        crate::app::scenario::map::load_scenario_map(&scenario_file("yrsandbox.map"), None, &scene)
            .unwrap();
    let mut session = ScenarioSession::from_map_with_scene(map.map, Some(&rules), &scene).unwrap();
    let host = &mut session.host;
    let foot_template = host.symbols().template("Infantry").unwrap();
    let feet: Vec<_> = host
        .sim()
        .entities()
        .filter(|&id| host.sim().template(id) == Some(foot_template))
        .collect();
    assert_eq!(feet.len(), 3);
    host.step(&[Command::Move {
        house: PLAYER,
        entities: feet.clone(),
        target: CellCoord { x: 85, y: 56 },
        append: false,
    }])
    .unwrap();
    for _ in 0..1000 {
        if feet
            .iter()
            .all(|&id| host.sim().movement_status(id).unwrap().arrivals > 0)
        {
            break;
        }
        host.step(&[]).unwrap();
    }
    let mut slots: Vec<_> = feet
        .iter()
        .map(|&id| {
            let (at, slot, _) = host.sim().ground_subcell(id).unwrap();
            assert_eq!(at, CellCoord { x: 85, y: 56 });
            slot
        })
        .collect();
    slots.sort_unstable();
    assert_eq!(slots, [0, 1, 2]);
    let mut group = feet;
    group.push(entity(host, "HTNK"));
    let initial_arrivals: Vec<_> = group
        .iter()
        .map(|&id| host.sim().movement_status(id).unwrap().arrivals)
        .collect();
    host.step(&[Command::Move {
        house: PLAYER,
        entities: group.clone(),
        target: CellCoord { x: 89, y: 54 },
        append: false,
    }])
    .unwrap();
    for _ in 0..1000 {
        if group
            .iter()
            .zip(&initial_arrivals)
            .all(|(&id, &before)| host.sim().movement_status(id).unwrap().arrivals > before)
        {
            assert!(
                group
                    .iter()
                    .all(|&id| host.sim().position(id).unwrap().cell_floor().x >= 86)
            );
            return;
        }
        host.step(&[]).unwrap();
    }
    panic!("sandbox mixed formation failed to arrive");
}
