// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::ui_canvas::{CanvasConfig, Widget, layout::CanvasLayout};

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
    let mut session = ScenarioSession::from_map_with_layer(map, 1, Some(&rules)).unwrap();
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
            crate::ui_canvas::PanelRef::Named(panel) => sidebar.panel_id(panel).unwrap(),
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
        .unwrap()
        .as_mut()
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
            .as_ref()
            .unwrap()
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
        .as_mut()
        .unwrap()
        .packet
        .frame = frame.frame;
    // A budget-exhausted panel must stay unavailable for every grid and redraw
    // in the same context, even if a fresh observation would now succeed.
    sidebar
        .canvas_snapshot
        .as_mut()
        .unwrap()
        .observations
        .insert(fixed_panel, None);
    for _ in 0..2 {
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
        assert!(sidebar.canvas_snapshot.as_ref().unwrap().observations[&fixed_panel].is_none());
        assert!(sidebar.canvas_grid_draws(fixed).is_none());
    }
    let original_panel = sidebar.active_panel();
    sidebar
        .canvas_snapshot
        .as_mut()
        .unwrap()
        .observations
        .get_mut(&original_panel)
        .unwrap()
        .as_mut()
        .unwrap()
        .packet
        .frame = frame.frame + 500;
    sidebar.commit_canvas_presented(&selection);
    assert!(
        sidebar
            .presented_grid_hit(first, [30.0, 30.0], false, &selection)
            .is_some()
    );
    assert!(sidebar.set_active_panel(fixed_panel));
    assert!(
        sidebar
            .presented_grid_hit(first, [30.0, 30.0], false, &selection)
            .is_none()
    );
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
    assert!(sidebar.canvas_snapshot.as_ref().unwrap().observations[&fixed_panel].is_none());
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
    let cached = &sidebar.canvas_snapshot.as_ref().unwrap().observations;
    assert!(
        cached[&fixed_panel].is_none(),
        "fixed-panel failure survives same-frame switches"
    );
    assert_eq!(
        cached[&original_panel].as_ref().unwrap().packet.frame,
        frame.frame + 500,
        "the old active-panel observation is reused too"
    );
    let changed_selection = BTreeSet::from([frame
        .entities
        .iter()
        .find(|entity| entity.identity.controlled_by(LOCAL_HOUSE.0))
        .unwrap()
        .handle]);
    sidebar
        .refresh_canvas(host, &frame, &changed_selection, [800, 600])
        .unwrap();
    sidebar
        .refresh_canvas_grids(
            host,
            &frame,
            &changed_selection,
            &config,
            &canvas,
            &mut Default::default(),
        )
        .unwrap();
    assert!(
        sidebar.canvas_snapshot.as_ref().unwrap().observations[&fixed_panel].is_some(),
        "a changed context retries"
    );
    sidebar.canvas_snapshot = None;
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
    assert!(sidebar.canvas_snapshot.as_ref().unwrap().observations[&fixed_panel].is_some());

    // The active-panel observation uses the same negative cache and handoff.
    let active_panel = sidebar.active_panel();
    sidebar
        .canvas_snapshot
        .as_mut()
        .unwrap()
        .observations
        .insert(active_panel, None);
    sidebar.feedback = Some((frame.frame, Feedback::OrderRejected));
    sidebar
        .refresh_canvas(host, &frame, &selection, [900, 650])
        .unwrap();
    assert!(sidebar.canvas_snapshot.as_ref().unwrap().observations[&active_panel].is_none());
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
        sidebar.canvas_snapshot.as_ref().unwrap().observations[&active_panel].is_none()
            && sidebar.canvas_grid_draws(first).is_none()
    );
    sidebar.canvas_snapshot = None;
    sidebar.invalidate_canvas();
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
    assert!(
        sidebar.canvas_snapshot.as_ref().unwrap().observations[&active_panel].is_some()
            && sidebar.canvas_grid_draws(first).is_some()
    );
    let has_text = |id, expected: &str| {
        sidebar
            .canvas_grid_draws(id)
            .unwrap()
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text == expected))
    };
    assert!(has_text(first, "Build") && has_text(second, "Build"));
    assert!(!sidebar.canvas_grid_can_scroll(first, -1));
    assert!(sidebar.canvas_grid_can_scroll(first, 1));
    sidebar.canvas_grid_scroll(first, 1);
    sidebar.canvas_grid_scroll(first, 1);
    assert!(
        !sidebar.canvas_grid_can_scroll(first, 1),
        "two inputs before redraw reach the end"
    );
    assert!(sidebar.canvas_grid_can_scroll(first, -1));
    sidebar.canvas_grid_scroll(first, -1);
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
        .find(|entity| entity.identity.controlled_by(LOCAL_HOUSE.0))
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
            .as_ref()
            .unwrap()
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
    use crate::sidebar::{SidebarAction, SidebarHit};
    use engine_sim::{Command, ScopeTarget};
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let source = std::fs::read_to_string(fixtures.join("sidebar-house.ini"))
        .unwrap()
        .replace("\r\n", "\n");
    let source = source.replace(
        "[UiButton:BuildPlanButton]\n",
        "[UiButton:BuildPlanButton]\nEnabledCondition=Cond_ValueGTE(Counter(OwnerHouse,Funds),50)\n",
    );
    let rules = RuleLayerFile::new("power-ready.ini".into(), source);
    let map = StaticMap::from_cells(
        (0..24)
            .flat_map(|y| {
                (0..24).map(move |x| {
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
    let mut session = ScenarioSession::from_map_with_layer(map, 1, Some(&rules)).unwrap();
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
        caster: caster.into(),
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

#[test]
fn presented_shift_production_uses_live_capacity_for_default_entity_and_house_scope() {
    use engine_sim::{Command, UiQueueRef};
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let source = std::fs::read_to_string(fixtures.join("sidebar-house.ini"))
        .unwrap()
        .replace("\r\n", "\n");
    let sidebar_source = std::fs::read_to_string(fixtures.join("sidebar-house.ui.ini"))
        .unwrap()
        .replace("\r\n", "\n");
    for (scope, scope_line) in [
        ("default", ""),
        ("entity", "Scope=Entity\n"),
        ("house", "Scope=House\n"),
    ] {
        let rules = source
            .replace(
                "Scope=House\nCapacity=2",
                &format!("{scope_line}Capacity=6"),
            )
            .replace("ChargeTime=30", "ChargeTime=300");
        let rules = RuleLayerFile::new(format!("{scope}.ini"), rules);
        let map = StaticMap::from_cells(
            (0..24)
                .flat_map(|y| {
                    (0..24).map(move |x| {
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
        let mut session = ScenarioSession::from_map_with_layer(map, 1, Some(&rules)).unwrap();
        let host = &mut session.host;
        let ui = if scope == "house" {
            sidebar_source.clone()
        } else {
            sidebar_source.replace("Context=House", "Context=Entity")
        };
        let mut sidebar =
            WindowSidebar::compile("shift-sidebar.ini", &ui, host.rules(), host.symbols(), None)
                .unwrap();
        let caster = host
            .sim()
            .entities()
            .find(|&id| host.sim().owner(id) == Some(LOCAL_HOUSE))
            .unwrap();
        let ability = host.symbols().ability("BuildPlan").unwrap();
        let manager = host.rules().abilities[ability.0 as usize]
            .queue_manager
            .unwrap();
        let request = Command::RequestAbility {
            house: LOCAL_HOUSE,
            caster: caster.into(),
            ability,
        };
        host.step(std::slice::from_ref(&request)).unwrap();
        let frame = host.snapshot();
        let selection = BTreeSet::from([Handle(caster.to_wire())]);
        let text = "[UiLayouts]\nDefault=Test\n[UiLayout:Test]\nRoots=Grid\n[UiWidget:Grid]\nType=SlotGrid\nPanel=Active\nCellSize=100,40\nColumns=1\nW=100\nH=40\n";
        let config = CanvasConfig::compile("shift-canvas.ini", text, host.symbols()).unwrap();
        let canvas = CanvasLayout::resolve(&config, [800, 600], 0).unwrap();
        let grid = config.nodes[0].id;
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
            .expect(scope);
        assert_eq!(
            sidebar
                .fresh_grid_click(grid, point, false, host, &selection, hit, false)
                .len(),
            1,
            "{scope}: ordinary click"
        );
        assert_eq!(
            sidebar
                .fresh_grid_click(grid, point, false, host, &selection, hit, true)
                .len(),
            5,
            "{scope}: shift cap"
        );
        // One additional order lands after presentation; the click must use the
        // current vacancy, not the number that was visible on the last frame.
        host.step(std::slice::from_ref(&request)).unwrap();
        let commands = sidebar.fresh_grid_click(grid, point, false, host, &selection, hit, true);
        assert_eq!(commands.len(), 4, "{scope}: live vacancy");
        host.step(&commands).unwrap();
        let key = if scope == "house" {
            UiQueueRef::House { manager }
        } else {
            UiQueueRef::Entity {
                entity: caster,
                manager,
            }
        };
        assert_eq!(
            host.sim()
                .observe_production(LOCAL_HOUSE, key)
                .unwrap()
                .orders
                .len(),
            6,
            "{scope}: actual admissions"
        );
        assert!(
            sidebar
                .fresh_grid_click(grid, point, false, host, &selection, hit, true)
                .is_empty(),
            "{scope}: full queue"
        );
    }
}
