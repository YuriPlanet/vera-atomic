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
        denied: &Default::default(),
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
        denied: &Default::default(),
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
fn unavailable_button_follows_visibility_without_an_ability_or_order() {
    use engine_render_proto::ui::ButtonValue;
    let c = compiled(HOUSE);
    let ui = HOUSE_UI.replace("\r\n", "\n").replace(
        "Ability=BuildPlan\nAction=RequestAbility",
        "Action=Unavailable",
    );
    let parse = |text: &str| SidebarConfig::compile("ui", text, &c.rules, &c.symbols);
    assert!(parse(&ui).is_err());
    let ui = ui.replace(
        "Label=Build",
        "Label=Build\nNote=Needs flight\nNoteKey=UI:MISSING",
    );
    assert!(
        parse(&ui.replace(
            "Action=Unavailable",
            "Action=Unavailable\nAbility=BuildPlan"
        ))
        .is_err()
    );
    let mut sidebar = Sidebar::new(parse(&ui).unwrap());
    let request = sidebar.ui_request(HouseId(0), &[], None).unwrap();
    let mut p = packet(&c, &request, vec![]);
    let slots = [PlacedSlot {
        index: 0,
        rect: [30., 30., 130., 70.],
        clip: [30., 30., 130., 70.],
    }];
    let mut view = GridView {
        panel: sidebar.active_panel(),
        observer: HouseId(0),
        focus: None,
        button_context: request.button_context,
        bounds: [20., 20., 150., 100.],
        viewport: [800, 600],
        slots: &slots,
        columns: 1,
        visible_rows: 1,
        scroll_rows: &mut 0,
        denied: &Default::default(),
        house_abilities: &[],
        pending_blueprints: &[],
        background: false,
    };
    let layout = sidebar.layout_grid(&p, &mut view).unwrap();
    assert!(!layout.grid_visuals[0].enabled);
    assert_eq!(
        sidebar.click_grid(&layout, [40., 40.]),
        SidebarAction::Consumed
    );
    assert!(layout.tooltip([40., 40.]).iter().any(
        |draw| matches!(draw,crate::sidebar::SidebarDraw::Text{text,..} if text=="Needs flight")
    ));
    p.buttons[0].value = ButtonValue::Known {
        visible: false,
        enabled: false,
    };
    let hidden = sidebar.layout_grid(&p, &mut view).unwrap();
    assert_ne!(layout.grid_visuals[0].button, hidden.grid_visuals[0].button);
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
        denied: &Default::default(),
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

#[test]
fn full_cameo_preserves_observed_production_status() {
    use crate::sidebar::{Cameo, SidebarDraw};
    use engine_render_proto::ui::{ButtonValue, ProductionOrder, ProductionPhase, Progress};
    use std::sync::Arc;

    let c = compiled(HOUSE);
    let ui = HOUSE_UI.replace("Label=Build", "Label=Build\nCameo=test.shp");
    let config = SidebarConfig::compile("ui", &ui, &c.rules, &c.symbols).unwrap();
    let mut sidebar = Sidebar::new(config);
    sidebar.cameos.insert(
        "test.shp".into(),
        Arc::new(Cameo::new(
            60,
            48,
            0,
            0,
            vec![255; 60 * 48 * 4],
            vec![0.0; 60 * 48],
        )),
    );
    let request = sidebar.ui_request(HouseId(0), &[], None).unwrap();
    let build = c.symbols.ability("BuildPlan").unwrap();
    let caster = Handle((1_u64 << 32) | 7);
    let candidates = [(caster, build.0)];
    let mut packet = packet(&c, &request, vec![]);
    packet.queues.push(ProductionQueue {
        key: QueueKey::House {
            manager: request.house_managers[0].0,
        },
        capacity: 2,
        orders: vec![ProductionOrder {
            id: 9,
            ability: build.0,
            held: false,
            waiting_for_funds: false,
            progress: Some(Progress {
                whole: 15,
                fraction_q32: 0,
                total: 30,
            }),
            phase: ProductionPhase::Charging,
            assigned: Some(true),
        }],
    });
    let slots = [PlacedSlot {
        index: 0,
        rect: [20.0, 30.0, 80.0, 78.0],
        clip: [20.0, 30.0, 80.0, 78.0],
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
        denied: &Default::default(),
        house_abilities: &candidates,
        pending_blueprints: &[],
        background: false,
    };
    let has_text = |draws: &[SidebarDraw], expected: &str| {
        draws
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text == expected))
    };
    let order = packet.queues[0].orders.pop().unwrap();
    let idle = sidebar.layout_grid(&packet, &mut view).unwrap();
    assert!(idle.grid_visuals[0].caption.is_none() && idle.grid_visuals[0].quantity.is_none());
    let denials = [(build, engine_sim::ProductionDiagnosticKind::ProductLimit)]
        .into_iter()
        .collect();
    view.denied = &denials;
    view.house_abilities = &[];
    let locked = sidebar.layout_grid(&packet, &mut view).unwrap();
    assert!(has_text(
        &locked.tooltip([25.0, 35.0]),
        "Production limit reached"
    ));
    view.house_abilities = &candidates;
    let hint = idle.tooltip([25.0, 35.0]);
    assert!(has_text(&hint, "Build $10"));
    assert_eq!(
        hint.iter()
            .filter(|d| matches!(d, SidebarDraw::Text { .. }))
            .count(),
        1
    );
    view.background = true;
    let idle_card = sidebar.layout_grid(&packet, &mut view).unwrap();
    assert!(has_text(&idle_card.draws, "0/2"));
    view.background = false;
    packet.queues[0].orders.push(ProductionOrder {
        ability: u32::MAX,
        ..order
    });
    let other = sidebar.layout_grid(&packet, &mut view).unwrap();
    assert!(other.grid_visuals[0].caption.is_none() && other.grid_visuals[0].quantity.is_none());
    packet.queues[0].orders[0] = order;
    let running = sidebar.layout_grid(&packet, &mut view).unwrap();
    assert!(
        running
            .draws
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Cameo { rect, .. } if *rect == slots[0].rect))
    );
    let visual = &running.grid_visuals[0];
    assert_eq!(visual.progress, Some(0.5));
    assert!(visual.caption.is_none() && visual.quantity.is_none());
    assert!(!running.draws.iter().any(|draw| matches!(draw, SidebarDraw::Rect { rect, color } if *color == [0.2, 0.75, 0.3, 1.0] && rect[2] - rect[0] == 27.0)));
    packet.queues[0].orders.push(ProductionOrder {
        id: 10,
        phase: ProductionPhase::Queued,
        ..order
    });
    let twice = sidebar.layout_grid(&packet, &mut view).unwrap();
    assert_eq!(twice.grid_visuals[0].quantity, Some(2));
    packet.queues[0].orders[0].ability = u32::MAX;
    let later = sidebar.layout_grid(&packet, &mut view).unwrap();
    assert_eq!(later.grid_visuals[0].quantity, Some(1));
    assert!(later.grid_visuals[0].caption.is_none() && later.grid_visuals[0].progress.is_none());
    packet.queues[0].orders.pop();
    packet.queues[0].orders[0] = order;

    packet.queues[0].orders[0].held = true;
    let held = sidebar.layout_grid(&packet, &mut view).unwrap();
    assert!(held.grid_visuals[0].held);
    assert_eq!(held.grid_visuals[0].caption.as_deref(), Some("ON HOLD"));
    assert!(held.grid_visuals[0].quantity.is_none());
    assert_eq!(held.grid_visuals[0].progress, Some(0.5));

    packet.queues[0].orders[0].held = false;
    packet.buttons[0].value = ButtonValue::Known {
        visible: true,
        enabled: false,
    };
    let disabled = sidebar.layout_grid(&packet, &mut view).unwrap();
    assert!(!disabled.grid_visuals[0].enabled);
    assert!(!disabled.grid_visuals[0].enabled && !disabled.grid_visuals[0].ready);

    #[cfg(feature = "window")]
    assert!(!sidebar.panel_ready(sidebar.active_panel()));
    sidebar.set_ready_blueprints(vec![(build, Handle((2_u64 << 32) | 8), None)]);
    #[cfg(feature = "window")]
    assert!(sidebar.panel_ready(sidebar.active_panel()));
    let ready = sidebar.layout_grid(&packet, &mut view).unwrap();
    assert!(ready.grid_visuals[0].ready);
    assert_eq!(ready.grid_visuals[0].caption.as_deref(), Some("READY"));
    assert_eq!(ready.grid_visuals[0].progress, None);
}
