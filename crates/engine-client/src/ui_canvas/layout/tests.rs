// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::ui_canvas::{Geometry, Layout, PanelRef};

#[test]
fn minimap_content_insets_keep_frame_and_click_area_separate() {
    use crate::ui_canvas::{Minimap, layout::contains};
    let frame = [100.0, 50.0, 268.0, 160.0];
    let mut map = Minimap {
        disabled_when: None,
        mask: None,
        content_insets: [0; 4],
    };
    assert_eq!(map.content_rect(frame, 1.0), frame);
    map.content_insets = [16, 1, 12, 1];
    let content = map.content_rect(frame, 1.0);
    assert_eq!(content, [116.0, 51.0, 256.0, 159.0]);
    assert!(!contains(content, [115.0, 80.0]));
    assert!(contains(content, [116.0, 80.0]));
    assert!(!contains(content, [256.0, 80.0]));
    assert_eq!(
        map.content_rect([0.0, 0.0, 336.0, 220.0], 2.0),
        [32.0, 2.0, 312.0, 218.0]
    );
    map.content_insets = [500; 4];
    let empty = map.content_rect(frame, 1.0);
    assert_eq!(empty, [268.0, 160.0, 268.0, 160.0]);
    assert!(!contains(empty, [268.0, 160.0]));
}
use std::collections::BTreeMap;

fn node(id: u32, dock: Dock, width: Length, height: Length) -> Node {
    Node {
        id: NodeId(id),
        name: format!("N{id}"),
        kind: NodeKind::Container,
        geometry: Geometry {
            dock,
            anchor: Anchor::TopLeft,
            x: 0,
            y: 0,
            width,
            height,
            flow: Flow::None,
            gap: 0,
            padding: [0; 4],
            clip: true,
            floating: false,
            z: 0,
            after_grid: None,
            after_grid_reserve: None,
        },
        children: Vec::new(),
        visible_when: None,
        timer_status: None,
        transition_ticks: 0,
        pulse_ticks: 0,
        online_frame: None,
        optional: false,
        widget: Widget::Container,
    }
}

fn config(nodes: Vec<Node>, roots: Vec<NodeId>) -> CanvasConfig {
    CanvasConfig {
        display: Default::default(),
        fonts: Default::default(),
        match_end: None,
        flags: Default::default(),
        world_height: 720,
        comms: Default::default(),
        source: String::new(),
        node_locations: Vec::new(),
        nodes,
        images: BTreeMap::new(),
        layouts: BTreeMap::from([(
            "Default".into(),
            Layout {
                dialog: Default::default(),
                roots,
                base_size: [800, 600],
            },
        )]),
        side_layouts: BTreeMap::new(),
        default_layout: Some("Default".into()),
        scale_mode: ScaleMode::Fixed,
        fixed_scale_percent: 100,
        integer_min_viewport: None,
    }
}

#[test]
fn sidebar_precedes_bar_and_tactical_even_if_field_is_listed_first() {
    let mut field = node(0, Dock::Fill, Length::Fill, Length::Fill);
    field.kind = NodeKind::Region(RegionRole::Tactical);
    let side = node(1, Dock::Right, Length::Px(168), Length::Fill);
    let bar = node(2, Dock::Bottom, Length::Fill, Length::Px(32));
    let c = config(
        vec![field, side, bar],
        vec![NodeId(0), NodeId(1), NodeId(2)],
    );
    let layout = CanvasLayout::resolve(&c, [800, 600], 0).unwrap();
    assert_eq!(
        layout.node(NodeId(1)).unwrap().rect,
        [632.0, 0.0, 800.0, 600.0]
    );
    assert_eq!(
        layout.node(NodeId(2)).unwrap().rect,
        [0.0, 568.0, 632.0, 600.0]
    );
    assert_eq!(layout.tactical, [0.0, 0.0, 632.0, 568.0]);
    assert!(!contains(layout.tactical, [632.0, 100.0]));
    assert!(contains(
        layout.node(NodeId(1)).unwrap().clip,
        [632.0, 100.0]
    ));
}

#[test]
fn default_fit_has_one_shared_pixel_boundary_for_drawing_and_input() {
    let (layout, side) = default_fit_fixture();
    assert_eq!(layout.tactical[2], 561.0);
    assert_eq!(layout.node(side).unwrap().rect[0], 561.0);
    assert!(contains(layout.tactical, [560.5, 100.0]));
    assert!(!contains(layout.tactical, [561.0, 100.0]));
    assert_eq!(layout.hit([561.0, 100.0], |id| id == side), Some(side));
}

