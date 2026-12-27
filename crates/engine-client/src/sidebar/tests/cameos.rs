// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{HOUSE, HOUSE_UI, compiled, packet};
use crate::sidebar::{GridView, Sidebar, SidebarConfig};
use crate::ui_canvas::layout::PlacedSlot;
use engine_sim::HouseId;

#[test]
fn ordinary_grid_orders_by_origin_class_level_price_then_name_without_moving_explicit_slots() {
    let same = HOUSE
        .replace("SortWeight=20", "SortWeight=10")
        .replace("SortWeight=30", "SortWeight=10");
    let c = compiled(&same);
    let input = HOUSE_UI
        .replace(
            "[Sidebar]",
            "[Sidebar]\nSortByName=yes\nSortOrigin.Local=3,4\nExtendedTips=yes\nPriceCounter=Funds",
        )
        .replace(
            "Label=Build",
            "Label=Build\nSortOrder=1,4,Local\nSortName=AA",
        )
        .replace(
            "Label=Mark Entity",
            "Label=Mark Entity\nSortOrder=1,4\nSortName=Zulu",
        )
        .replace(
            "Label=Mark Area",
            "Label=Mark Area\nSortOrder=1,4\nSortName=Beta",
        );
    let order = |text: &str, side: u32, explicit: bool| {
        let config = SidebarConfig::compile("ui", text, &c.rules, &c.symbols).unwrap();
        let ids = ["BuildPlanButton", "MarkEntityButton", "MarkAreaButton"].map(|name| {
            c.symbols
                .iter()
                .find(|s| s.kind == engine_schema::RuleKind::UiButton && s.name == name)
                .unwrap()
                .id
        });
        let mut sidebar = Sidebar::new(config);
        sidebar.order_side = Some(side);
        let request = sidebar.ui_request(HouseId(0), &[], None).unwrap();
        let mut observed = packet(&c, &request, vec![]);
        // Independent shortcut slots have an authored order unrelated to registration IDs.
        if explicit {
            observed
                .buttons
                .sort_by_key(|button| ids.iter().position(|id| *id == button.id));
        }
        let slots: Vec<_> = (0..3)
            .map(|i| {
                let x = f32::from(i) * 60.0;
                let rect = [x, 0., x + 60., 48.];
                PlacedSlot {
                    index: i,
                    rect,
                    clip: rect,
                }
            })
            .collect();
        let mut scroll = 0;
        let mut view = GridView {
            panel: sidebar.active_panel(),
            observer: HouseId(0),
            focus: None,
            button_context: request.button_context,
            bounds: [0., 0., 180., 48.],
            viewport: [800, 600],
            slots: &slots,
            columns: 3,
            visible_rows: 1,
            scroll_rows: &mut scroll,
            denied: &Default::default(),
            house_abilities: &[],
            pending_blueprints: &[],
            background: false,
        };
        let painted = if explicit {
            sidebar.layout_grid_buttons(&observed, Some(&observed.buttons), &mut view)
        } else {
            sidebar.layout_grid(&observed, &mut view)
        }
        .unwrap();
        painted
            .grid_visuals
            .iter()
            .map(|icon| ids.iter().position(|id| *id == icon.button.0).unwrap())
            .collect::<Vec<_>>()
    };
    // No local buildings here. The cheaper pair sort by untranslated name.
    assert_eq!(order(&input, 0, false), [2, 1, 0]);
    assert_eq!(
        order(&input.replace("Label=Mark Area", "Label=Z"), 0, false),
        [2, 1, 0]
    );
    assert_eq!(order(&input, 3, false), [0, 2, 1]);
    assert_eq!(
        order(&input.replace("1,4,Local", "1,2,Local"), 0, false),
        [0, 2, 1]
    );
    assert_eq!(
        order(&input.replace("1,4,Local", "0,9,Local"), 0, false),
        [0, 2, 1]
    );
    assert_eq!(order(&input, 0, true), [0, 1, 2]);
    for (a, b) in [
        ("SortOrder=1,4,Local", "SortOrder=1,4,Unknown"),
        ("SortOrder=1,4", "SortOrder=1,32768"),
        ("SortOrder=1,4", "SortOrder=-1,4"),
        ("SortByName=yes", "SortByName=no"),
        ("SortOrigin.Local=3,4", "SortOrigin.Local=3,3"),
        ("SortName=Zulu", "SortName="),
        ("SortName=Beta", "SortName=wrong\nSortOrder=0,1"),
    ] {
        assert!(
            SidebarConfig::compile("ui", &input.replace(a, b), &c.rules, &c.symbols).is_err(),
            "{b}"
        );
    }
}

#[cfg(all(feature = "app", feature = "window"))]
#[test]
#[ignore = "requires a local retail archive"]
fn retail_missing_cameo_prefers_real_shared_art_and_preserves_diagnostics() {
    use std::{
        path::{Path, PathBuf},
        sync::Arc,
    };
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT"));
    let mut sources = crate::app::retail::open_visual_sources(&root).unwrap();
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    sources.mount_pack(&pack).unwrap();
    let layers = engine_schema::RuleSources::read(&pack.join("rules.ini")).unwrap();
    let c = engine_schema::compile_layers(&layers.layers().collect::<Vec<_>>()).unwrap();
    let ui = crate::ini::read_bundle(&pack.join("sidebar.ini"), 1024 * 1024).unwrap();
    let text = ui.replace("Cameo=POWRICON.shp", "Cameo=no-such-cameo.shp");
    let config = SidebarConfig::compile("sidebar", &text, &c.rules, &c.symbols).unwrap();
    let mut sidebar = Sidebar::new(config);
    sidebar.load_cameos(&sources.cameo_source().unwrap());
    assert!(sidebar.missing_cameos().any(|f| f == "no-such-cameo.shp"));
    let fallback = sidebar
        .button_cameo("no-such-cameo.shp")
        .expect("XXICON.SHP");
    assert!(Arc::ptr_eq(fallback, &sidebar.cameos["XXICON.SHP"]));
    assert!(!Arc::ptr_eq(
        fallback,
        sidebar.button_cameo("REFICON.shp").unwrap()
    ));
    assert!(
        fallback
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[3] != 0)
    );
    eprintln!("XXICON: {}x{}", fallback.width, fallback.height);
}
