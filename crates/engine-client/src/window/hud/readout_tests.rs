// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! INI-authored counter summaries remain independent of sidebar observations.
use super::{CanvasState, FrameContext, draw_for_frame};
use crate::{
    Camera,
    session::SessionHost,
    sidebar::SidebarDraw,
    ui_canvas::{CanvasConfig, assets::CanvasAssets},
    window::sidebar::WindowSidebar,
};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, ScopeTarget};
use std::collections::BTreeSet;

#[test]
fn counter_pair_reports_live_values_and_low_color_independent_of_panel() {
    let rules = compile_ini("rules.ini", "[Counter:Supply]\nScope=House\nMin=0\nMax=100\nInitial=20\n[Counter:Demand]\nScope=House\nMin=0\nMax=100\nInitial=30\n").unwrap();
    let map = StaticMap::from_cells(vec![(
        CellCoord { x: 0, y: 0 },
        TerrainCell {
            ramp: 0,
            land_type: 0,
            height: 0,
            blocked: false,
            edges: 15,
        },
    )])
    .unwrap();
    let mut host = SessionHost::new(
        map,
        rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![],
    )
    .unwrap();
    let ui = "[UiLayouts]\nDefault=Main\nScaleMode=Fixed\n[UiLayout:Main]\nRoots=Power,Hints\nWidth=800\nHeight=600\n[UiWidget:Power]\nType=CounterText\nValue=Counter(Supply)\nCompare=Counter(Demand)\nFormat=POWER {value}/{other}\nColor=0,255,0,255\nBelowColor=255,0,0,255\nW=200\nH=20\n[UiWidget:Hints]\nType=SidebarReadout\nHintsOnly=yes\nFallbackSupply=Supply\nFallbackDemand=Demand\nY=30\nW=200\nH=36\n";
    let config = CanvasConfig::compile("readout.ini", ui, host.symbols()).unwrap();
    let mut state = CanvasState::new(config, CanvasAssets::default()).unwrap();
    let selection = BTreeSet::new();
    let camera = Camera {
        center: [0.0, 0.0],
        size: [800.0, 600.0],
        zoom: 1.0,
    };
    let mut sidebar = WindowSidebar::compile("sidebar.ini", "[Sidebar]\nWidth=240\n[Panel:A]\nContext=House\nLabel=A\n[Panel:B]\nContext=House\nLabel=B\n", host.rules(), host.symbols(), None).unwrap();
    for with_sidebar in [false, true] {
        let frame = host.snapshot();
        let draws = draw_for_frame(
            &mut state,
            FrameContext {
                host: &host,
                frame: &frame,
                selection: &selection,
                camera: &camera,
                sidebar: with_sidebar.then_some(&mut sidebar),
                minimap: None,
                visuals: None,
                cursor: [-1.0, -1.0],
                fx: 100,
                eva: 100,
                side: 0,
                target: None,
            },
        )
        .unwrap();
        let text: Vec<_> = draws
            .iter()
            .filter_map(|draw| match draw {
                SidebarDraw::ClippedText { text, color, .. } => Some((text.as_str(), *color)),
                _ => None,
            })
            .collect();
        assert_eq!(
            text,
            [("POWER 20/30", [1.0, 0.0, 0.0, 1.0])],
            "empty hints do not duplicate power"
        );
    }
    let panel = sidebar
        .panel_info()
        .into_iter()
        .find(|p| p.name == "B")
        .unwrap();
    assert!(sidebar.set_active_panel(panel.id));
    let supply = host.symbols().counter("Supply").unwrap();
    host.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: supply,
        delta: 20,
    }])
    .unwrap();
    let frame = host.snapshot();
    let draws = draw_for_frame(
        &mut state,
        FrameContext {
            host: &host,
            frame: &frame,
            selection: &selection,
            camera: &camera,
            sidebar: Some(&mut sidebar),
            minimap: None,
            visuals: None,
            cursor: [-1.0, -1.0],
            fx: 100,
            eva: 100,
            side: 0,
            target: None,
        },
    )
    .unwrap();
    assert!(draws.iter().any(|draw| matches!(draw, SidebarDraw::ClippedText { text, color, .. } if text == "POWER 40/30" && *color == [0.0, 1.0, 0.0, 1.0])));
    for invalid in [
        ui.replace("Compare=Counter(Demand)\n", ""),
        ui.replace("BelowColor=255,0,0,255", "BelowColor=0,0,999,255"),
    ] {
        assert!(CanvasConfig::compile("bad.ini", &invalid, host.symbols()).is_err());
    }
}