pub(crate) fn default_fit_fixture() -> (CanvasLayout, NodeId) {
    let rules =
        engine_schema::compile_ini("demo.ini", include_str!("../../app/session/demo.ini")).unwrap();
    let config = CanvasConfig::compile(
        "modern.ini",
        include_str!("../../window/hud/ui-modern-default.ini"),
        &rules.symbols,
    )
    .unwrap();
    let layout = CanvasLayout::resolve(&config, [800, 598], 0).unwrap();
    let side = config
        .nodes
        .iter()
        .find(|node| node.name == "Side")
        .unwrap()
        .id;
    (layout, side)
}

#[test]
fn authored_ini_resolves_docks_and_grid_without_code_authored_geometry() {
    let input = "\
[UiLayouts]\nDefault=Test\nScaleMode=Fixed\n\
[UiLayout:Test]\nRoots=Field,Side,Bar\nWidth=800\nHeight=600\n\
[UiRegion:Field]\nType=Tactical\nDock=Fill\n\
[UiRegion:Side]\nDock=Right\nW=168\nH=Fill\nChildren=Grid\n\
[UiRegion:Bar]\nDock=Bottom\nW=Fill\nH=32\n\
[UiWidget:Grid]\nType=SlotGrid\nPanel=Active\nW=168\nH=101\nOrigin=22,1\nCellSize=60,48\nColumns=2\nPitchX=63\nPitchY=50\n";
    let symbols = engine_schema::compile_ini("rules.ini", "[Entity:Unit]\n")
        .unwrap()
        .symbols;
    let c = CanvasConfig::compile("ui.ini", input, &symbols).unwrap();
    let Widget::SlotGrid(grid) = &c
        .nodes
        .iter()
        .find(|node| node.name == "Grid")
        .unwrap()
        .widget
    else {
        panic!()
    };
    assert_eq!(grid.accent_color, [255; 4]);
    let themed = format!("{input}AccentColor=164,210,255,255\n");
    let themed = CanvasConfig::compile("ui.ini", &themed, &symbols).unwrap();
    let Widget::SlotGrid(grid) = &themed
        .nodes
        .iter()
        .find(|node| node.name == "Grid")
        .unwrap()
        .widget
    else {
        panic!()
    };
    assert_eq!(grid.accent_color, [164, 210, 255, 255]);
    for invalid in ["1,2,3", "1,2,3,256", "r,0,0,1"] {
        let bad = format!("{input}AccentColor={invalid}\n");
        assert!(CanvasConfig::compile("ui.ini", &bad, &symbols).is_err());
    }
    let layout = CanvasLayout::resolve(&c, [800, 600], 0).unwrap();
    assert_eq!(layout.tactical, [0.0, 0.0, 632.0, 568.0]);
    let id = c.nodes.iter().find(|node| node.name == "Grid").unwrap().id;
    let grid = layout.node(id).unwrap();
    assert_eq!(grid.grid.unwrap().full_rows, 2);
    assert_eq!(grid.slots[0].rect, [654.0, 1.0, 714.0, 49.0]);
    assert_eq!(grid.slots[1].rect, [717.0, 1.0, 777.0, 49.0]);
}

