// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    production_visibility::place,
    rail::{draw, session, world},
    secret_lab_visibility::spawn_new,
    *,
};
use engine_sim::ScopeTarget;

fn tint(draws: &[SidebarDraw], target: &str) -> Option<[u8; 4]> {
    draws.iter().find_map(|d| match d {
        SidebarDraw::ClippedText { text, color, .. } if text == target => {
            Some(color.map(|c| (c * 255.0).round() as u8))
        }
        _ => None,
    })
}

#[test]
fn balance_thresholds_use_raw_house_values_and_user_preferences_only_hide() {
    let (mut host, mut sidebar, mut state) = session(0);
    let show = |host: &SessionHost,
                sidebar: &mut WindowSidebar,
                state: &mut crate::window::hud::CanvasState| {
        draw(host, sidebar, state, 800., 600.).1
    };
    let yellow = [255, 255, 0, 255];
    let red = [255, 0, 0, 255];
    let green = [0, 255, 0, 255];
    assert_eq!(
        tint(&show(&host, &mut sidebar, &mut state), "电+0"),
        Some(yellow)
    );
    for (key, delta, label, expected) in [
        ("Power_Supply", 100, "电+100", green),
        ("Power_Demand", 75, "电+25", green),
        ("Power_Demand", 1, "电+24", yellow),
        ("Power_Demand", 24, "电+0", yellow),
        ("Power_Demand", 1, "电-1", red),
        ("Match_GridOutage", 1, "停电", [128, 128, 128, 255]),
    ] {
        let counter = host.symbols().counter(key).unwrap();
        host.step(&[Command::AddCounter {
            target: ScopeTarget::House(LOCAL_HOUSE),
            counter,
            delta,
        }])
        .unwrap();
        assert_eq!(
            tint(&show(&host, &mut sidebar, &mut state), label),
            Some(expected)
        );
    }
    let config = crate::app::cncnet::parse(
        "[Settings]\nSide=0\n",
        "[Phobos]\nShowPowerDelta=no\nShowHarvesterCounter=no\nShowPlacementPreview=no\n",
    )
    .unwrap();
    assert!(!config.unconsumed.iter().any(|m| m.contains("phobos")));
    assert!(config.readouts.hide_placement_preview);
    state.set_readouts(config.readouts);
    let hidden = show(&host, &mut sidebar, &mut state);
    assert!(tint(&hidden, "停电").is_none());
    assert!(tint(&hidden, "矿0/0").is_none());
    state.set_readouts(Default::default());
    let visible = show(&host, &mut sidebar, &mut state);
    assert!(tint(&visible, "停电").is_some());
    assert!(tint(&visible, "矿0/0").is_some());
}

#[test]
fn active_routes_count_own_assigned_miners_and_dedupe_hosts() {
    let (mut host, mut sidebar, mut state) = world(0, &[(9, 10), (10, 10), (11, 10), (12, 10)]);
    spawn_new(&mut host, "GACNST", 0, 11, 13);
    spawn_new(&mut host, "HARV", 1, 28, 30);
    let other = spawn_new(&mut host, "CMIN", 0, 10, 9);
    let harv = spawn_new(&mut host, "HARV", 0, 12, 9);
    let cell = CellCoord { x: 10, y: 10 };
    let target = Some(cell);
    let resource = engine_schema::TileResourceId(
        host.symbols()
            .iter()
            .find(|s| {
                s.kind == engine_schema::RuleKind::TileResource && s.name == "TileResource_OreField"
            })
            .unwrap()
            .id,
    );
    host.step(&[Command::Gather {
        house: LOCAL_HOUSE,
        entities: vec![other, harv],
        resource,
        target,
    }])
    .unwrap();
    for _ in 0..4 {
        host.step(&[]).unwrap();
    }
    let active = draw(&host, &mut sidebar, &mut state, 800., 600.).1;
    assert_eq!(tint(&active, "矿2/2"), Some([64, 255, 100, 255]));
    let hash = host.sim().state_hash();
    let tags = ["CMIN", "HARV"].map(|tag| host.symbols().tag(tag).unwrap());
    // Repeated selectors must not count the same actor twice.
    let repeated = host
        .sim()
        .observe_route_activity(LOCAL_HOUSE, &[tags[0], tags[1], tags[0]]);
    assert_eq!(repeated, Some((2, 2)));
    assert_eq!(host.sim().state_hash(), hash);
    host.step(&[Command::Move {
        house: LOCAL_HOUSE,
        entities: vec![other],
        target: CellCoord { x: 4, y: 10 },
        append: false,
    }])
    .unwrap();
    let idle = draw(&host, &mut sidebar, &mut state, 800., 600.).1;
    assert_eq!(tint(&idle, "矿1/2"), Some([255, 0, 0, 255]));
    host.step(&[Command::Despawn { entity: other }]).unwrap();
    let restored = draw(&host, &mut sidebar, &mut state, 800., 600.).1;
    assert_eq!(tint(&restored, "矿1/1"), Some([64, 255, 100, 255]));
}

#[test]
fn linked_routes_count_a_working_hub_once_and_exclude_unplaced_plans() {
    let (mut host, mut sidebar, mut state) = world(
        9,
        &[(18, 18), (18, 19), (19, 18), (19, 19), (20, 18), (20, 19)],
    );
    spawn_new(&mut host, "YACNST", 0, 11, 11);
    spawn_new(&mut host, "AMCV", 1, 32, 32);
    let pending = spawn_new(&mut host, "YAREFN", 0, 14, 14);
    assert!(
        tint(
            &draw(&host, &mut sidebar, &mut state, 800., 600.).1,
            "矿0/0"
        )
        .is_some()
    );
    host.step(&[Command::Despawn { entity: pending }]).unwrap();
    place(&mut host, "YAPOWR", 15, 10);
    let hub = place(&mut host, "YAREFN", 17, 13);
    for _ in 0..60 {
        host.step(&[]).unwrap();
    }
    let activity = draw(&host, &mut sidebar, &mut state, 800., 600.).1;
    assert_eq!(tint(&activity, "矿1/1"), Some([64, 255, 100, 255]));
    host.step(&[Command::Despawn { entity: hub }]).unwrap();
    assert!(
        tint(
            &draw(&host, &mut sidebar, &mut state, 800., 600.).1,
            "矿0/0"
        )
        .is_some()
    );
}
