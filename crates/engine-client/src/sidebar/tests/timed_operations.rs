// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{ENTITY, ENTITY_UI, ability, compiled, id, packet};
use crate::sidebar::{Sidebar, SidebarAction, SidebarConfig, SidebarDraw};
use engine_render_proto::{
    Handle,
    ui::{AbilityPhase, ButtonValue, SelectedEntity, StatusRemaining},
};
use engine_schema::RuleKind;
use engine_sim::HouseId;

#[test]
fn finite_timer_and_cast_controls_use_the_focused_caster() {
    let c = compiled(&format!("{ENTITY}\n[Status:Timer]\nDuration=10\n"));
    let ui = ENTITY_UI.replace(
        "RuleButton=MarkEntityButton",
        "RuleButton=MarkEntityButton\nTimerStatus=Timer",
    );
    let config = SidebarConfig::compile("ui", &ui, &c.rules, &c.symbols).unwrap();
    let bad = ui.replace("TimerStatus=Timer", "TimerStatus=Missing");
    assert!(SidebarConfig::compile("ui", &bad, &c.rules, &c.symbols).is_err());
    let status = c
        .symbols
        .iter()
        .find(|s| s.kind == RuleKind::Status && s.name == "Timer")
        .unwrap()
        .id;
    let mark = c.symbols.ability("MarkEntity").unwrap();
    let a = id((1_u64 << 32) | 7);
    let b = id((1_u64 << 32) | 8);
    let mut sidebar = Sidebar::new(config);
    let request = sidebar.ui_request(HouseId(0), &[a, b], Some(b)).unwrap();
    assert_eq!(request.statuses.len(), 1);
    let make_entity = |entity, remaining| {
        let mut view = ability(mark.0);
        view.cast = Some(42);
        view.phase = AbilityPhase::WaitingTarget;
        view.waiting_for_funds = true;
        view.busy = true;
        SelectedEntity {
            entity: Handle(entity),
            template: c.symbols.template("Scout").unwrap().0,
            health: None,
            bindings: vec![],
            binding_errors: vec![],
            abilities: vec![view],
            statuses: vec![StatusRemaining {
                status,
                remaining,
                total: 10,
            }],
        }
    };
    let mut p = packet(
        &c,
        &request,
        vec![make_entity(a.to_wire(), 9), make_entity(b.to_wire(), 5)],
    );
    let point = [685.0, 57.0];
    let layout = sidebar.layout(&p, [800, 600], &[], &[], &[]);
    assert!(layout.grid_visuals[1].waiting_for_funds);
    assert!(!layout.grid_visuals[1].held);
    assert_eq!(layout.grid_visuals[1].progress, Some(0.5));
    assert_eq!(
        sidebar.right_click(&layout, point),
        SidebarAction::CastHold {
            caster: Handle(b.to_wire()),
            cast: 42,
            held: true
        }
    );
    assert!(layout.draws.iter().any(|d| matches!(d, SidebarDraw::Rect { rect, color } if *color == [0.2, 0.75, 0.3, 1.0] && (rect[2]-rect[0]-54.0).abs() < 1.0)));
    p.selected[1].abilities[0].held = Some(true);
    let layout = sidebar.layout(&p, [800, 600], &[], &[], &[]);
    assert!(layout.grid_visuals[1].held);
    assert_eq!(
        sidebar.right_click(&layout, point),
        SidebarAction::CastCancel {
            caster: Handle(b.to_wire()),
            cast: 42
        }
    );
    assert_eq!(
        sidebar.click(&layout, point),
        SidebarAction::CastHold {
            caster: Handle(b.to_wire()),
            cast: 42,
            held: false
        }
    );
    p.selected[1].abilities[0].held = None;
    let layout = sidebar.layout(&p, [800, 600], &[], &[], &[]);
    assert_eq!(sidebar.right_click(&layout, point), SidebarAction::Consumed);
    p.buttons[1].value = ButtonValue::Known {
        visible: false,
        enabled: false,
    };
    let layout = sidebar.layout(&p, [800, 600], &[], &[], &[]);
    assert!(
        !layout
            .draws
            .iter()
            .any(|d| matches!(d, SidebarDraw::Text { text, .. } if text == "Mark Entity"))
    );
    let empty = sidebar.ui_request(HouseId(0), &[], None).unwrap();
    assert!(empty.buttons.is_empty());
}