#[test]
fn clipped_grid_keeps_complete_later_rows_and_page_indices() {
    let input = "\
[UiLayouts]\nDefault=Test\nScaleMode=Fixed\n\
[UiLayout:Test]\nRoots=Parent\nWidth=800\nHeight=600\n\
[UiContainer:Parent]\nW=168\nH=200\nClip=yes\nChildren=Grid\n\
[UiWidget:Grid]\nType=SlotGrid\nPanel=Active\nY=-24\nW=168\nH=200\nCellSize=60,48\nColumns=2\nPitchX=63\nPitchY=50\n";
    let symbols = engine_schema::compile_ini("rules.ini", "[Entity:Unit]\n")
        .unwrap()
        .symbols;
    let config = CanvasConfig::compile("ui.ini", input, &symbols).unwrap();
    let layout = CanvasLayout::resolve(&config, [800, 600], 0).unwrap();
    let id = config
        .nodes
        .iter()
        .find(|node| node.name == "Grid")
        .unwrap()
        .id;
    let grid = layout.node(id).unwrap();
    assert_eq!(grid.grid.unwrap().first_row, 1);
    assert_eq!(grid.grid.unwrap().full_rows, 3);
    assert_eq!(grid.grid.unwrap().last_row_bottom, 176.0);
    assert_eq!(grid.slots.len(), 6);
    for (row, y) in [26.0, 76.0, 126.0].into_iter().enumerate() {
        assert_eq!(grid.slots[row * 2].index, (row * 2) as u16);
        assert_eq!(grid.slots[row * 2].rect, [0.0, y, 60.0, y + 48.0]);
        assert_eq!(layout.hit_slot(id, [1.0, y + 1.0]), Some((row * 2) as u16));
    }
    assert_eq!(layout.hit_slot(id, [1.0, 1.0]), None);

    let with_footer = input
        .replace("Children=Grid", "Children=Grid,Footer")
        .replace("Y=-24\nW=168\nH=200", "Y=-24\nW=168\nH=250")
        + "[UiWidget:Footer]\nType=Image\nFallbackColor=1,2,3,255\nAfterGrid=Grid\nW=168\nH=10\n";
    let config = CanvasConfig::compile("ui.ini", &with_footer, &symbols).unwrap();
    let layout = CanvasLayout::resolve(&config, [800, 600], 0).unwrap();
    let footer = config
        .nodes
        .iter()
        .find(|node| node.name == "Footer")
        .unwrap();
    assert_eq!(
        layout.node(footer.id).unwrap().rect,
        [0.0, 176.0, 168.0, 186.0]
    );
}

#[test]
fn shipped_yr_ini_fits_offsets_and_reserves_footer_at_multiple_scales() {
    let symbols =
        engine_schema::compile_ini("demo.ini", include_str!("../../app/session/demo.ini"))
            .unwrap()
            .symbols;
    let config = CanvasConfig::compile(
        "ui-yr-classic.ini",
        include_str!("../../window/hud/ui-yr-classic.ini"),
        &symbols,
    )
    .unwrap();
    for (side, prefix, pitch) in [(0, "Allied", 63.0), (1, "Soviet", 64.0), (2, "Yuri", 64.0)] {
        let find = |name: &str| {
            config
                .nodes
                .iter()
                .find(|node| node.name == name)
                .unwrap()
                .id
        };
        let grid = find(&format!("{prefix}Slots"));
        let footer = find(&format!("{prefix}FooterArt"));
        let side_node = find(&format!("{prefix}Side"));
        let funds = find(&format!("{prefix}Funds"));
        let repair = find(&format!("{prefix}RepairBtn"));
        for viewport in [[800, 600], [1200, 900], [400, 300], [997, 733]] {
            let layout = CanvasLayout::resolve(&config, viewport, side).unwrap();
            let side_rect = layout.node(side_node).unwrap().rect;
            let grid = layout.node(grid).unwrap();
            let footer = layout.node(footer).unwrap();
            let scale = layout.scale;
            let funds_y = layout.node(funds).unwrap().rect[1];
            let repair_y = layout.node(repair).unwrap().rect[1];
            assert!((funds_y - side_rect[1] - 2.0 * scale).abs() < 0.01);
            let authored_repair_y = if side == 0 { 166.0 } else { 165.0 };
            assert!((repair_y - side_rect[1] - authored_repair_y * scale).abs() < 0.01);
            assert!((side_rect[2] - side_rect[0] - 168.0 * scale).abs() < 0.01);
            assert!((grid.rect[1] - (side_rect[1] + 227.0 * scale)).abs() < 0.01);
            assert!((grid.rect[3] - side_rect[3]).abs() < 0.01);
            if grid.grid.unwrap().full_rows > 0 {
                assert!((grid.slots[0].rect[0] - side_rect[0] - 22.0 * scale).abs() < 0.01);
                assert!(
                    (grid.slots[1].rect[0] - grid.slots[0].rect[0] - pitch * scale).abs() < 0.01
                );
            } else {
                assert!(grid.slots.is_empty());
            }
            assert!((footer.rect[1] - grid.grid.unwrap().last_row_bottom).abs() < 0.01);
            assert!(footer.rect[3] <= side_rect[3] + 0.01);
            assert!(
                grid.slots
                    .iter()
                    .all(|slot| slot.clip[3] <= footer.rect[1] + 0.01)
            );
        }
    }
}

