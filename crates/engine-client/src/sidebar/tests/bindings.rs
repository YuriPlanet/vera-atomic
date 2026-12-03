// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{ENTITY, ENTITY_UI, HOUSE, HOUSE_UI, ability, compiled, id, packet};
use crate::sidebar::{Sidebar, SidebarAction, SidebarConfig, SidebarDraw, SidebarHit};
use engine_render_proto::{
    Gauge, Handle,
    ui::{
        Ability, AbilityPhase, ButtonValue, ProductionOrder, ProductionPhase, ProductionQueue,
        Progress, QueueKey, SelectedEntity,
    },
};
use engine_sim::{EntityId, HouseId, UiButtonContext};

#[test]
fn fixture_layout_requests_house_context_draws_real_progress_and_hits() {
    let c = compiled(HOUSE);
    let config = SidebarConfig::compile("house.ui.ini", HOUSE_UI, &c.rules, &c.symbols).unwrap();
    let mut sidebar = Sidebar::new(config);
    let req = sidebar.ui_request(HouseId(0), &[], None).unwrap();
    assert_eq!(req.buttons.len(), 3);
    assert_eq!(req.house_managers.len(), 1);
    assert_eq!(req.house_counters.len(), 1);
    assert!(matches!(req.button_context, UiButtonContext::House));
    let build = c.symbols.ability("BuildPlan").unwrap();
    let caster = Handle((1_u64 << 32) | 7);
    let mut p = packet(&c, &req, vec![]);
    p.queues.push(ProductionQueue {
        key: QueueKey::House {
            manager: req.house_managers[0].0,
        },
        capacity: 2,
        orders: vec![ProductionOrder {
            held: false,
            waiting_for_funds: false,
            id: 9,
            ability: build.0,
            progress: Some(Progress {
                whole: 15,
                fraction_q32: 0,
                total: 30,
            }),
            phase: ProductionPhase::Charging,
            assigned: Some(true),
        }],
    });
    let layout = sidebar.layout(&p, [800, 600], &[(caster, build.0)], &[], &[]);
    assert_eq!(layout.grid_visuals[0].progress, Some(0.5));
    assert!(!layout.grid_visuals[0].held && !layout.grid_visuals[0].waiting_for_funds);
    assert!(layout.contains([799.0, 500.0]));
    assert!(!layout.contains([559.0, 50.0]));
    assert!(layout.draws.iter().any(|draw| matches!(draw, SidebarDraw::Rect { rect, color } if *color == [0.2, 0.75, 0.3, 1.0] && (rect[2] - rect[0] - 54.0).abs() < 1.0)));
    assert_eq!(
        sidebar.click(&layout, [565.0, 45.0]),
        SidebarAction::RequestAbility {
            caster,
            ability: build
        }
    );
    let key = p.queues[0].key;
    assert_eq!(
        sidebar.right_click(&layout, [565.0, 45.0]),
        SidebarAction::ProductionHold {
            key,
            order: 9,
            held: true
        }
    );
    let point = [565.0, 45.0];
    p.queues[0].capacity = 1;
    let full_layout = sidebar.layout(&p, [800, 600], &[(caster, build.0)], &[], &[]);
    assert_eq!(full_layout.identity_at(point), None);
    let pressed = full_layout.production_action_at(point);
    assert_eq!(
        pressed,
        Some(SidebarAction::ProductionHold {
            key,
            order: 9,
            held: true,
        })
    );
    p.queues[0].orders[0].id = 10;
    let replacement = sidebar.layout(&p, [800, 600], &[(caster, build.0)], &[], &[]);
    assert_ne!(replacement.production_action_at(point), pressed);
    p.queues[0].orders[0].id = 9;
    p.queues[0].orders[0].held = true;
    p.queues[0].orders[0].phase = ProductionPhase::Paused;
    let held_layout = sidebar.layout(&p, [800, 600], &[], &[], &[]);
    assert!(held_layout.grid_visuals[0].held);
    assert_eq!(
        sidebar.click(&held_layout, [565.0, 45.0]),
        SidebarAction::ProductionHold {
            key,
            order: 9,
            held: false
        }
    );
    assert_eq!(
        sidebar.right_click(&held_layout, [565.0, 45.0]),
        SidebarAction::ProductionCancel { key, order: 9 }
    );
    assert_eq!(
        sidebar.click(&layout, [799.0, 500.0]),
        SidebarAction::Consumed
    );
    assert_eq!(
        sidebar.click(&layout, [559.0, 50.0]),
        SidebarAction::Ignored
    );
    assert_eq!(
        sidebar.click(&layout, [740.0, 10.0]),
        SidebarAction::PanelChanged
    );
    assert_eq!(
        sidebar.click(&layout, [565.0, 45.0]),
        SidebarAction::Consumed
    );
}

