// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! I34 sidebar sync: lab-granted reward buttons appear for a non-native nation and
//! disappear when the last lab source for that reward is lost.

use super::*;
use crate::sidebar::{GridVisual, TacticalTab};
use crate::ui_canvas::{CanvasConfig, layout::CanvasLayout};
use engine_schema::{RuleKind, RuleSources};
use engine_sim::ScopeTarget;

pub(super) fn spawn_new(
    host: &mut SessionHost,
    template: &str,
    house: u32,
    x: i32,
    y: i32,
) -> EntityId {
    let before: BTreeSet<EntityId> = host.sim().entities().collect();
    host.step(&[Command::Spawn {
        template: host.symbols().template(template).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
        },
    }])
    .unwrap();
    host.sim()
        .entities()
        .find(|id| !before.contains(id))
        .expect("new entity spawned")
}

fn button_visible_in_tabs(host: &SessionHost, sidebar: &mut WindowSidebar, name: &str) -> bool {
    let button = host
        .symbols()
        .iter()
        .find(|s| s.kind == RuleKind::UiButton && s.name == name)
        .map(|s| s.id)
        .unwrap_or_else(|| panic!("UiButton {name} missing"));
    for tab in [
        TacticalTab::Structure,
        TacticalTab::Defense,
        TacticalTab::Infantry,
        TacticalTab::Unit,
    ] {
        assert!(sidebar.select_tactical_tab(tab));
        let ui = "[UiLayouts]\nDefault=Main\n[UiLayout:Main]\nRoots=Grid\nWidth=800\nHeight=600\n[UiWidget:Grid]\nType=SlotGrid\nPanel=Active\nCellSize=100,40\nColumns=2\nW=200\nH=560\n";
        let config = CanvasConfig::compile("lab-grid.ini", ui, host.symbols()).unwrap();
        let layout = CanvasLayout::resolve(&config, [800, 600], 0).unwrap();
        let frame = host.snapshot();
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
                &layout,
                &mut Default::default(),
            )
            .unwrap();
        sidebar.commit_canvas_presented(&selection);
        let visuals: Vec<GridVisual> = sidebar
            .canvas_grid_visuals(config.nodes[0].id, frame.frame, &selection)
            .unwrap()
            .to_vec();
        if visuals.iter().any(|v| v.button.0 == button) {
            return true;
        }
    }
    false
}

#[test]
fn secret_lab_sidebar_reward_buttons_track_live_lab_source_on_non_native_nation() {
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&pack.join("rules.ini")).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let map = StaticMap::from_cells(
        (0..64)
            .flat_map(|y| {
                (0..64).map(move |x| {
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
    // Side 0 (American) cannot normally build British SNIPE or French GTGCAN.
    let mut host = SessionHost::new(
        map,
        compiled,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 5,
                alliance: 1,
            },
        ],
        vec![],
    )
    .unwrap();
    let mut sidebar = WindowSidebar::load(&pack.join("sidebar.ini"), &host).unwrap();

    let barracks = spawn_new(&mut host, "GAPILE", 0, 4, 10);
    let yard = spawn_new(&mut host, "GACNST", 0, 14, 10);
    let placed = host.symbols().counter("Structure_Placed").unwrap();
    host.step(&[
        Command::AddCounter {
            target: ScopeTarget::Entity(barracks),
            counter: placed,
            delta: 1,
        },
        Command::AddCounter {
            target: ScopeTarget::Entity(yard),
            counter: placed,
            delta: 1,
        },
    ])
    .unwrap();
    assert!(!button_visible_in_tabs(&host, &mut sidebar, "SNIPE_Train"));
    assert!(!button_visible_in_tabs(&host, &mut sidebar, "GTGCAN_Build"));

    // Spawn pool labs until house 0 holds at least one SNIPE and one GTGCAN source.
    let mut snipe_labs = Vec::new();
    let mut gtg_labs = Vec::new();
    for i in 0..120 {
        let (x, y) = (2 + (i % 15) * 4, 24 + (i / 15) * 5);
        let lab = spawn_new(&mut host, "CASLAB", 0, x, y);
        let has = |tag_name: &str| {
            host.sim().has_tag(
                ScopeTarget::Entity(lab),
                host.symbols().tag(tag_name).unwrap(),
            )
        };
        if has("Support_LabSNIPE") {
            snipe_labs.push(lab);
        }
        if has("Support_LabGTGCAN") {
            gtg_labs.push(lab);
        }
        if !snipe_labs.is_empty() && !gtg_labs.is_empty() {
            break;
        }
    }
    assert!(!snipe_labs.is_empty() && !gtg_labs.is_empty());
    assert!(button_visible_in_tabs(&host, &mut sidebar, "SNIPE_Train"));
    assert!(button_visible_in_tabs(&host, &mut sidebar, "GTGCAN_Build"));

    // Remove only SNIPE sources: SNIPE button disappears while GTGCAN stays visible.
    host.step(
        &snipe_labs
            .iter()
            .map(|&entity| Command::Despawn { entity })
            .collect::<Vec<_>>(),
    )
    .unwrap();
    assert!(!button_visible_in_tabs(&host, &mut sidebar, "SNIPE_Train"));
    assert!(button_visible_in_tabs(&host, &mut sidebar, "GTGCAN_Build"));

    host.step(
        &gtg_labs
            .iter()
            .map(|&entity| Command::Despawn { entity })
            .collect::<Vec<_>>(),
    )
    .unwrap();
    assert!(!button_visible_in_tabs(&host, &mut sidebar, "GTGCAN_Build"));
}
