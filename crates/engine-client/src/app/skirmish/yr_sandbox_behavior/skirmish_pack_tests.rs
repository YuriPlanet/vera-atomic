// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::{StaticMap, TerrainCell};

#[test]
fn skirmish_pack_deploy_train_and_attack() {
    let map = StaticMap::from_cells(
        (0..30)
            .flat_map(|y| {
                (0..30).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let scene = SceneFile::parse("scene", "[House:0]\nSide=0\nAlliance=0\n[House:1]\nSide=1\nAlliance=1\n[Spawn:MCV]\nTemplate=AMCV\nHouse=0\nCell=2,2\n[Spawn:Tank]\nTemplate=HTNK\nHouse=0\nCell=12,12\n[Spawn:Enemy]\nTemplate=GTNK\nHouse=1\nCell=17,12\n").unwrap();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let rules = RuleLayerFile::read(&path.join("rules.ini")).unwrap();
    let mut session = ScenarioSession::from_map_with_scene(map, Some(&rules), &scene).unwrap();
    let host = &mut session.host;
    let sidebar = Sidebar::new(
        SidebarConfig::compile(
            "sidebar.ini",
            &fs::read_to_string(path.join("sidebar.ini")).unwrap(),
            host.rules(),
            host.symbols(),
        )
        .unwrap(),
    );
    let panel = sidebar.panel_id("Orders").unwrap();
    for name in ["Deploy", "TrainGI", "TrainGTNK"] {
        let button = UiButtonId(named(host, RuleKind::UiButton, name));
        assert_eq!(
            sidebar.canvas_button_ability(panel, button),
            host.symbols().ability(name)
        );
    }
    let cash = host.symbols().counter("Money").unwrap();
    host.step(&[Command::AddCounter {
        target: ScopeTarget::House(PLAYER),
        counter: cash,
        delta: 10000,
    }])
    .unwrap();
    let mcv = entity(host, "AMCV");
    host.step(&[request(host, mcv, "Deploy")]).unwrap();
    assert_eq!(host.sim().position(mcv), None);
    let yard = entity(host, "GACNST");
    host.step(&[request(host, yard, "TrainGTNK")]).unwrap();
    for _ in 0..40 {
        host.step(&[]).unwrap();
    }
    let grizzly = host.symbols().template("GTNK").unwrap();
    assert!(
        host.sim()
            .entities()
            .any(|id| host.sim().template(id) == Some(grizzly)
                && host.sim().owner(id) == Some(PLAYER))
    );
    assert_eq!(
        host.sim().counter(ScopeTarget::House(PLAYER), cash),
        Some(9300)
    );
    let tank = entity(host, "HTNK");
    let enemy = host
        .sim()
        .entities()
        .find(|&id| {
            host.sim().template(id) == Some(grizzly) && host.sim().owner(id) == Some(HouseId(1))
        })
        .unwrap();
    let before = host.sim().health(enemy).unwrap().0;
    host.step(&[Command::ForceAttack {
        house: PLAYER,
        entities: vec![tank],
        target: AbilityTarget::Entity(enemy),
    }])
    .unwrap();
    for _ in 0..80 {
        host.step(&[]).unwrap();
    }
    assert!(host.sim().health(enemy).is_none_or(|(hp, _)| hp < before));
}
