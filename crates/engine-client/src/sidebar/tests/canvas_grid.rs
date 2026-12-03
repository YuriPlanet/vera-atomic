// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{HOUSE, HOUSE_UI, compiled, id, packet};
use crate::sidebar::{GridView, Sidebar, SidebarAction, SidebarConfig};
use crate::ui_canvas::layout::PlacedSlot;
use engine_render_proto::{
    Handle,
    ui::{ProductionQueue, QueueKey, SelectedEntity},
};
use engine_sim::{HouseId, UiButtonContext};

#[test]
fn fixed_and_active_grids_keep_independent_context_scroll_and_actions() {
    let c = compiled(HOUSE);
    let config = SidebarConfig::compile("ui", HOUSE_UI, &c.rules, &c.symbols).unwrap();
    let mut sidebar = Sidebar::new(config);
    let panels = sidebar.panel_info();
    assert_eq!(panels.len(), 2);
    assert_eq!(sidebar.active_panel(), panels[0].id);
    assert!(panels[1].tactical_tab.is_none());
    let active_request = sidebar.ui_request(HouseId(0), &[], None).unwrap();
    let plan = id((1u64 << 32) | 8);
    let fixed_request = sidebar
        .ui_request_for(panels[1].id, HouseId(0), &[plan], Some(plan))
        .unwrap();
    assert_eq!(sidebar.active_panel(), panels[0].id);
    let fixed_packet = packet(
        &c,
        &fixed_request,
        vec![SelectedEntity {
            entity: Handle(plan.to_wire()),
            template: c.symbols.template("Plan").unwrap().0,
            health: None,
            bindings: vec![],
            binding_errors: vec![],
            abilities: vec![],
            statuses: vec![],
        }],
    );
    let slots = [PlacedSlot {
        index: 0,
        rect: [30.0, 30.0, 130.0, 70.0],
        clip: [30.0, 30.0, 130.0, 70.0],
    }];
    let mut fixed_scroll = 0;
    let pending = [Handle(plan.to_wire())];
    let mut fixed = GridView {
        panel: panels[1].id,
        observer: HouseId(0),
        focus: Some(plan),
        button_context: fixed_request.button_context,
        bounds: [20.0, 20.0, 150.0, 100.0],
        viewport: [800, 600],
        slots: &slots,
        columns: 1,
        visible_rows: 1,
        scroll_rows: &mut fixed_scroll,
        house_abilities: &[],
        pending_blueprints: &pending,
        background: true,
    };
    let fixed_layout = sidebar.layout_grid(&fixed_packet, &mut fixed).unwrap();
    assert_eq!(
        sidebar.click_grid(&fixed_layout, [40.0, 40.0]),
        SidebarAction::PreviewBlueprint {
            entity: Handle(plan.to_wire()),
            ability: None
        }
    );
    assert!(
        !fixed_layout.tooltip([40.0, 40.0]).is_empty(),
        "left-docked grid tooltip must remain visible"
    );
    fixed.button_context = UiButtonContext::House;
    assert!(sidebar.layout_grid(&fixed_packet, &mut fixed).is_none());
    fixed.button_context = fixed_request.button_context;
    fixed.observer = HouseId(1);
    assert!(sidebar.layout_grid(&fixed_packet, &mut fixed).is_none());

    let mut p = packet(&c, &active_request, vec![]);
    let ability = c.symbols.ability("BuildPlan").unwrap();
    let caster = Handle(1);
    p.queues.push(ProductionQueue {
        key: QueueKey::House {
            manager: active_request.house_managers[0].0,
        },
        capacity: 2,
        orders: vec![],
    });
    let candidates = [(caster, ability.0)];
    let mut first_scroll = 0;
    let mut second_scroll = 1;
    let mut first = GridView {
        panel: panels[0].id,
        observer: HouseId(0),
        focus: None,
        button_context: active_request.button_context,
        bounds: [20.0, 20.0, 150.0, 100.0],
        viewport: [800, 600],
        slots: &slots,
        columns: 1,
        visible_rows: 1,
        scroll_rows: &mut first_scroll,
        house_abilities: &candidates,
        pending_blueprints: &[],
        background: true,
    };
    let first_layout = sidebar.layout_grid(&p, &mut first).unwrap();
    assert_eq!(
        sidebar.click_grid(&first_layout, [40.0, 40.0]),
        SidebarAction::RequestAbility { caster, ability }
    );
    let mut second = GridView {
        scroll_rows: &mut second_scroll,
        ..first
    };
    let second_layout = sidebar.layout_grid(&p, &mut second).unwrap();
    assert!(first_layout.draws.iter().any(
        |draw| matches!(draw, crate::sidebar::SidebarDraw::Text { text, .. } if text == "Build")
    ));
    assert!(second_layout.draws.iter().any(|draw| matches!(draw, crate::sidebar::SidebarDraw::Text { text, .. } if text == "Mark Entity")));
    assert_eq!((first_scroll, second_scroll), (0, 1));
    assert!(sidebar.set_active_panel(panels[1].id));
    assert_eq!(
        sidebar.click_grid(&fixed_layout, [40.0, 40.0]),
        SidebarAction::Consumed
    );
}