#[test]
fn ready_production_tile_opens_matching_blueprint_and_exposes_details() {
    let c = compiled(HOUSE);
    let config = SidebarConfig::compile("house.ui.ini", HOUSE_UI, &c.rules, &c.symbols).unwrap();
    let mut sidebar = Sidebar::new(config);
    let req = sidebar.ui_request(HouseId(0), &[], None).unwrap();
    let build = c.symbols.ability("BuildPlan").unwrap();
    let template = c.symbols.template("Plan").unwrap();
    let blueprint = Handle((2_u64 << 32) | 8);
    assert!(matches!(
        sidebar.placement_for(template.0 as usize),
        Some((_, None))
    ));
    assert!(sidebar.production_outputs().contains(&(build, template.0)));
    sidebar.set_ready_blueprints(vec![(build, blueprint, None)]);
    let mut p = packet(&c, &req, vec![]);
    p.queues.push(ProductionQueue {
        key: QueueKey::House {
            manager: req.house_managers[0].0,
        },
        capacity: 2,
        orders: vec![ProductionOrder {
            id: 91,
            ability: build.0,
            progress: None,
            phase: ProductionPhase::Charging,
            assigned: Some(true),
            held: false,
            waiting_for_funds: false,
        }],
    });
    let layout = sidebar.layout(&p, [800, 600], &[], &[], &[]);
    assert_eq!(
        sidebar.click(&layout, [565.0, 45.0]),
        SidebarAction::PreviewBlueprint {
            entity: blueprint,
            ability: None
        }
    );
    let key = p.queues[0].key;
    let point = [565.0, 45.0];
    let pressed = layout.production_action_at(point);
    assert_eq!(
        pressed,
        Some(SidebarAction::ProductionHold {
            key,
            order: 91,
            held: true
        })
    );
    assert_eq!(sidebar.right_click(&layout, point), pressed.unwrap());
    p.queues[0].orders[0].id = 92;
    let replacement = sidebar.layout(&p, [800, 600], &[], &[], &[]);
    assert_ne!(replacement.production_action_at(point), pressed);
    p.queues[0].orders[0].held = true;
    let held = sidebar.layout(&p, [800, 600], &[], &[], &[]);
    assert_eq!(
        sidebar.click(&held, point),
        SidebarAction::PreviewBlueprint {
            entity: blueprint,
            ability: None
        }
    );
    assert_eq!(
        sidebar.right_click(&held, point),
        SidebarAction::ProductionCancel { key, order: 92 }
    );
    let tooltip = layout.tooltip([565.0, 45.0]);
    assert!(
        tooltip
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text == "Build"))
    );
    assert!(
        tooltip
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text == "Funds: 10"))
    );
    assert!(
        tooltip
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text == "READY"))
    );
    assert!(
        tooltip
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text.contains("Scout")))
    );
}

