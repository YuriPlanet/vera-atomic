// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{HOUSE, HOUSE_UI, compiled, packet};
use crate::sidebar::{Sidebar, SidebarConfig, SidebarDraw};
use engine_render_proto::ui::CounterValue;
use engine_sim::HouseId;

#[test]
fn ini_meter_binds_house_counters_and_falls_back_without_art() {
    let c = compiled(HOUSE);
    let ui = format!("{HOUSE_UI}\n[PowerMeter]\nSupplyCounter=Funds\nDemandCounter=Funds\n");
    let config = SidebarConfig::compile("meter.ini", &ui, &c.rules, &c.symbols).unwrap();
    let mut sidebar = Sidebar::new(config);
    let request = sidebar.ui_request(HouseId(0), &[], None).unwrap();
    let funds = c.symbols.counter("Funds").unwrap();
    assert_eq!(request.house_counters, vec![funds]);
    let mut observed = packet(&c, &request, vec![]);
    observed.resources.push(CounterValue {
        counter: funds.0,
        value: 20,
        min: 0,
        max: 100,
    });
    let layout = sidebar.layout(&observed, [640, 480], &[], &[], &[]);
    assert!(
        layout
            .draws
            .iter()
            .any(|d| matches!(d, SidebarDraw::Text { text, .. } if text == "POWER: 20/20"))
    );
    assert!(
        layout.draws.iter().any(
            |d| matches!(d, SidebarDraw::Rect { color, .. } if *color == [0.2, 0.75, 0.3, 1.0])
        )
    );
    observed.resources.clear();
    let layout = sidebar.layout(&observed, [640, 480], &[], &[], &[]);
    assert!(
        layout
            .draws
            .iter()
            .any(|d| matches!(d, SidebarDraw::Text { text, .. } if text == "POWER: ?"))
    );
}

#[test]
fn ini_meter_rejects_missing_unknown_and_entity_counters() {
    let c = compiled(HOUSE);
    for meter in [
        "SupplyCounter=Funds\n",
        "SupplyCounter=Funds\nDemandCounter=Missing\n",
        "SupplyCounter=Funds\nDemandCounter=Stock\n",
    ] {
        let ui = format!("{HOUSE_UI}\n[PowerMeter]\n{meter}");
        assert!(SidebarConfig::compile("meter.ini", &ui, &c.rules, &c.symbols).is_err());
    }
}

#[test]
fn meter_uses_both_observed_values_and_marks_a_shortage() {
    let rules = format!("{HOUSE}\n[Counter:Demand]\nScope=House\nMin=0\nMax=100\nInitial=0\n");
    let c = compiled(&rules);
    let ui = format!("{HOUSE_UI}\n[PowerMeter]\nSupplyCounter=Funds\nDemandCounter=Demand\n");
    let config = SidebarConfig::compile("meter.ini", &ui, &c.rules, &c.symbols).unwrap();
    let mut sidebar = Sidebar::new(config);
    let request = sidebar.ui_request(HouseId(1), &[], None).unwrap();
    assert_eq!(request.house_counters.len(), 2);
    let mut observed = packet(&c, &request, vec![]);
    observed.resources = vec![
        CounterValue {
            counter: c.symbols.counter("Funds").unwrap().0,
            value: 40,
            min: 0,
            max: 100,
        },
        CounterValue {
            counter: c.symbols.counter("Demand").unwrap().0,
            value: 80,
            min: 0,
            max: 100,
        },
    ];
    let layout = sidebar.layout(&observed, [640, 480], &[], &[], &[]);
    assert!(
        layout.draws.iter().any(
            |d| matches!(d, SidebarDraw::Text { text, .. } if text == "POWER: 40/80 LOW POWER")
        )
    );
    assert!(
        layout.draws.iter().any(
            |d| matches!(d, SidebarDraw::Rect { color, .. } if *color == [0.85, 0.2, 0.15, 1.0])
        )
    );
    observed.observer = 0;
    let unauthorized = sidebar.layout(&observed, [640, 480], &[], &[], &[]);
    assert!(
        !unauthorized
            .draws
            .iter()
            .any(|d| matches!(d, SidebarDraw::Text { text, .. } if text.contains("40/80")))
    );
}
