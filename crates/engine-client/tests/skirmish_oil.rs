// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#![cfg(feature = "app")]

use engine_client::{
    app::{
        scenario::{map::load_scenario_map, scene::SceneFile},
        session::{RuleLayerFile, compile_scenario_rules},
    },
    session::SessionHost,
    sidebar::{Sidebar, SidebarAction, SidebarConfig},
    visuals::VisualConfig,
};
use engine_render_proto::Handle;
use engine_sim::{AbilityTarget, Command, HouseId, ScopeTarget};
use std::path::PathBuf;

#[test]
fn skirmish_oil_capture_button_footprint_income_and_replay() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let scene = SceneFile::read(&dir.join("testing/oil.scene.ini")).unwrap();
    let rules = RuleLayerFile::read(&dir.join("rules.ini")).unwrap();
    let compilation = compile_scenario_rules(Some(&rules)).unwrap();
    let map = load_scenario_map(&dir.join("scenario.map"), None, &scene)
        .unwrap()
        .map;
    let (houses, setup) = scene
        .assemble(&map, &compilation.symbols, &compilation.rules)
        .unwrap();
    let mut placement_host = SessionHost::new(
        map.clone(),
        compile_scenario_rules(Some(&rules)).unwrap(),
        houses.clone(),
        setup.clone(),
    )
    .unwrap();
    let mut host = SessionHost::new(map, compilation, houses, setup).unwrap();
    let symbols = host.symbols();
    let oil_template = symbols.template("CAOILD").unwrap();
    let infantry_template = symbols.template("ENGINEER").unwrap();
    assert_eq!(
        host.rules().templates()[oil_template.0 as usize]
            .footprint
            .len(),
        4
    );
    let ability = symbols.ability("CaptureBuilding").unwrap();
    let money = symbols.counter("Money").unwrap();
    let oil = host
        .sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(oil_template))
        .unwrap();
    let engineer = host
        .sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(infantry_template))
        .unwrap();
    assert_eq!(host.sim().owner(oil), Some(HouseId(1)));
    let overlap = engine_map::CellCoord { x: 85, y: 59 };
    assert!(!host.map().cell(overlap).unwrap().blocked);
    assert!(
        placement_host
            .step(&[Command::Spawn {
                template: infantry_template,
                house: HouseId(0),
                position: engine_sim::Position {
                    x: engine_math::SimFixed::from_bits(
                        (i64::from(overlap.x) << 32) + (1_i64 << 31)
                    ),
                    y: engine_math::SimFixed::from_bits(
                        (i64::from(overlap.y) << 32) + (1_i64 << 31)
                    ),
                },
            }])
            .is_err(),
        "a non-anchor oil footprint cell must reject an overlapping spawn"
    );
    let visual_text = VisualConfig::read(dir.join("visuals.ini")).unwrap();
    let visuals =
        VisualConfig::compile("visuals.ini", &visual_text, host.rules(), host.symbols()).unwrap();
    assert_eq!(
        visuals.definition(oil_template.0).unwrap().image,
        "ctoild.shp"
    );
    let sidebar_text =
        engine_client::ini::read_bundle(&dir.join("sidebar.ini"), 1024 * 1024).unwrap();
    let mut sidebar = Sidebar::new(
        SidebarConfig::compile("sidebar.ini", &sidebar_text, host.rules(), host.symbols()).unwrap(),
    );
    assert!(sidebar.set_active_panel(sidebar.panel_id("Orders").unwrap()));
    let request = sidebar
        .ui_request(HouseId(0), &[engineer], Some(engineer))
        .unwrap();
    let packet = host.ui_snapshot(&request).unwrap();
    let layout = sidebar.layout(
        &packet,
        [1280, 720],
        &[(Handle(engineer.to_wire()), ability.0)],
        &[],
        &[],
    );
    let id = symbols
        .iter()
        .find(|s| s.kind == engine_schema::RuleKind::UiButton && s.name == "CaptureBuilding")
        .unwrap()
        .id;
    let button = layout
        .grid_visuals
        .iter()
        .find(|item| item.enabled && item.button.0 == id)
        .unwrap_or_else(|| {
            panic!(
                "capture button missing: {:?} {:?}",
                packet.buttons, layout.grid_visuals
            )
        });
    let point = [
        (button.rect[0] + button.rect[2]) / 2.0,
        (button.rect[1] + button.rect[3]) / 2.0,
    ];
    assert!(
        matches!(sidebar.click(&layout, point), SidebarAction::RequestAbility { caster, ability: selected } if caster == Handle(engineer.to_wire()) && selected == ability)
    );
    let balance = |host: &SessionHost, house| {
        host.sim()
            .counter(ScopeTarget::House(HouseId(house)), money)
            .unwrap()
    };
    let initial = balance(&host, 0);
    let neutral = balance(&host, 1);
    host.start_recording().unwrap();
    host.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: engineer.into(),
        ability,
    }])
    .unwrap();
    let cast = host.sim().cast_sessions(engineer)[0].id;
    host.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: engineer.into(),
        cast,
        target: AbilityTarget::Entity(engineer),
    }])
    .unwrap();
    assert_eq!(host.sim().owner(oil), Some(HouseId(1)));
    assert_eq!(balance(&host, 0), initial);
    assert!(host.sim().cast_session(engineer, cast).is_none());
    assert!(host.sim().is_alive(engineer));
    host.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: engineer.into(),
        ability,
    }])
    .unwrap();
    let cast = host.sim().cast_sessions(engineer)[0].id;
    host.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: engineer.into(),
        cast,
        target: AbilityTarget::Entity(oil),
    }])
    .unwrap();
    let cell = host.sim().position(oil).unwrap().cell_floor();
    let mut inside = false;
    for _ in 0..96 {
        let Some(position) = host.sim().position(engineer) else {
            break;
        };
        let current = position.cell_floor();
        inside |=
            (cell.x..cell.x + 2).contains(&current.x) && (cell.y..cell.y + 2).contains(&current.y);
        assert_eq!(balance(&host, 0), initial);
        assert_eq!(host.sim().owner(oil), Some(HouseId(1)));
        host.step(&[]).unwrap();
    }
    assert!(
        inside,
        "the visitor never crossed the oil facility boundary"
    );
    assert_eq!(host.sim().owner(oil), Some(HouseId(0)));
    assert!(!host.sim().is_alive(engineer));
    assert_eq!(balance(&host, 0), initial + 1000);
    assert_eq!(balance(&host, 1), neutral);
    for _ in 0..99 {
        host.step(&[]).unwrap();
    }
    assert_eq!(balance(&host, 0), initial + 1000);
    host.step(&[]).unwrap();
    assert_eq!(balance(&host, 0), initial + 1020);
    assert_eq!(balance(&host, 1), neutral);
    let replay = host.finish_recording().unwrap();
    assert_eq!(
        host.verify(&replay).unwrap().last().copied(),
        Some(host.sim().state_hash())
    );
}

#[test]
#[ignore = "reads user-supplied retail assets from VERA_ASSET_ROOT"]
fn retail_skirmish_oil_visual_assets_decode_from_the_supplied_installation() {
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT"));
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let rules = RuleLayerFile::read(&dir.join("rules.ini")).unwrap();
    let compilation = compile_scenario_rules(Some(&rules)).unwrap();
    let text = VisualConfig::read(dir.join("visuals.ini")).unwrap();
    let config = VisualConfig::compile(
        "visuals.ini",
        &text,
        &compilation.rules,
        &compilation.symbols,
    )
    .unwrap();
    let source = engine_client::app::retail::open_visual_sources(&root).unwrap();
    let assets = engine_client::visuals::VisualAssets::load(
        &config,
        &source,
        engine_client::visuals::AssetLimits::default(),
    )
    .unwrap();
    for name in ["CAOILD", "ENGINEER"] {
        assert!(
            assets.has_template(compilation.symbols.template(name).unwrap().0),
            "{name}"
        );
    }
}