#[test]
fn entity_queue_and_preview_require_focused_live_pending_entity() {
    let c = compiled(ENTITY);
    let config = SidebarConfig::compile("entity.ui.ini", ENTITY_UI, &c.rules, &c.symbols).unwrap();
    let mut sidebar = Sidebar::new(config);
    let scout = id((1_u64 << 32) | 7);
    let req = sidebar
        .ui_request(HouseId(0), &[scout], Some(scout))
        .unwrap();
    assert!(matches!(req.button_context, UiButtonContext::Entity(e) if e == scout));
    assert!(req.house_managers.is_empty());
    let build = c.symbols.ability("BuildPlan").unwrap();
    let manager = c.rules.abilities[build.0 as usize].queue_manager.unwrap().0;
    let mark = c.symbols.ability("MarkEntity").unwrap();
    let area = c.symbols.ability("MarkArea").unwrap();
    let selected = SelectedEntity {
        entity: Handle(scout.to_wire()),
        template: c.symbols.template("Scout").unwrap().0,
        health: Some(Gauge {
            current: 25,
            maximum: 100,
        }),
        bindings: vec![],
        binding_errors: vec![],
        abilities: vec![ability(mark.0), ability(area.0)],
        statuses: vec![],
    };
    let mut p = packet(&c, &req, vec![selected]);
    p.queues.push(ProductionQueue {
        key: QueueKey::Entity {
            entity: Handle(scout.to_wire()),
            manager,
        },
        capacity: 2,
        orders: vec![],
    });
    let layout = sidebar.layout(&p, [800, 600], &[], &[], &[]);
    assert_eq!(
        sidebar.click(&layout, [565.0, 57.0]),
        SidebarAction::RequestAbility {
            caster: Handle(scout.to_wire()),
            ability: build
        }
    );
    assert_eq!(
        sidebar.click(&layout, [740.0, 10.0]),
        SidebarAction::PanelChanged
    );
    let plan = id((2_u64 << 32) | 8);
    let req = sidebar.ui_request(HouseId(0), &[plan], Some(plan)).unwrap();
    let selected = SelectedEntity {
        entity: Handle(plan.to_wire()),
        template: c.symbols.template("Plan").unwrap().0,
        health: None,
        bindings: vec![],
        binding_errors: vec![],
        abilities: vec![],
        statuses: vec![],
    };
    let p = packet(&c, &req, vec![selected]);
    let already_placed = sidebar.layout(&p, [800, 600], &[], &[], &[]);
    assert_eq!(
        sidebar.click(&already_placed, [565.0, 57.0]),
        SidebarAction::Consumed
    );
    let pending = sidebar.layout(&p, [800, 600], &[], &[Handle(plan.to_wire())], &[]);
    assert_eq!(
        sidebar.click(&pending, [565.0, 57.0]),
        SidebarAction::PreviewBlueprint {
            entity: Handle(plan.to_wire()),
            ability: None,
        }
    );
}

#[test]
fn unknown_disabled_stale_and_foreign_ui_never_produce_commands() {
    let c = compiled(HOUSE);
    let mut sidebar =
        Sidebar::new(SidebarConfig::compile("ui", HOUSE_UI, &c.rules, &c.symbols).unwrap());
    let req = sidebar.ui_request(HouseId(0), &[], None).unwrap();
    let build = c.symbols.ability("BuildPlan").unwrap();
    let caster = Handle(1);
    let mut p = packet(&c, &req, vec![]);
    p.queues.push(ProductionQueue {
        key: QueueKey::House {
            manager: req.house_managers[0].0,
        },
        capacity: 1,
        orders: vec![],
    });
    p.buttons[0].value = ButtonValue::BudgetExceeded;
    let layout = sidebar.layout(&p, [800, 600], &[(caster, build.0)], &[], &[]);
    assert_eq!(
        sidebar.click(&layout, [565.0, 45.0]),
        SidebarAction::Consumed
    );
    let mut foreign = p.clone();
    foreign.observer = 1;
    let wrong = sidebar.layout(&foreign, [800, 600], &[(caster, build.0)], &[], &[]);
    assert_eq!(
        sidebar.click(&wrong, [565.0, 45.0]),
        SidebarAction::Consumed
    );
    sidebar.ui_request(HouseId(0), &[], None).unwrap();
    assert_eq!(
        sidebar.click(&layout, [565.0, 45.0]),
        SidebarAction::Consumed
    );
}

