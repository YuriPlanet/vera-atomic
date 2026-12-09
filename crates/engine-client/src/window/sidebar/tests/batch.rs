// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::ui_canvas::{CanvasConfig, layout::CanvasLayout};
use engine_sim::{ScopeTarget, UiQueueRef};

#[test]
fn presented_shift_batch_respects_upfront_cost_mode_and_counter_minimum() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let source = std::fs::read_to_string(fixtures.join("sidebar-house.ini"))
        .unwrap()
        .replace("\r\n", "\n");
    let ui = std::fs::read_to_string(fixtures.join("sidebar-house.ui.ini"))
        .unwrap()
        .replace("\r\n", "\n")
        .replace("Context=House", "Context=Entity");
    for scope in ["House", "Entity"] {
        for (mode, minimum, initial, expected) in [
            ("DuringCharge", 0, 0, 5),
            ("PayOnCast", 0, 0, 5),
            ("Prepay", 20, 45, 2),
        ] {
            let rules = source
                .replace(
                    "Scope=House\nMode=SingleThread\nCapacity=2",
                    "Mode=SingleThread\nCapacity=6",
                )
                .replace("ChargeTime=30", "ChargeTime=300")
                .replace("CostMode=Prepay", &format!("CostMode={mode}"));
            let rules = if scope == "Entity" {
                rules
                    .replace("Counters=Stock\n", "Counters=Stock,Wallet\n")
                    .replace("Cost=Funds(10)", "Cost=Wallet(10)")
                    + &format!(
                        "\n[Counter:Wallet]\nScope=Entity\nMin={minimum}\nMax=100\nInitial={initial}\n"
                    )
            } else {
                rules.replace(
                    "Scope=House\nMin=0\nMax=100\nInitial=100",
                    &format!("Scope=House\nMin={minimum}\nMax=100\nInitial={initial}"),
                )
            };
            let layer = RuleLayerFile::new(format!("{mode}.ini"), rules);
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
            let mut session = ScenarioSession::from_map_with_layer(map, 1, Some(&layer)).unwrap();
            let host = &mut session.host;
            let mut sidebar = WindowSidebar::compile(
                "batch-sidebar.ini",
                &ui,
                host.rules(),
                host.symbols(),
                None,
            )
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
            let funds = host
                .symbols()
                .counter(if scope == "House" { "Funds" } else { "Wallet" })
                .unwrap();
            let account = if scope == "House" {
                ScopeTarget::House(LOCAL_HOUSE)
            } else {
                ScopeTarget::Entity(caster)
            };
            assert_eq!(host.sim().counter(account, funds), Some(initial));
            let config = CanvasConfig::compile("batch-canvas.ini",
            "[UiLayouts]\nDefault=Test\n[UiLayout:Test]\nRoots=Grid\n[UiWidget:Grid]\nType=SlotGrid\nPanel=Active\nCellSize=100,40\nColumns=1\nW=100\nH=40\n", host.symbols()).unwrap();
            let canvas = CanvasLayout::resolve(&config, [800, 600], 0).unwrap();
            let grid = config.nodes[0].id;
            let selection = BTreeSet::from([Handle(caster.to_wire())]);
            let frame = host.snapshot();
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
                .expect(mode);
            assert_eq!(
                sidebar
                    .fresh_grid_click(grid, point, false, host, &selection, hit, false)
                    .len(),
                1,
                "{mode}: single click"
            );
            let commands =
                sidebar.fresh_grid_click(grid, point, false, host, &selection, hit, true);
            assert_eq!(commands.len(), expected, "{mode}: batch count");
            host.step(&commands).unwrap();
            let queue = host
                .sim()
                .observe_production(
                    LOCAL_HOUSE,
                    UiQueueRef::Entity {
                        entity: caster,
                        manager,
                    },
                )
                .unwrap();
            assert_eq!(queue.orders.len(), expected, "{mode}: actual admissions");
            let expected_funds = if mode == "Prepay" {
                initial - (expected as i64 * 10)
            } else {
                initial
            };
            assert_eq!(
                host.sim().counter(account, funds),
                Some(expected_funds),
                "{mode}: payment"
            );
        }
    }
}

#[test]
fn direct_button_uses_the_selected_house_or_entity_wallet() {
    for scope in ["House", "Entity"] {
        let source = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/sidebar-house.ini"
        ))
        .replace("\r\n", "\n")
        .replace(
            "[Ability:MarkEntity]\nTriggerMode=Active",
            "[Ability:MarkEntity]\nTriggerMode=Active,Auto\nCostMode=Prepay\nCost=Wallet(30)",
        );
        let source =
            if scope == "Entity" {
                source.replace("Counters=Stock\n", "Counters=Stock,Wallet\n")
            } else {
                source
            } + &format!("\n[Counter:Wallet]\nScope={scope}\nMin=0\nMax=100\nInitial=25\n");
        let ui = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/sidebar-house.ui.ini"
        ))
        .replace("\r\n", "\n")
        .replace("Context=House", "Context=Entity");
        let layer = RuleLayerFile::new(format!("{scope}-direct.ini"), source);
        let map = StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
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
        let mut session = ScenarioSession::from_map_with_layer(map, 1, Some(&layer)).unwrap();
        let host = &mut session.host;
        let mut sidebar =
            WindowSidebar::compile("direct-ui.ini", &ui, host.rules(), host.symbols(), None)
                .unwrap();
        let actor = host
            .sim()
            .entities()
            .find(|&id| host.sim().owner(id) == Some(LOCAL_HOUSE))
            .unwrap();
        let ability = host.symbols().ability("MarkEntity").unwrap();
        let wallet = host.symbols().counter("Wallet").unwrap();
        let account = if scope == "House" {
            ScopeTarget::House(LOCAL_HOUSE)
        } else {
            ScopeTarget::Entity(actor)
        };
        let selection = BTreeSet::from([Handle(actor.to_wire())]);
        sidebar
            .refresh(host, &host.snapshot(), &selection, [800, 600])
            .unwrap();
        assert!(
            sidebar
                .click(button(&sidebar, "Mark Entity"), host)
                .is_none(),
            "{scope}"
        );
        assert!(
            !host
                .sim()
                .observe_ability(LOCAL_HOUSE, actor, ability)
                .unwrap()
                .upfront_affordable
        );
        host.step(&[Command::AddCounter {
            target: account,
            counter: wallet,
            delta: 5,
        }])
        .unwrap();
        sidebar
            .refresh(host, &host.snapshot(), &selection, [800, 600])
            .unwrap();
        let request = sidebar
            .click(button(&sidebar, "Mark Entity"), host)
            .expect("funded direct button");
        host.step(&[request]).unwrap();
        let view = host
            .sim()
            .observe_ability(LOCAL_HOUSE, actor, ability)
            .unwrap();
        assert!(
            !view.upfront_affordable,
            "prepaid operation consumed its wallet"
        );
        assert_eq!(view.phase, UiAbilityPhase::WaitingTarget);
        let cast = view
            .cast
            .expect("target selection remains available after payment");
        host.step(&[Command::SelectAbilityTarget {
            house: LOCAL_HOUSE,
            caster: actor,
            cast,
            target: AbilityTarget::Entity(actor),
        }])
        .unwrap();
        assert!(host.sim().cast_session(actor, cast).is_none());
    }
}
