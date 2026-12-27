// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn house_button_keeps_the_actual_active_caster_when_another_is_idle() {
    let rules = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/sidebar-house.ini"
    ))
    .replace("\r\n", "\n")
    .replace(
        "[Ability:MarkEntity]\nTriggerMode=Active",
        "[Ability:MarkEntity]\nTriggerMode=Active\nChargeTime=30",
    );
    let compiled = compile_layers(&[
        IniLayer {
            name: "demo.ini",
            text: crate::app::session::BASE_RULES,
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
                        ramp: 0,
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
    let mut controller = CanvasCast::default();
    assert!(!controller.active());
    let request = controller.request(&host, units[1], mark).unwrap();
    assert!(controller.active());
    submit(&mut controller, &mut host, &request);
    assert!(
        host.sim()
            .observe_ability(LOCAL_HOUSE, units[1], mark)
            .unwrap()
            .cast
            .is_some()
    );
    let background = CanvasCast::default();
    assert!(!background.active());
    assert!(background.current(&host).is_none());
    let found = house_casters(&host, &host.snapshot(), &[mark]);
    assert_eq!(found, vec![(Handle(units[1].to_wire()), mark.0)]);
    let config = SidebarConfig::compile(
        "ui",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/sidebar-house.ui.ini"
        )),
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
    let sidebar = WindowSidebar {
        sidebar: Sidebar::new(config),
        minimap_enabled: false,
        layout: None,
        preview: None,
        feedback: None,
        cache: None,
        canvas_grids: BTreeMap::new(),
        canvas_snapshot: None,
        rail: Default::default(),
        presented_panels: None,
    };
    assert!(!sidebar.has_active_tool());
    assert!(controller.active());
    let expected = Command::CancelOperation {
        house: LOCAL_HOUSE,
        operation: OperationId::Cast {
            caster: units[1].into(),
            cast,
        },
    };
    host.step(&[Command::SetOperationHold {
        house: LOCAL_HOUSE,
        operation: OperationId::Cast {
            caster: units[1].into(),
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
    controller.after_step(&host, None, None);
    assert!(controller.active());
    let mut queue = std::collections::VecDeque::new();
    assert!(controller.cancel(&mut queue));
    let (command, _) = queue.pop_front().unwrap().resolve(&host).unwrap().unwrap();
    let [command]: [Command; 1] = command.try_into().expect("expected one command");
    assert_eq!(command, expected);
}

#[test]
fn ready_factory_stops_spending_shared_budget_before_other_abilities() {
    let rules = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/sidebar-house.ini"
    ))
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
            text: crate::app::session::BASE_RULES,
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
                        ramp: 0,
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
