// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Real pack INI drives production membership and its live queue observations.
use super::*;
use crate::sidebar::{GridVisual, TacticalTab};
use crate::ui_canvas::{CanvasConfig, layout::CanvasLayout};
use crate::window::pack_hud::hud_id;
use engine_schema::{RuleKind, RuleSources};
use engine_sim::ScopeTarget;

fn spawn(host: &mut SessionHost, template: &str, house: u32, x: i32, y: i32) -> EntityId {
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
        .find(|&id| {
            host.sim().owner(id) == Some(HouseId(house))
                && host.sim().template(id) == host.symbols().template(template)
        })
        .unwrap_or_else(|| panic!("spawn failed: {template}"))
}

pub(super) fn place(host: &mut SessionHost, template: &str, x: i32, y: i32) -> EntityId {
    let entity = spawn(host, template, 0, x, y);
    let mut cast = CanvasCast::default();
    let request = cast
        .request(
            host,
            entity,
            host.symbols().ability("Ability_PlaceBuilding").unwrap(),
        )
        .unwrap();
    let receipt = host
        .step_with_ability_receipts(std::slice::from_ref(&request))
        .unwrap()
        .single(0);
    cast.after_step(host, Some(&request), receipt);
    let target = cast
        .current(host)
        .expect("placement request must await cell");
    host.step(&[target.choose(AbilityTarget::Cell(CellCoord { x, y }))])
        .unwrap();
    assert_eq!(
        host.sim().is_blueprint_pending(entity),
        Some(false),
        "{template} at {x},{y}"
    );
    entity
}

fn grid(host: &SessionHost, sidebar: &mut WindowSidebar, tab: TacticalTab) -> Vec<GridVisual> {
    assert!(sidebar.select_tactical_tab(tab));
    let ui = "[UiLayouts]\nDefault=Main\n[UiLayout:Main]\nRoots=Grid\nWidth=800\nHeight=600\n[UiWidget:Grid]\nType=SlotGrid\nPanel=Active\nCellSize=100,40\nColumns=2\nW=200\nH=560\n";
    let config = CanvasConfig::compile("production-grid.ini", ui, host.symbols()).unwrap();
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
    sidebar
        .canvas_grid_visuals(config.nodes[0].id, frame.frame, &selection)
        .unwrap()
        .to_vec()
}

fn production_click(
    host: &SessionHost,
    sidebar: &mut WindowSidebar,
    visual: &GridVisual,
    right: bool,
) -> Vec<Command> {
    let selection = BTreeSet::new();
    let id = *sidebar.canvas_grids.keys().next().unwrap();
    let point = [
        (visual.rect[0] + visual.rect[2]) * 0.5,
        (visual.rect[1] + visual.rect[3]) * 0.5,
    ];
    let hit = sidebar
        .presented_grid_hit(id, point, right, &selection)
        .expect("visible production hit");
    sidebar.fresh_grid_click(id, point, right, host, &selection, hit, false)
}

fn has(host: &SessionHost, visuals: &[GridVisual], name: &str) -> bool {
    let button = host
        .symbols()
        .iter()
        .find(|s| s.kind == RuleKind::UiButton && s.name == name)
        .unwrap()
        .id;
    visuals.iter().any(|visual| visual.button.0 == button)
}

fn assert_tabs(host: &SessionHost, sidebar: &mut WindowSidebar, expected: [bool; 4]) {
    use crate::{
        Camera,
        ui_canvas::assets::CanvasAssets,
        window::hud::{CanvasState, FrameContext, draw_for_frame},
    };
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack/ui-layout.ini");
    let input = crate::ini::read_bundle(&path, 1024 * 1024).unwrap();
    let config = CanvasConfig::compile("ui-layout.ini", &input, host.symbols()).unwrap();
    let mut state = CanvasState::new(config, CanvasAssets::default()).unwrap();
    let selection = BTreeSet::new();
    let frame = host.snapshot();
    let camera = Camera {
        center: [0.0, 0.0],
        size: [800.0, 600.0],
        zoom: 1.0,
    };
    draw_for_frame(
        &mut state,
        FrameContext {
            host,
            frame: &frame,
            selection: &selection,
            camera: &camera,
            sidebar: Some(sidebar),
            minimap: None,
            visuals: None,
            cursor: [-1.0, -1.0],
            settings: Default::default(),
            side: host.houses()[0].side,
            target: None,
            tactical: None,
        },
    )
    .unwrap();
    state.commit_presented(false);
    let name = if host.houses()[0].side == 5 {
        "Soviet"
    } else {
        "Allied"
    };
    for (index, available) in expected.into_iter().enumerate() {
        let id = state
            .config
            .nodes
            .iter()
            .find(|node| {
                node.name
                    == hud_id(
                        host.houses()[0].side,
                        ["tab_0_btn", "tab_1_btn", "tab_2_btn", "tab_3_btn"][index],
                    )
            })
            .unwrap()
            .id;
        assert_eq!(
            !state.presented_disabled(id),
            available,
            "{name} tab {index} draw state"
        );
        assert_eq!(
            state.eligible_now(host, &selection, id, Some(sidebar)),
            available,
            "{name} tab {index} click state"
        );
    }
}

