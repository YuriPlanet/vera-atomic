// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#![cfg(feature = "app")]

use engine_client::app::scenario::{map::load_scenario_map, scene::SceneFile};
use engine_client::session::SessionHost;
use engine_map::CellCoord;
use engine_sim::{Command, HouseId, ScopeTarget};
use std::path::PathBuf;

#[test]
fn skirmish_preset_shows_falloff_and_enemy_only_contact() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let scene = SceneFile::read(&dir.join("testing/contact.scene.ini")).unwrap();
    let sources = engine_schema::RuleSources::read(&dir.join("rules.ini")).unwrap();
    let mut layers: Vec<_> = sources.layers().collect();
    layers.push(engine_schema::IniLayer {
        name: "contact.ini",
        text: include_str!("../../scenarios/skirmish-pack/testing/contact.ini"),
    });
    let compilation = engine_schema::compile_layers(&layers).unwrap();
    let map = load_scenario_map(&dir.join("scenario.map"), None, &scene)
        .unwrap()
        .map;
    let (houses, setup) = scene
        .assemble(&map, &compilation.symbols, &compilation.rules)
        .unwrap();
    let mut host = SessionHost::new(map, compilation, houses, setup).unwrap();
    let find = |host: &SessionHost, x, y| {
        host.sim()
            .entities()
            .find(|&id| {
                host.sim()
                    .position(id)
                    .is_some_and(|p| p.cell_floor() == CellCoord { x, y })
            })
            .unwrap()
    };
    let mover = find(&host, 82, 54);
    let enemy = find(&host, 85, 54);
    let ally = find(&host, 89, 54);
    let near = find(&host, 94, 54);
    let far = find(&host, 95, 54);
    assert_eq!(host.sim().health(near), Some((30, 60)));
    assert_eq!(host.sim().health(far), Some((40, 60)));
    host.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![mover],
        target: CellCoord { x: 85, y: 54 },
        append: false,
    }])
    .unwrap();
    for _ in 0..160 {
        host.step(&[]).unwrap();
    }
    assert!(!host.sim().is_alive(enemy));
    assert!(host.sim().is_alive(ally));
    assert_eq!(
        host.sim().position(mover).unwrap().cell_floor(),
        CellCoord { x: 85, y: 54 }
    );
    let contacts = host.symbols().counter("Test_ProbeContacts").unwrap();
    assert_eq!(
        host.sim().counter(ScopeTarget::House(HouseId(0)), contacts),
        Some(1)
    );
    host.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![mover],
        target: CellCoord { x: 89, y: 54 },
        append: false,
    }])
    .unwrap();
    for _ in 0..160 {
        host.step(&[]).unwrap();
    }
    assert!(host.sim().is_alive(ally));
    assert_eq!(
        host.sim().position(ally).unwrap().cell_floor(),
        CellCoord { x: 89, y: 54 }
    );
    assert_ne!(
        host.sim().position(mover).unwrap().cell_floor(),
        CellCoord { x: 89, y: 54 }
    );
    assert_eq!(
        host.sim().counter(ScopeTarget::House(HouseId(0)), contacts),
        Some(1)
    );
}
