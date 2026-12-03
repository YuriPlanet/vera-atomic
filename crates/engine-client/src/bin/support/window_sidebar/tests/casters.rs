// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn house_button_keeps_the_actual_active_caster_when_another_is_idle() {
    let rules = include_str!("../../../../../tests/fixtures/sidebar-house.ini")
        .replace("\r\n", "\n")
        .replace(
            "[Ability:MarkEntity]\nTriggerMode=Active",
            "[Ability:MarkEntity]\nTriggerMode=Active\nChargeTime=30",
        );
    let compiled = compile_layers(&[
        IniLayer {
            name: "demo.ini",
            text: include_str!("../../demo.ini"),
        },
        IniLayer {
            name: "sidebar-house.ini",
            text: &rules,
        },
    ])
    .unwrap();
    let scout = compiled.symbols.template("Scout").unwrap();
    let mark = compiled.symbols.ability("MarkEntity").unwrap();
    let map = StaticMap::from_cells(
        (0..4)
            .map(|x| {
                (
                    CellCoord { x, y: 0 },
                    TerrainCell {
                        land_type: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    let spawn = |x| Command::Spawn {
        template: scout,
        house: LOCAL_HOUSE,
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    };
    let mut host = SessionHost::new(
        map,
        compiled,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![spawn(0), spawn(2)],
    )
    .unwrap();
    let mut units: Vec<_> = host.sim().entities().collect();
    units.sort_unstable();
    host.step(&[Command::RequestAbility {
        house: LOCAL_HOUSE,
        caster: units[1],
        ability: mark,
    }])
    .unwrap();
    assert!(
        host.sim()
            .observe_ability(LOCAL_HOUSE, units[1], mark)
            .unwrap()
            .cast
            .is_some()
    );
    let found = house_casters(&host, &host.snapshot(), &[mark]);
    assert_eq!(found, vec![(Handle(units[1].to_wire()), mark.0)]);
    let config = SidebarConfig::compile(
        "ui",
        include_str!("../../../../../tests/fixtures/sidebar-house.ui.ini"),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let cast = host
        .sim()
        .observe_ability(LOCAL_HOUSE, units[1], mark)
        .unwrap()
        .cast
        .unwrap();
    let mut sidebar = WindowSidebar {
        sidebar: Sidebar::new(config),
        minimap_enabled: false,
        layout: None,
        preview: None,
        target: None,
        tracked: None,
        request_pending: false,
        tracked_cast: None,
        feedback: None,
        pending_target: None,
        cache: None,
        active_observation: None,
        canvas_grids: BTreeMap::new(),
        canvas_snapshot: None,
    };
    // A background cast is not an active interactive tool until the client tracks it.
    assert!(!sidebar.has_active_target());
    sidebar.request_pending = true;
    assert!(sidebar.has_active_target());
    sidebar.request_pending = false;
    sidebar.tracked = Some((units[1], mark));
    sidebar.tracked_cast = Some(cast);
    assert!(sidebar.has_active_target());
    let expected = Command::CancelOperation {
        house: LOCAL_HOUSE,
        operation: OperationId::EntityCast {
            entity: units[1],
            cast,
        },
    };
    assert_eq!(sidebar.cancel_cast(), Some(expected.clone()));
    host.step(&[Command::SetProductionHold {
        house: LOCAL_HOUSE,
        operation: OperationId::EntityCast {
            entity: units[1],
            cast,
        },
        held: true,
    }])
    .unwrap();
    assert!(
        host.sim()
            .observe_ability(LOCAL_HOUSE, units[1], mark)
            .unwrap()
            .suspended
    );
    assert!(sidebar.has_active_target());
    assert_eq!(sidebar.cancel_cast(), Some(expected));
}

#[test]
fn ready_factory_stops_spending_shared_budget_before_other_abilities() {
    let rules = include_str!("../../../../../tests/fixtures/sidebar-house.ini")
        .replace("\r\n", "\n")
        .replace(
            "[Ability:BuildPlan]\nTriggerMode=Active",
            "[Ability:BuildPlan]\nTriggerMode=Active\nStartCondition=Cond_Always",
        );
    let extra = "[Entity:OtherFactory]\nAbilities=SecondBuild\n\
        [Ability:SecondBuild]\nTriggerMode=Active\nQueueManager=BuildQueue\nStartCondition=Cond_Always\nChargeTime=30\nProduceEntity=Plan\n";
    let compiled = compile_layers(&[
        IniLayer {
            name: "demo.ini",
            text: include_str!("../../demo.ini"),
        },
        IniLayer {
            name: "house.ini",
            text: &rules,
        },
        IniLayer {
            name: "extra.ini",
            text: extra,
        },
    ])
    .unwrap();
    let scout = compiled.symbols.template("Scout").unwrap();
    let other = compiled.symbols.template("OtherFactory").unwrap();
    let first = compiled.symbols.ability("BuildPlan").unwrap();
    let second = compiled.symbols.ability("SecondBuild").unwrap();
    let map = StaticMap::from_cells(
        (0..8)
            .map(|x| {
                (
                    CellCoord { x, y: 0 },
                    TerrainCell {
                        land_type: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    let spawn = |template, x| Command::Spawn {
        template,
        house: LOCAL_HOUSE,
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    };
    let host = SessionHost::new(
        map,
        compiled,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![
            spawn(scout, 0),
            spawn(scout, 1),
            spawn(scout, 2),
            spawn(other, 4),
        ],
    )
    .unwrap();
    let mut ids: Vec<_> = host.sim().entities().collect();
    ids.sort_unstable();
    let mut remaining = 100;
    assert!(
        host.sim()
            .observe_production_admission(LOCAL_HOUSE, ids[0], first, &mut remaining)
            .unwrap()
    );
    assert!(
        host.sim()
            .observe_production_admission(LOCAL_HOUSE, ids[3], second, &mut remaining)
            .unwrap()
    );
    let exact_budget = 100 - remaining;
    assert!(exact_budget > 0);
    let candidates = super::super::casters::house_casters_bounded(
        &host,
        &host.snapshot(),
        &[first, second],
        exact_budget,
    );
    assert!(candidates.contains(&(Handle(ids[0].to_wire()), first.0)));
    assert!(candidates.contains(&(Handle(ids[3].to_wire()), second.0)));
}