#[test]
fn floating_clipping_visibility_and_stable_reverse_hit() {
    let mut side = node(0, Dock::Right, Length::Px(168), Length::Fill);
    side.geometry.floating = true;
    side.children = vec![NodeId(1), NodeId(2)];
    let mut first = node(1, Dock::None, Length::Px(100), Length::Px(30));
    first.geometry.x = 100;
    let mut second = first.clone();
    second.id = NodeId(2);
    second.name = "second".into();
    second.geometry.z = 1;
    let c = config(vec![side, first, second], vec![NodeId(0)]);
    let layout = CanvasLayout::resolve(&c, [800, 600], 0).unwrap();
    assert_eq!(layout.tactical, [0.0, 0.0, 800.0, 600.0]);
    assert_eq!(
        layout.hit([750.0, 10.0], |id| id != NodeId(0)),
        Some(NodeId(2))
    );
    assert_eq!(layout.hit([801.0, 10.0], |_| true), None);
    let hidden = CanvasLayout::resolve_filtered(&c, [800, 600], 0, |id| id != NodeId(2)).unwrap();
    assert_eq!(
        hidden.hit([750.0, 10.0], |id| id != NodeId(0)),
        Some(NodeId(1))
    );
}

#[test]
fn floating_side_uses_full_parent_and_does_not_shrink_the_bar() {
    let bar = node(0, Dock::Bottom, Length::Fill, Length::Px(32));
    let mut side = node(1, Dock::Right, Length::Px(168), Length::Fill);
    side.geometry.floating = true;
    let mut overlay = node(2, Dock::None, Length::Px(320), Length::Px(240));
    overlay.geometry.floating = true;
    overlay.geometry.anchor = Anchor::Center;
    let mut field = node(3, Dock::Fill, Length::Fill, Length::Fill);
    field.kind = NodeKind::Region(RegionRole::Tactical);
    let c = config(
        vec![bar, side, overlay, field],
        (0..4).map(NodeId).collect(),
    );
    let layout = CanvasLayout::resolve(&c, [800, 600], 0).unwrap();
    assert_eq!(
        layout.node(NodeId(0)).unwrap().rect,
        [0.0, 568.0, 800.0, 600.0]
    );
    assert_eq!(
        layout.node(NodeId(1)).unwrap().rect,
        [632.0, 0.0, 800.0, 600.0]
    );
    assert_eq!(
        layout.node(NodeId(2)).unwrap().rect,
        [240.0, 180.0, 560.0, 420.0]
    );
    assert_eq!(layout.tactical, [0.0, 0.0, 800.0, 568.0]);
}

#[test]
fn modal_parent_stacks_above_other_subtrees_and_its_child() {
    let mut background = node(0, Dock::Fill, Length::Fill, Length::Fill);
    background.children = vec![NodeId(1)];
    let mut high_child = node(1, Dock::Fill, Length::Fill, Length::Fill);
    high_child.geometry.z = 500;
    let mut modal = node(2, Dock::Fill, Length::Fill, Length::Fill);
    modal.geometry.z = 100;
    modal.geometry.floating = true;
    modal.children = vec![NodeId(3)];
    let mut button = node(3, Dock::None, Length::Px(40), Length::Px(40));
    button.geometry.z = -100;
    let c = config(
        vec![background, high_child, modal, button],
        vec![NodeId(0), NodeId(2)],
    );
    let layout = CanvasLayout::resolve(&c, [800, 600], 0).unwrap();
    assert_eq!(
        layout.nodes.iter().map(|item| item.id).collect::<Vec<_>>(),
        vec![NodeId(0), NodeId(1), NodeId(2), NodeId(3)]
    );
    assert_eq!(layout.hit([10.0, 10.0], |_| true), Some(NodeId(3)));
    assert_eq!(layout.hit([100.0, 100.0], |_| true), Some(NodeId(2)));
}