#[test]
fn pack_production_requires_technology_but_keeps_cash_stalled_orders_visible() {
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    for (side, yard, power, refinery, barracks, power_button, refinery_button, infantry_button) in [
        (
            0,
            "GACNST",
            "GAPOWR",
            "GAREFN",
            "GAPILE",
            "GAPOWR_Build",
            "GAREFN_Build",
            "E1_Train",
        ),
        (
            5,
            "NACNST",
            "NAPOWR",
            "NAREFN",
            "NAHAND",
            "NAPOWR_Build",
            "NAREFN_Build",
            "E2_Train",
        ),
    ] {
        let sources = RuleSources::read(&pack.join("rules.ini")).unwrap();
        let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
        let map = StaticMap::from_cells(
            (0..40)
                .flat_map(|y| {
                    (0..40).map(move |x| {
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
        let mut host = SessionHost::new(
            map,
            compiled,
            vec![
                HouseSetup { side, alliance: 0 },
                HouseSetup {
                    side: if side == 0 { 5 } else { 0 },
                    alliance: 1,
                },
            ],
            vec![],
        )
        .unwrap();
        let mut sidebar = WindowSidebar::load(&pack.join("sidebar.ini"), &host).unwrap();
        for tab in [
            TacticalTab::Structure,
            TacticalTab::Defense,
            TacticalTab::Infantry,
            TacticalTab::Unit,
        ] {
            assert!(
                grid(&host, &mut sidebar, tab).is_empty(),
                "side {side}: no factory, {tab:?}"
            );
        }
        assert_tabs(&host, &mut sidebar, [false, false, false, false]);
        spawn(&mut host, yard, 0, 3, 3);
        let enemy = spawn(&mut host, power, 1, 20, 20);
        let placed = host.symbols().counter("Structure_Placed").unwrap();
        host.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(enemy),
            counter: placed,
            delta: 1,
        }])
        .unwrap();
        let initial = grid(&host, &mut sidebar, TacticalTab::Structure);
        assert!(has(&host, &initial, power_button));
        assert!(
            !has(&host, &initial, refinery_button),
            "opponent cannot unlock production"
        );
        assert!(grid(&host, &mut sidebar, TacticalTab::Infantry).is_empty());
        // The Soviet bunker only needs the yard.
        assert_tabs(&host, &mut sidebar, [true, side == 5, false, false]);
        let construction = sidebar
            .panel_info()
            .into_iter()
            .find(|panel| panel.tactical_tab == Some(TacticalTab::Structure))
            .unwrap();
        let orders = sidebar
            .panel_info()
            .into_iter()
            .find(|panel| panel.name == "Panel_Orders")
            .unwrap();
        assert!(
            sidebar.panel_presented_selectable(&orders, &BTreeSet::from([Handle(1)])),
            "ungated panels do not depend on selection"
        );
        host.step(&[]).unwrap();
        let current = host.snapshot_for(LOCAL_HOUSE, None);
        assert!(
            sidebar.panel_selectable_now(&construction, &host, &current, &BTreeSet::new()),
            "unchanged live entries remain selectable after a tick"
        );
        let caster = host
            .sim()
            .entities()
            .find(|&id| {
                host.sim().owner(id) == Some(LOCAL_HOUSE)
                    && host.sim().template(id) == host.symbols().template(yard)
            })
            .unwrap();
        host.step(&[Command::RequestAbility {
            house: LOCAL_HOUSE,
            caster: caster.into(),
            ability: host.symbols().ability(power_button).unwrap(),
        }])
        .unwrap();
        let mut stalled = false;
        for _ in 0..20 {
            let items = grid(&host, &mut sidebar, TacticalTab::Structure);
            let id = host
                .symbols()
                .iter()
                .find(|s| s.kind == RuleKind::UiButton && s.name == power_button)
                .unwrap()
                .id;
            let item = items
                .iter()
                .find(|v| v.button.0 == id)
                .expect("cash-starved order remains visible");
            if item.waiting_for_funds {
                stalled = true;
                break;
            }
            host.step(&[]).unwrap();
        }
        assert!(stalled, "zero funds must stall the existing order");
        let money = host.symbols().counter("Economy_Credits").unwrap();
        host.step(&[Command::AddCounter {
            target: ScopeTarget::House(LOCAL_HOUSE),
            counter: money,
            delta: 1000,
        }])
        .unwrap();
        for _ in 0..10 {
            host.step(&[]).unwrap();
        }
        let running = grid(&host, &mut sidebar, TacticalTab::Structure);
        let id = host
            .symbols()
            .iter()
            .find(|s| s.kind == RuleKind::UiButton && s.name == power_button)
            .unwrap()
            .id;
        let item = running.iter().find(|v| v.button.0 == id).unwrap();
        assert!(item.progress.is_some_and(|progress| progress > 0.0));
        assert!(!item.waiting_for_funds);
        let power_entity = place(&mut host, power, 9, 6);
        let unlocked = grid(&host, &mut sidebar, TacticalTab::Structure);
        assert!(has(&host, &unlocked, refinery_button));
        assert!(!has(
            &host,
            &unlocked,
            if side == 0 {
                "GAWEAP_Build"
            } else {
                "NAWEAP_Build"
            }
        ));
        place(&mut host, refinery, 13, 7);
        let barracks_entity = place(&mut host, barracks, 6, 9);
        assert!(has(
            &host,
            &grid(&host, &mut sidebar, TacticalTab::Structure),
            if side == 0 {
                "GAWEAP_Build"
            } else {
                "NAWEAP_Build"
            }
        ));
        assert!(has(
            &host,
            &grid(&host, &mut sidebar, TacticalTab::Infantry),
            infantry_button
        ));
        assert_tabs(&host, &mut sidebar, [true, true, true, false]);
        let items = grid(&host, &mut sidebar, TacticalTab::Structure);
        let power_id = host
            .symbols()
            .iter()
            .find(|s| s.kind == RuleKind::UiButton && s.name == power_button)
            .unwrap()
            .id;
        let power_item = items.iter().find(|v| v.button.0 == power_id).unwrap();
        let hold = production_click(&host, &mut sidebar, power_item, true);
        assert!(matches!(
            hold.as_slice(),
            [Command::SetOperationHold { held: true, .. }]
        ));
        host.step(&hold).unwrap();
        let items = grid(&host, &mut sidebar, TacticalTab::Structure);
        let power_item = items.iter().find(|v| v.button.0 == power_id).unwrap();
        let cancel = production_click(&host, &mut sidebar, power_item, true);
        assert!(matches!(
            cancel.as_slice(),
            [Command::CancelOperation { .. }]
        ));
        host.step(&cancel).unwrap();
        host.step(&[Command::AddCounter {
            target: ScopeTarget::House(LOCAL_HOUSE),
            counter: money,
            delta: 5000,
        }])
        .unwrap();
        let refinery_ability = host.symbols().ability(refinery_button).unwrap();
        host.step(&[Command::RequestAbility {
            house: LOCAL_HOUSE,
            caster: caster.into(),
            ability: refinery_ability,
        }])
        .unwrap();
        let items = grid(&host, &mut sidebar, TacticalTab::Structure);
        let refinery_id = host
            .symbols()
            .iter()
            .find(|s| s.kind == RuleKind::UiButton && s.name == refinery_button)
            .unwrap()
            .id;
        let refinery_item = items.iter().find(|v| v.button.0 == refinery_id).unwrap();
        let old_point = [
            (refinery_item.rect[0] + refinery_item.rect[2]) * 0.5,
            (refinery_item.rect[1] + refinery_item.rect[3]) * 0.5,
        ];
        let grid_id = *sidebar.canvas_grids.keys().next().unwrap();
        let selection = BTreeSet::new();
        let old_hit = sidebar
            .presented_grid_hit(grid_id, old_point, false, &selection)
            .unwrap();
        host.step(&[Command::Despawn {
            entity: power_entity,
        }])
        .unwrap();
        assert!(
            sidebar
                .fresh_grid_click(grid_id, old_point, false, &host, &selection, old_hit, false)
                .is_empty(),
            "stale start must not bypass changed prerequisites"
        );
        let items = grid(&host, &mut sidebar, TacticalTab::Structure);
        let refinery_item = items
            .iter()
            .find(|v| v.button.0 == refinery_id)
            .expect("existing order remains visible");
        let hold = production_click(&host, &mut sidebar, refinery_item, true);
        assert!(matches!(
            hold.as_slice(),
            [Command::SetOperationHold { held: true, .. }]
        ));
        host.step(&hold).unwrap();
        let items = grid(&host, &mut sidebar, TacticalTab::Structure);
        let refinery_item = items.iter().find(|v| v.button.0 == refinery_id).unwrap();
        let cancel = production_click(&host, &mut sidebar, refinery_item, true);
        assert!(matches!(
            cancel.as_slice(),
            [Command::CancelOperation { .. }]
        ));
        host.step(&cancel).unwrap();
        assert!(!has(
            &host,
            &grid(&host, &mut sidebar, TacticalTab::Structure),
            refinery_button
        ));
        let power_entity = place(&mut host, power, 9, 6);
        host.step(&[Command::RequestAbility {
            house: LOCAL_HOUSE,
            caster: caster.into(),
            ability: refinery_ability,
        }])
        .unwrap();
        host.step(&[Command::Despawn {
            entity: power_entity,
        }])
        .unwrap();
        for _ in 0..1400 {
            if host.sim().entities().any(|id| {
                host.sim().owner(id) == Some(LOCAL_HOUSE)
                    && host.sim().template(id) == host.symbols().template(refinery)
                    && host.sim().is_blueprint_pending(id) == Some(true)
            }) {
                break;
            }
            host.step(&[]).unwrap();
        }
        let items = grid(&host, &mut sidebar, TacticalTab::Structure);
        let ready = items
            .iter()
            .find(|v| v.button.0 == refinery_id)
            .expect("ready blueprint remains visible");
        assert!(ready.ready);
        let placement = production_click(&host, &mut sidebar, ready, false);
        assert!(
            matches!(placement.as_slice(), [Command::RequestAbility { ability, .. }] if Some(*ability) == host.symbols().ability("Ability_PlaceBuilding"))
        );
        let defense = if side == 0 {
            "GAPILL_Build"
        } else {
            "NALASR_Build"
        };
        let defense_product = if side == 0 { "GAPILL" } else { "NALASR" };
        let defense_id = host
            .symbols()
            .iter()
            .find(|s| s.kind == RuleKind::UiButton && s.name == defense)
            .unwrap()
            .id;
        let defense_ability = host.symbols().ability(defense).unwrap();
        host.step(&[Command::RequestAbility {
            house: LOCAL_HOUSE,
            caster: caster.into(),
            ability: defense_ability,
        }])
        .unwrap();
        host.step(&[Command::Despawn {
            entity: barracks_entity,
        }])
        .unwrap();
        let items = grid(&host, &mut sidebar, TacticalTab::Defense);
        let _active = items
            .iter()
            .find(|v| v.button.0 == defense_id)
            .expect("existing order keeps empty defense page selectable");
        assert_tabs(&host, &mut sidebar, [true, true, false, false]);
        let items = grid(&host, &mut sidebar, TacticalTab::Defense);
        let active = items.iter().find(|v| v.button.0 == defense_id).unwrap();
        let hold = production_click(&host, &mut sidebar, active, true);
        host.step(&hold).unwrap();
        let items = grid(&host, &mut sidebar, TacticalTab::Defense);
        let active = items.iter().find(|v| v.button.0 == defense_id).unwrap();
        let cancel = production_click(&host, &mut sidebar, active, true);
        host.step(&cancel).unwrap();
        let defense_panel = sidebar
            .panel_info()
            .into_iter()
            .find(|panel| panel.tactical_tab == Some(TacticalTab::Defense))
            .unwrap();
        let current = host.snapshot_for(LOCAL_HOUSE, None);
        assert!(
            sidebar.panel_selectable_now(&defense_panel, &host, &current, &BTreeSet::new())
                == (side == 5),
            "a stale presented page cannot switch after losing its last item"
        );
        let remaining = grid(&host, &mut sidebar, TacticalTab::Defense);
        assert_eq!(remaining.len(), usize::from(side == 5));
        assert_eq!(has(&host, &remaining, "NABNKR_Build"), side == 5);
        let active_panel = sidebar.active_panel();
        // The Soviet bunker preview only needs the yard.
        assert_tabs(&host, &mut sidebar, [true, side == 5, false, false]);
        assert_eq!(
            sidebar.active_panel(),
            active_panel,
            "an emptied selected page is not silently switched"
        );
        let barracks_entity = place(&mut host, barracks, 6, 9);
        host.step(&[Command::RequestAbility {
            house: LOCAL_HOUSE,
            caster: caster.into(),
            ability: defense_ability,
        }])
        .unwrap();
        host.step(&[Command::Despawn {
            entity: barracks_entity,
        }])
        .unwrap();
        for _ in 0..400 {
            if host.sim().entities().any(|id| {
                host.sim().owner(id) == Some(LOCAL_HOUSE)
                    && host.sim().template(id) == host.symbols().template(defense_product)
                    && host.sim().is_blueprint_pending(id) == Some(true)
            }) {
                break;
            }
            host.step(&[]).unwrap();
        }
        let items = grid(&host, &mut sidebar, TacticalTab::Defense);
        assert!(items.iter().any(|v| v.button.0 == defense_id && v.ready));
        assert_tabs(&host, &mut sidebar, [true, true, false, false]);
        host.step(&[]).unwrap();
        let current = host.snapshot_for(LOCAL_HOUSE, None);
        assert!(
            sidebar.panel_selectable_now(&defense_panel, &host, &current, &BTreeSet::new()),
            "fresh checks include ready blueprints"
        );
    }
}

#[test]
fn industrial_price_tracks_real_sites_without_touching_the_bill_or_world() {
    use crate::sidebar::SidebarDraw;
    let (mut host, mut sidebar, _) = super::rail::session(5);
    spawn(&mut host, "NACNST", 0, 11, 11);
    spawn(&mut host, "AMCV", 1, 33, 33);
    host.step(&[Command::AddCounter {
        target: ScopeTarget::House(LOCAL_HOUSE),
        counter: host.symbols().counter("Power_Supply").unwrap(),
        delta: 1800,
    }])
    .unwrap();
    place(&mut host, "NAWEAP", 15, 10);
    place(&mut host, "NAREFN", 10, 15);
    place(&mut host, "NAHAND", 8, 11);
    let mut check = |host: &SessionHost, price| {
        let hash = host.sim().state_hash();
        let buttons = grid(host, &mut sidebar, TacticalTab::Unit);
        let item = buttons
            .iter()
            .find(|item| has(host, std::slice::from_ref(*item), "HTNK_Train"))
            .unwrap();
        let id = *sidebar.canvas_grids.keys().next().unwrap();
        let point = [item.rect[0] + 10., item.rect[1] + 10.];
        let draws =
            sidebar.canvas_grid_tooltip(id, point, host.snapshot().frame, &BTreeSet::new(), None);
        let shown: Vec<_> = draws
            .iter()
            .filter_map(|draw| match draw {
                SidebarDraw::Text { text, .. } | SidebarDraw::ClippedText { text, .. } => {
                    Some(text.as_str())
                }
                _ => None,
            })
            .collect();
        assert_eq!(shown[0], format!("Rhino ${price}"), "{shown:?}");
        assert!(!shown.contains(&"HTNK_Train"));
        assert_eq!(host.sim().state_hash(), hash);
    };
    check(&host, 900);
    let plant = place(&mut host, "NAINDP", 10, 7);
    check(&host, 675);
    host.step(&[Command::Despawn { entity: plant }]).unwrap();
    check(&host, 900);
}

mod primary;