#[test]
fn skinned_cameo_fills_slot_and_missing_art_keeps_vector_fallback() {
    use crate::sidebar::{Cameo, SidebarDraw};
    use std::sync::Arc;

    let c = compiled(HOUSE);
    let ui = HOUSE_UI.replace("Label=Build", "Label=Build\nCameo=test.shp");
    let config = SidebarConfig::compile("ui", &ui, &c.rules, &c.symbols).unwrap();
    let mut sidebar = Sidebar::new(config);
    sidebar.cameos.insert(
        "test.shp".into(),
        Arc::new(Cameo::new(
            30,
            24,
            0,
            0,
            vec![0; 30 * 24 * 4],
            vec![0.0; 30 * 24],
        )),
    );
    let request = sidebar.ui_request(HouseId(0), &[], None).unwrap();
    let p = packet(&c, &request, vec![]);
    let slots = [PlacedSlot {
        index: 0,
        rect: [20.0, 30.0, 80.0, 78.0],
        clip: [20.0, 30.0, 75.0, 78.0],
    }];
    let mut scroll = 0;
    let mut view = GridView {
        panel: sidebar.active_panel(),
        observer: HouseId(0),
        focus: None,
        button_context: request.button_context,
        bounds: [0.0, 0.0, 100.0, 100.0],
        viewport: [800, 600],
        slots: &slots,
        columns: 1,
        visible_rows: 1,
        scroll_rows: &mut scroll,
        house_abilities: &[],
        pending_blueprints: &[],
        background: false,
    };
    let skinned = sidebar.layout_grid(&p, &mut view).unwrap();
    assert!(
        skinned
            .draws
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Cameo { rect, clip, .. }
        if *rect == slots[0].rect && *clip == slots[0].clip))
    );
    assert!(
        !skinned
            .draws
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text == "Build"))
    );
    assert!(!skinned.tooltip([25.0, 35.0]).is_empty());

    view.background = true;
    let modern = sidebar.layout_grid(&p, &mut view).unwrap();
    assert!(
        modern
            .draws
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text == "Bui"))
    );
    assert!(
        modern
            .tooltip([25.0, 35.0])
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text == "Build"))
    );
    assert!(
        modern
            .draws
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Cameo { rect, .. } if *rect != slots[0].rect))
    );

    sidebar.cameos.clear();
    view.background = false;
    let missing = sidebar.layout_grid(&p, &mut view).unwrap();
    assert!(
        missing
            .draws
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text == "Build"))
    );
    assert!(
        !missing
            .draws
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Cameo { .. }))
    );
}