#[test]
fn native_slot_grid_and_scaled_hits_share_geometry() {
    for (pitch, side) in [(63, 0), (64, 1)] {
        let mut grid = node(0, Dock::Right, Length::Px(168), Length::Px(101));
        grid.widget = Widget::SlotGrid(Box::new(SlotGrid {
            panel: PanelRef::Active,
            origin: [22, 1],
            cell_size: [60, 48],
            columns: 2,
            pitch: [pitch, 50],
            max_slots: 100,
            accent_color: [255; 4],
            clock_overlay: None,
            disabled_overlay: None,
            hold_badge: None,
            row_chrome: None,
            rail: None,
        }));
        let mut c = config(vec![grid], vec![NodeId(0)]);
        c.fixed_scale_percent = 150;
        let layout = CanvasLayout::resolve(&c, [1200, 900], side).unwrap();
        let placed = layout.node(NodeId(0)).unwrap();
        assert_eq!(placed.slots.len(), 4);
        assert_eq!(placed.grid.unwrap().full_rows, 2);
        let (a, b) = (&placed.slots[0], &placed.slots[1]);
        assert_eq!(b.rect[0] - a.rect[0], (pitch as f32 * 1.5).round());
        let point = [(a.rect[0] + a.rect[2]) / 2.0, (a.rect[1] + a.rect[3]) / 2.0];
        assert_eq!(layout.hit_slot(NodeId(0), point), Some(0));
        let logical = layout.screen_to_logical(point);
        assert_eq!(logical[0] * layout.scale, point[0]);
        assert_eq!(logical[1] * layout.scale, point[1]);
        assert_eq!(layout.hit_slot(NodeId(0), [a.rect[2], point[1]]), None);
    }
}

#[test]
fn footer_follows_grid_complete_rows_even_when_declared_first() {
    let mut parent = node(0, Dock::Right, Length::Px(168), Length::Fill);
    parent.children = vec![NodeId(2), NodeId(1)];
    let mut grid = node(1, Dock::None, Length::Px(168), Length::Px(160));
    grid.widget = Widget::SlotGrid(Box::new(SlotGrid {
        panel: PanelRef::Active,
        origin: [22, 1],
        cell_size: [60, 48],
        columns: 2,
        pitch: [63, 50],
        max_slots: 100,
        accent_color: [255; 4],
        clock_overlay: None,
        disabled_overlay: None,
        hold_badge: None,
        row_chrome: None,
        rail: None,
    }));
    let mut footer = node(2, Dock::None, Length::Px(168), Length::Px(20));
    footer.geometry.after_grid = Some(NodeId(1));
    footer.geometry.y = 7;
    let c = config(vec![parent, grid, footer], vec![NodeId(0)]);
    let layout = CanvasLayout::resolve(&c, [800, 600], 0).unwrap();
    assert_eq!(layout.node(NodeId(1)).unwrap().grid.unwrap().full_rows, 2);
    assert_eq!(
        layout.node(NodeId(2)).unwrap().rect,
        [632.0, 107.0, 800.0, 127.0]
    );
    assert_eq!(
        layout.nodes.iter().map(|n| n.id).collect::<Vec<_>>(),
        vec![NodeId(0), NodeId(2), NodeId(1)]
    );
    let hidden = CanvasLayout::resolve_filtered(&c, [800, 600], 0, |id| id != NodeId(2)).unwrap();
    assert_eq!(hidden.node(NodeId(1)).unwrap().grid.unwrap().full_rows, 3);
}

#[test]
fn fill_after_grid_stops_at_the_parent_bottom() {
    let mut parent = node(0, Dock::Right, Length::Px(168), Length::Fill);
    parent.children = vec![NodeId(1), NodeId(2)];
    let mut grid = node(1, Dock::None, Length::Px(168), Length::Px(160));
    grid.widget = Widget::SlotGrid(Box::new(SlotGrid {
        panel: PanelRef::Active,
        origin: [22, 1],
        cell_size: [60, 48],
        columns: 2,
        pitch: [63, 50],
        max_slots: 100,
        accent_color: [255; 4],
        clock_overlay: None,
        disabled_overlay: None,
        hold_badge: None,
        row_chrome: None,
        rail: None,
    }));
    let mut tail = node(2, Dock::None, Length::Px(168), Length::Fill);
    tail.geometry.after_grid = Some(NodeId(1));
    tail.geometry.y = 7;
    let c = config(vec![parent, grid, tail], vec![NodeId(0)]);
    let layout = CanvasLayout::resolve(&c, [800, 600], 0).unwrap();
    assert_eq!(layout.node(NodeId(1)).unwrap().grid.unwrap().full_rows, 3);
    assert_eq!(
        layout.node(NodeId(2)).unwrap().rect,
        [632.0, 157.0, 800.0, 600.0]
    );
}

