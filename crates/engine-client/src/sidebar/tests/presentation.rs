// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{HOUSE, HOUSE_UI, compiled, packet};
use crate::sidebar::{Sidebar, SidebarAction, SidebarConfig, SidebarDraw, SidebarHit, StringTable};
use engine_render_proto::{
    Handle,
    ui::{ProductionQueue, QueueKey},
};
use engine_sim::HouseId;
use std::sync::Arc;

#[test]
fn hints_only_reserves_all_lines_without_resource_or_power_rows() {
    let compiled = compiled(HOUSE);
    let ui = format!("{HOUSE_UI}\n[PowerMeter]\nSupplyCounter=Funds\nDemandCounter=Funds\n");
    let sidebar = Sidebar::new(
        SidebarConfig::compile("sidebar.ini", &ui, &compiled.rules, &compiled.symbols).unwrap(),
    );
    let hints = [("A", "FIRST"), ("B", "SECOND"), ("C", "THIRD")];
    let draws = sidebar.canvas_readout(
        None,
        [0.0, 0.0, 200.0, 36.0],
        [0.0, 0.0, 200.0, 36.0],
        1.0,
        true,
        &hints,
        &mut Default::default(),
    );
    let labels: Vec<_> = draws
        .iter()
        .filter_map(|draw| match draw {
            SidebarDraw::ClippedText { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(labels, ["FIRST", "SECOND", "THIRD"]);
}

#[test]
fn cameo_uses_read_only_shp_palette_and_missing_art_falls_back() {
    use engine_assets::{ArchiveSource, AssetError, SharedBytes};
    struct Assets(bool);
    impl ArchiveSource for Assets {
        fn read(&self, name: &str, _max: usize) -> Result<Option<SharedBytes>, AssetError> {
            if !self.0 {
                return Ok(None);
            }
            let bytes = if name == "cameo.pal" {
                vec![21u8; 768]
            } else if name == "test.shp" {
                let mut bytes = Vec::new();
                for value in [0u16, 3, 3, 1, 1, 1, 2, 2] {
                    bytes.extend(value.to_le_bytes());
                }
                bytes.extend([0u8; 12]);
                bytes.extend(32u32.to_le_bytes());
                bytes.extend([1, 2, 3, 0]);
                bytes
            } else {
                return Ok(None);
            };
            Ok(Some(SharedBytes::from(Arc::<[u8]>::from(bytes))))
        }
    }
    let c = compiled(HOUSE);
    let ui = HOUSE_UI.replace("Label=Build", "Label=Build\nCameo=test.shp");
    let config = SidebarConfig::compile("house.ui.ini", &ui, &c.rules, &c.symbols).unwrap();
    let mut sidebar = Sidebar::new(config);
    sidebar.load_cameos(&Assets(true));
    let image = sidebar.cameos.get("test.shp").expect("decoded icon");
    assert_eq!((image.width, image.height), (3, 3));
    assert_eq!(&image.rgba()[0..4], &[0, 0, 0, 0]);
    assert_eq!(&image.rgba()[16..20], &[84, 84, 84, 255]);
    assert_eq!(
        image
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|pixel| pixel[3] != 0)
            .count(),
        3
    );
    sidebar.load_cameos(&Assets(false));
    assert!(sidebar.cameos.is_empty());
    let ui = ui
        .replace("Cameo=test.shp", "Cameo=missing.shp")
        .replace("[Sidebar]", "[Sidebar]\nMissingCameo=test.shp");
    let config = SidebarConfig::compile("ui", &ui, &c.rules, &c.symbols).unwrap();
    let mut sidebar = Sidebar::new(config);
    sidebar.load_cameos(&Assets(true));
    assert!(Arc::ptr_eq(
        sidebar.button_cameo("missing.shp").unwrap(),
        &sidebar.cameos["test.shp"]
    ));
    assert_eq!(
        sidebar.missing_cameos().collect::<Vec<_>>(),
        ["missing.shp"]
    );
    sidebar.load_cameos(&Assets(false));
    assert!(sidebar.button_cameo("missing.shp").is_none());
    for file in ["../bad.shp", "a/:b", "", "no-extension", "not-sprite.ini"] {
        assert!(
            SidebarConfig::compile("ui", &ui.replace("test.shp", file), &c.rules, &c.symbols)
                .is_err(),
            "{file}"
        );
    }
}

#[test]
fn localized_labels_hints_and_literal_fallback_reach_layout() {
    let compiled = compiled(HOUSE);
    let ui = HOUSE_UI
        .replace("Label=Commands", "LabelKey=UI:CommandTab")
        .replace("Label=Build", "Label=Build\nLabelKey=UI:BuildButton")
        .replace("Label=Funds", "LabelKey=UI:Credits\nLabel=Funds");
    let strings = StringTable::compile(
        None,
        Some((
            "strings.ini",
            "[Strings]\nUI:CommandTab=指令\nUI:BuildButton=建造\nUI:SelectTarget=选择目标",
        )),
    )
    .unwrap();
    let config = SidebarConfig::compile_with_strings(
        "house.ui.ini",
        &ui,
        &compiled.rules,
        &compiled.symbols,
        &strings,
    )
    .unwrap();
    let mut sidebar = Sidebar::new(config);
    let request = sidebar.ui_request(HouseId(0), &[], None).unwrap();
    let packet = packet(&compiled, &request, vec![]);
    let layout = sidebar.layout_with_hints(
        &packet,
        [800, 600],
        &[],
        &[],
        &Default::default(),
        &[("UI:SELECTTARGET", "SELECT TARGET")],
    );
    let labels = layout
        .draws
        .iter()
        .filter_map(|draw| match draw {
            SidebarDraw::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(labels.contains(&"指令"));
    assert!(labels.contains(&"建造"));
    assert!(labels.contains(&"Funds: ?"));
    assert!(labels.contains(&"选择目标"));
}

#[test]
fn sidebar_bounds_and_identity_do_not_depend_on_revision() {
    let c = compiled(HOUSE);
    let mut sidebar =
        Sidebar::new(SidebarConfig::compile("ui", HOUSE_UI, &c.rules, &c.symbols).unwrap());
    let request = sidebar.ui_request(HouseId(0), &[], None).unwrap();
    let packet = packet(&c, &request, vec![]);
    let layout = sidebar.layout(&packet, [800, 600], &[], &[], &[]);
    assert!(sidebar.contains([800, 600], [560.0, 0.0]));
    assert!(!sidebar.contains([800, 600], [800.0, 10.0]));
    assert_eq!(
        layout.identity_at([740.0, 10.0]),
        Some(SidebarHit::Panel(1))
    );
    sidebar.scroll(1);
    assert!(sidebar.contains([800, 600], [560.0, 0.0]));
    assert_eq!(
        layout.identity_at([740.0, 10.0]),
        Some(SidebarHit::Panel(1))
    );
    assert_eq!(
        sidebar.click(&layout, [740.0, 10.0]),
        SidebarAction::Consumed
    );
}

#[test]
fn unavailable_snapshot_preserves_sidebar_and_tab_navigation() {
    let c = compiled(HOUSE);
    let mut sidebar =
        Sidebar::new(SidebarConfig::compile("ui", HOUSE_UI, &c.rules, &c.symbols).unwrap());
    let initial = sidebar.unavailable_layout([800, 600], 9);
    assert_eq!(initial.observer, u32::MAX);
    let request = sidebar.ui_request(HouseId(3), &[], None).unwrap();
    let packet = packet(&c, &request, vec![]);
    let healthy = sidebar.layout(&packet, [800, 600], &[], &[], &[]);
    let unavailable = sidebar.unavailable_layout([800, 600], 11);
    assert_eq!(unavailable.frame, 11);
    assert_eq!(unavailable.observer, 3);
    // Background and tabs use the same drawings as the healthy snapshot.
    assert_eq!(&healthy.draws[..5], &unavailable.draws[..5]);
    assert!(
        unavailable
            .draws
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text == "UI UNAVAILABLE"))
    );
    assert_eq!(unavailable.identity_at([565.0, 45.0]), None);
    assert_eq!(
        sidebar.click(&unavailable, [565.0, 45.0]),
        SidebarAction::Consumed
    );
    assert_eq!(
        unavailable.identity_at([740.0, 10.0]),
        Some(SidebarHit::Panel(1))
    );
    assert_eq!(
        sidebar.click(&unavailable, [740.0, 10.0]),
        SidebarAction::PanelChanged
    );
    assert_eq!(
        sidebar.click(&unavailable, [740.0, 10.0]),
        SidebarAction::Consumed
    );
    let next = sidebar.unavailable_layout([800, 600], 12);
    assert_eq!(next.identity_at([565.0, 10.0]), Some(SidebarHit::Panel(0)));
}

#[test]
fn status_area_limits_lines_and_clips_button_draws_and_hits() {
    let c = compiled(HOUSE);
    let mut sidebar =
        Sidebar::new(SidebarConfig::compile("ui", HOUSE_UI, &c.rules, &c.symbols).unwrap());
    let req = sidebar.ui_request(HouseId(0), &[], None).unwrap();
    let build = c.symbols.ability("BuildPlan").unwrap();
    let caster = Handle((1_u64 << 32) | 7);
    let mut p = packet(&c, &req, vec![]);
    p.queues.push(ProductionQueue {
        key: QueueKey::House {
            manager: req.house_managers[0].0,
        },
        capacity: 2,
        orders: vec![],
    });
    let layout = sidebar.layout(
        &p,
        [800, 112],
        &[(caster, build.0)],
        &[],
        &["GREEN = AVAILABLE", "RED = BLOCKED", "PREVIEW", "HIDDEN"],
    );
    assert!(
        layout.draws.iter().any(
            |draw| matches!(draw, SidebarDraw::Text { text, .. } if text == "GREEN = AVAILABLE")
        )
    );
    assert!(
        layout
            .draws
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text == "RED = BLOCKED"))
    );
    assert!(
        !layout
            .draws
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text == "HIDDEN"))
    );
    assert_eq!(
        sidebar.click(&layout, [565.0, 50.0]),
        SidebarAction::RequestAbility {
            caster,
            ability: build
        }
    );
    assert_eq!(layout.identity_at([565.0, 70.0]), None);
    assert_eq!(
        sidebar.click(&layout, [565.0, 70.0]),
        SidebarAction::Consumed
    );
}
