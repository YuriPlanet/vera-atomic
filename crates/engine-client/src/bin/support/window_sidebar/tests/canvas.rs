// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_client::ui_canvas::{CanvasConfig, Widget, layout::CanvasLayout};

#[test]
fn canvas_grids_share_panel_observation_and_keep_independent_scroll() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let rules = RuleLayerFile::read(&fixtures.join("sidebar-house.ini")).unwrap();
    let map = StaticMap::from_cells(
        (0..24)
            .flat_map(|y| {
                (0..24).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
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
    let mut session = DemoSession::from_map_with_layer(map, 1, Some(&rules)).unwrap();
    let host = &mut session.host;
    let mut sidebar = WindowSidebar::load(&fixtures.join("sidebar-house.ui.ini"), host).unwrap();
    let text = "[UiLayouts]\nDefault=Test\n[UiLayout:Test]\nRoots=Root\nWidth=800\nHeight=600\n\
        [UiRegion:Root]\nDock=Fill\nChildren=First,Second,Fixed\n\
        [UiWidget:First]\nType=SlotGrid\nPanel=Active\nCellSize=100,40\nColumns=1\nX=20\nY=20\nW=100\nH=40\n\
        [UiWidget:Second]\nType=SlotGrid\nPanel=Active\nCellSize=100,40\nColumns=1\nX=150\nY=20\nW=100\nH=40\n\
        [UiWidget:Fixed]\nType=SlotGrid\nPanel=Preview\nCellSize=100,40\nColumns=1\nX=280\nY=20\nW=100\nH=40\n";
    let config = CanvasConfig::compile("canvas.ini", text, host.symbols()).unwrap();
    let canvas = CanvasLayout::resolve(&config, [800, 600], 0).unwrap();
    let node = |name: &str| {
        config
            .nodes
            .iter()
            .find(|node| node.name == name && matches!(&node.widget, Widget::SlotGrid(_)))
            .unwrap()
            .id
    };
    let first = node("First");
    let second = node("Second");
    let fixed = node("Fixed");
    let selection = BTreeSet::new();
    let frame = host.snapshot();
    sidebar
        .refresh(host, &frame, &selection, [800, 600])
        .unwrap();
    sidebar
        .refresh_canvas_grids(host, &frame, &selection, &config, &canvas)
        .unwrap();
    assert!(sidebar.canvas_grids.contains_key(&fixed));
    let has_text = |id, expected: &str| {
        sidebar
            .canvas_grid_draws(id)
            .unwrap()
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text == expected))
    };
    assert!(has_text(first, "Build") && has_text(second, "Build"));
    sidebar.canvas_grid_scroll(first, 1);
    sidebar
        .refresh_canvas_grids(host, &frame, &selection, &config, &canvas)
        .unwrap();
    assert!(
        sidebar
            .canvas_grid_draws(first)
            .unwrap()
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text == "Mark Entity"))
    );
    assert!(
        sidebar
            .canvas_grid_draws(second)
            .unwrap()
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text == "Build"))
    );
    let other_selection = BTreeSet::from([frame
        .entities
        .iter()
        .find(|entity| entity.house == LOCAL_HOUSE.0)
        .unwrap()
        .handle]);
    assert!(
        sidebar
            .canvas_grid_hit(second, [160.0, 30.0], false, frame.frame, &other_selection)
            .is_none()
    );
    assert!(
        sidebar
            .canvas_grid_click(second, [160.0, 30.0], false, host, &other_selection, false)
            .is_empty()
    );
    let panel = sidebar.panel_info()[1].id;
    assert!(sidebar.set_active_panel(panel));
    assert!(
        sidebar
            .canvas_grid_hit(second, [160.0, 30.0], false, frame.frame, &selection)
            .is_none()
    );
}