#[test]
fn flow_wraps_inside_padding_and_scale_modes_handle_small_viewports() {
    let mut parent = node(0, Dock::Fill, Length::Fill, Length::Fill);
    parent.geometry.flow = Flow::Row;
    parent.geometry.padding = [4, 4, 4, 4];
    parent.geometry.gap = 2;
    parent.children = vec![NodeId(1), NodeId(2), NodeId(3)];
    let children = (1..=3).map(|id| node(id, Dock::None, Length::Px(30), Length::Px(10)));
    let mut c = config(
        std::iter::once(parent).chain(children).collect(),
        vec![NodeId(0)],
    );
    let layout = CanvasLayout::resolve(&c, [69, 50], 0).unwrap();
    assert_eq!(layout.node(NodeId(1)).unwrap().rect, [4.0, 4.0, 34.0, 14.0]);
    assert_eq!(
        layout.node(NodeId(2)).unwrap().rect,
        [4.0, 16.0, 34.0, 26.0]
    );
    c.scale_mode = ScaleMode::Fit;
    assert_eq!(CanvasLayout::resolve(&c, [400, 300], 0).unwrap().scale, 0.5);
    c.scale_mode = ScaleMode::Integer;
    assert_eq!(CanvasLayout::resolve(&c, [400, 300], 0).unwrap().scale, 1.0);
    assert!(CanvasLayout::resolve(&c, [0, 300], 0).is_none());
    c.integer_min_viewport = Some([420, 360]);
    assert!(
        (CanvasLayout::resolve(&c, [320, 200], 0).unwrap().scale - 200.0 / 360.0).abs() < 0.0001
    );
    assert!((CanvasLayout::resolve(&c, [210, 480], 0).unwrap().scale - 0.5).abs() < 0.0001);
    assert_eq!(CanvasLayout::resolve(&c, [640, 480], 0).unwrap().scale, 1.0);
    assert_eq!(
        CanvasLayout::resolve(&c, [1600, 1200], 0).unwrap().scale,
        2.0
    );
}

#[test]
fn all_nine_anchors_and_column_grid_flow_are_explicit() {
    for (anchor, expected) in [
        (Anchor::TopLeft, [0.0, 0.0]),
        (Anchor::Top, [40.0, 0.0]),
        (Anchor::TopRight, [80.0, 0.0]),
        (Anchor::Left, [0.0, 45.0]),
        (Anchor::Center, [40.0, 45.0]),
        (Anchor::Right, [80.0, 45.0]),
        (Anchor::BottomLeft, [0.0, 90.0]),
        (Anchor::Bottom, [40.0, 90.0]),
        (Anchor::BottomRight, [80.0, 90.0]),
    ] {
        let mut n = node(0, Dock::None, Length::Px(20), Length::Px(10));
        n.geometry.anchor = anchor;
        let c = config(vec![n], vec![NodeId(0)]);
        let rect = CanvasLayout::resolve(&c, [100, 100], 0)
            .unwrap()
            .node(NodeId(0))
            .unwrap()
            .rect;
        assert_eq!([rect[0], rect[1]], expected, "{anchor:?}");
    }
    let mut parent = node(0, Dock::Fill, Length::Fill, Length::Fill);
    parent.geometry.flow = Flow::Column;
    parent.geometry.gap = 2;
    parent.children = vec![NodeId(1), NodeId(2), NodeId(3)];
    let children = (1..=3).map(|id| node(id, Dock::None, Length::Px(20), Length::Px(12)));
    let mut c = config(
        std::iter::once(parent).chain(children).collect(),
        vec![NodeId(0)],
    );
    let column = CanvasLayout::resolve(&c, [100, 25], 0).unwrap();
    assert_eq!(
        column.node(NodeId(2)).unwrap().rect,
        [22.0, 0.0, 42.0, 12.0]
    );
    c.nodes[0].geometry.flow = Flow::Grid { columns: 2 };
    let grid = CanvasLayout::resolve(&c, [100, 50], 0).unwrap();
    assert_eq!(grid.node(NodeId(1)).unwrap().rect, [0.0, 0.0, 20.0, 12.0]);
    assert_eq!(grid.node(NodeId(2)).unwrap().rect, [22.0, 0.0, 42.0, 12.0]);
    assert_eq!(grid.node(NodeId(3)).unwrap().rect, [0.0, 14.0, 20.0, 26.0]);
}
