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
        .refresh_canvas_grids(
            host,
            &frame,
            &selection,
            &config,
            &canvas,
            &mut Default::default(),
        )
        .unwrap();
    assert!(sidebar.canvas_grids.contains_key(&fixed));
    let fixed_panel = match &config.node(fixed).unwrap().widget {
        Widget::SlotGrid(grid) => match &grid.panel {
            engine_client::ui_canvas::PanelRef::Named(panel) => panel.id.unwrap(),
            _ => panic!("expected fixed panel"),
        },
        _ => panic!("expected grid"),
    };
    let cached = sidebar
        .canvas_snapshot
        .as_mut()
        .unwrap()
        .observations
        .get_mut(&fixed_panel)
        .unwrap();
    cached.packet.frame = frame.frame + 500;
    sidebar
        .refresh_canvas_grids(
            host,
            &frame,
            &selection,
            &config,
            &canvas,
            &mut Default::default(),
        )
        .unwrap();
    assert_eq!(
        sidebar.canvas_snapshot.as_ref().unwrap().observations[&fixed_panel]
            .packet
            .frame,
        frame.frame + 500,
        "a redraw of one logical frame reuses fixed-panel observations"
    );
    sidebar
        .canvas_snapshot
        .as_mut()
        .unwrap()
        .observations
        .get_mut(&fixed_panel)
        .unwrap()
        .packet
        .frame = frame.frame;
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
        .refresh_canvas_grids(
            host,
            &frame,
            &selection,
            &config,
            &canvas,
            &mut Default::default(),
        )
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
    let original_panel = sidebar.active_panel();
    let other_panel = sidebar.panel_info()[1].id;
    sidebar.canvas_grids.get_mut(&fixed).unwrap().scroll_rows = 3;
    assert!(sidebar.set_active_panel(other_panel));
    assert!(sidebar.set_active_panel(original_panel));
    assert_eq!(sidebar.canvas_grids[&first].scroll_rows, 0);
    assert_eq!(sidebar.canvas_grids[&fixed].scroll_rows, 3);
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
    sidebar
        .refresh_canvas_grids(
            host,
            &frame,
            &selection,
            &config,
            &canvas,
            &mut Default::default(),
        )
        .unwrap();
    assert_eq!(sidebar.canvas_grids[&first].scroll_rows, 0);

    assert!(sidebar.set_active_panel(original_panel));
    sidebar
        .refresh_canvas(host, &frame, &selection, [800, 600])
        .unwrap();
    sidebar
        .refresh_canvas_grids(
            host,
            &frame,
            &selection,
            &config,
            &canvas,
            &mut Default::default(),
        )
        .unwrap();
    let point = [30.0, 30.0];
    sidebar.commit_canvas_presented(&selection);
    let displayed = sidebar
        .presented_grid_hit(first, point, false, &selection)
        .expect("visible build button");
    host.step(&[]).unwrap();
    assert_eq!(
        sidebar.presented_grid_hit(first, point, false, &selection),
        Some(displayed)
    );
    sidebar.preview = frame
        .entities
        .iter()
        .find_map(|entity| EntityId::from_wire(entity.handle.0));
    assert!(sidebar.preview.is_some());
    assert!(
        !sidebar
            .fresh_grid_click(first, point, false, host, &selection, displayed, false)
            .is_empty()
    );
    assert!(
        sidebar.preview.is_none(),
        "a validated production request clears the previous preview"
    );
    let current = host.snapshot();
    sidebar
        .refresh_canvas(host, &current, &selection, [800, 600])
        .unwrap();
    sidebar.canvas_grid_scroll(first, 1);
    sidebar
        .refresh_canvas_grids(
            host,
            &current,
            &selection,
            &config,
            &canvas,
            &mut Default::default(),
        )
        .unwrap();
    assert_eq!(
        sidebar.canvas_snapshot.as_ref().unwrap().observations[&fixed_panel]
            .packet
            .frame,
        current.frame
    );
    assert_eq!(
        sidebar.presented_grid_hit(first, point, false, &selection),
        Some(displayed),
        "a dropped redraw must not replace the presented identity"
    );
    sidebar.commit_canvas_presented(&selection);
    assert_ne!(
        sidebar.presented_grid_hit(first, point, false, &selection),
        Some(displayed)
    );
}

#[test]
fn completed_blueprint_remains_clickable_after_factory_power_is_lost() {
    use engine_client::sidebar::{SidebarAction, SidebarHit};
    use engine_sim::{Command, ScopeTarget};
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let source = std::fs::read_to_string(fixtures.join("sidebar-house.ini"))
        .unwrap()
        .replace("\r\n", "\n");
    let source = source.replace(
        "[UiButton:BuildPlanButton]\n",
        "[UiButton:BuildPlanButton]\nEnabledCondition=Cond_CounterGTE(OwnerHouse,Funds,50)\n",
    );
    let rules = RuleLayerFile::new("power-ready.ini".into(), source);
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
    let caster = host
        .sim()
        .entities()
        .find(|&id| host.sim().owner(id) == Some(LOCAL_HOUSE))
        .unwrap();
    let build = host.symbols().ability("BuildPlan").unwrap();
    host.step(&[Command::RequestAbility {
        house: LOCAL_HOUSE,
        caster,
        ability: build,
    }])
    .unwrap();
    for _ in 0..60 {
        if host
            .snapshot()
            .entities
            .iter()
            .any(|entity| entity.blueprint_pending)
        {
            break;
        }
        host.step(&[]).unwrap();
    }
    let frame = host.snapshot();
    assert!(
        frame.entities.iter().any(|entity| entity.blueprint_pending),
        "production must complete before testing the redirect"
    );
    let text = "[UiLayouts]\nDefault=Test\n[UiLayout:Test]\nRoots=Grid\n[UiWidget:Grid]\nType=SlotGrid\nPanel=Active\nCellSize=100,40\nColumns=1\nW=100\nH=40\n";
    let config = CanvasConfig::compile("power-ready-ui.ini", text, host.symbols()).unwrap();
    let canvas = CanvasLayout::resolve(&config, [800, 600], 0).unwrap();
    let grid = config.nodes[0].id;
    let selection = BTreeSet::new();
    sidebar
        .refresh_canvas(host, &frame, &selection, [800, 600])
        .unwrap();
    sidebar
        .refresh_canvas_grids(
            host,
            &frame,
            &selection,
            &config,
            &canvas,
            &mut Default::default(),
        )
        .unwrap();
    sidebar.commit_canvas_presented(&selection);
    let point = [10.0, 10.0];
    let hit = sidebar
        .presented_grid_hit(grid, point, false, &selection)
        .unwrap();
    assert!(matches!(
        hit,
        SidebarHit::Button(SidebarAction::PreviewBlueprint { .. })
    ));
    let funds = host.symbols().counter("Funds").unwrap();
    let balance = host
        .sim()
        .counter(ScopeTarget::House(LOCAL_HOUSE), funds)
        .unwrap();
    host.step(&[Command::AddCounter {
        target: ScopeTarget::House(LOCAL_HOUSE),
        counter: funds,
        delta: -balance,
    }])
    .unwrap();
    assert!(
        sidebar
            .fresh_grid_click(grid, point, false, host, &selection, hit, false)
            .is_empty()
    );
    assert!(
        sidebar.preview.is_some(),
        "the already-ready blueprint must enter preview without a new factory admission"
    );
}