#[test]
fn house_skill_uses_chosen_caster_state_instead_of_focused_entity() {
    let c = compiled(HOUSE);
    let mut sidebar =
        Sidebar::new(SidebarConfig::compile("ui", HOUSE_UI, &c.rules, &c.symbols).unwrap());
    let a = id((1_u64 << 32) | 7);
    let b = id((1_u64 << 32) | 8);
    let request = sidebar.ui_request(HouseId(0), &[a, b], Some(b)).unwrap();
    let mark = c.symbols.ability("MarkEntity").unwrap();
    let selected = |entity: EntityId, skill: Ability| SelectedEntity {
        entity: Handle(entity.to_wire()),
        template: c.symbols.template("Scout").unwrap().0,
        health: None,
        bindings: vec![],
        binding_errors: vec![],
        abilities: vec![skill],
        statuses: vec![],
    };
    let mut a_skill = ability(mark.0);
    a_skill.phase = AbilityPhase::Cooldown;
    a_skill.progress = Some(Progress {
        whole: 15,
        fraction_q32: 0,
        total: 30,
    });
    let mut packet = packet(
        &c,
        &request,
        vec![selected(a, a_skill), selected(b, ability(mark.0))],
    );
    let candidates = [(Handle(a.to_wire()), mark.0)];
    let unavailable = sidebar.layout(&packet, [800, 600], &candidates, &[], &[]);
    assert_eq!(
        sidebar.click(&unavailable, [685.0, 45.0]),
        SidebarAction::Consumed
    );
    assert!(
        unavailable
            .draws
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text == "COOLDOWN"))
    );
    assert!(unavailable.draws.iter().any(|draw| matches!(draw, SidebarDraw::Rect { rect, color } if *color == [0.2, 0.75, 0.3, 1.0] && (rect[2] - rect[0] - 54.0).abs() < 1.0)));
    packet.selected[0].abilities[0] = ability(mark.0);
    let available = sidebar.layout(&packet, [800, 600], &candidates, &[], &[]);
    let action = SidebarAction::RequestAbility {
        caster: Handle(a.to_wire()),
        ability: mark,
    };
    assert_eq!(sidebar.click(&available, [685.0, 45.0]), action);
    assert_eq!(
        available.identity_at([685.0, 45.0]),
        Some(SidebarHit::Button(action))
    );
    assert_eq!(unavailable.identity_at([685.0, 45.0]), None);
    let area = c.symbols.ability("MarkArea").unwrap();
    packet.selected[0].abilities.push(ability(area.0));
    packet.buttons[0].value = ButtonValue::Known {
        visible: false,
        enabled: false,
    };
    let reordered = sidebar.layout(
        &packet,
        [800, 600],
        &[(Handle(a.to_wire()), mark.0), (Handle(a.to_wire()), area.0)],
        &[],
        &[],
    );
    assert_eq!(
        reordered.identity_at([685.0, 45.0]),
        Some(SidebarHit::Button(SidebarAction::RequestAbility {
            caster: Handle(a.to_wire()),
            ability: area
        }))
    );
    assert_ne!(
        available.identity_at([685.0, 45.0]),
        reordered.identity_at([685.0, 45.0])
    );
    packet.selected.remove(0);
    packet.buttons[0].value = ButtonValue::Known {
        visible: true,
        enabled: true,
    };
    let missing = sidebar.layout(&packet, [800, 600], &candidates, &[], &[]);
    assert_eq!(
        sidebar.click(&missing, [685.0, 45.0]),
        SidebarAction::Consumed
    );
    assert!(
        missing.draws.iter().any(
            |draw| matches!(draw, SidebarDraw::Text { text, .. } if text.starts_with("ABILITY"))
        )
    );
}

#[test]
fn default_blueprint_focus_only_applies_to_dedicated_nonempty_preview_pages() {
    let c = compiled(HOUSE);
    let config = SidebarConfig::compile("ui", HOUSE_UI, &c.rules, &c.symbols).unwrap();
    let mut sidebar = Sidebar::new(config.clone());
    assert!(!sidebar.uses_blueprint_as_default_focus());
    let req = sidebar.ui_request(HouseId(0), &[], None).unwrap();
    let p = packet(&c, &req, vec![]);
    let layout = sidebar.layout(&p, [800, 600], &[], &[], &[]);
    assert_eq!(
        sidebar.click(&layout, [740.0, 10.0]),
        SidebarAction::PanelChanged
    );
    assert!(sidebar.uses_blueprint_as_default_focus());

    let mut mixed = config.clone();
    let mut extra = mixed
        .buttons
        .iter()
        .find(|button| button.panel == 0)
        .unwrap()
        .clone();
    extra.panel = 1;
    mixed.buttons.push(extra);
    let mut mixed = Sidebar::new(mixed);
    mixed.active = 1;
    assert!(!mixed.uses_blueprint_as_default_focus());
    let mut empty = config;
    empty.buttons.retain(|button| button.panel != 1);
    let mut empty = Sidebar::new(empty);
    empty.active = 1;
    assert!(!empty.uses_blueprint_as_default_focus());
}
