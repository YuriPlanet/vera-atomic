// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::session::ui::UiRequest;
use engine_render_proto::{
    Gauge,
    ui::{
        Ability, AbilityPhase, Button, ButtonValue, ProductionOrder, ProductionPhase,
        ProductionQueue, Progress, QueueKey, SelectedEntity, UiBindingPacket,
    },
};
use engine_schema::{Compilation, IniLayer, compile_layers};

const BASE: &str = include_str!("../bin/support/demo.ini");
const HOUSE: &str = include_str!("../../tests/fixtures/sidebar-house.ini");
const ENTITY: &str = include_str!("../../tests/fixtures/sidebar-entity.ini");
const HOUSE_UI: &str = include_str!("../../tests/fixtures/sidebar-house.ui.ini");
const ENTITY_UI: &str = include_str!("../../tests/fixtures/sidebar-entity.ui.ini");

fn compiled(rules: &str) -> Compilation {
    compile_layers(&[
        IniLayer {
            name: "demo.ini",
            text: BASE,
        },
        IniLayer {
            name: "fixture.ini",
            text: rules,
        },
    ])
    .unwrap()
}
fn id(bits: u64) -> EntityId {
    EntityId::from_wire(bits).unwrap()
}
fn ability(id: u32) -> Ability {
    Ability {
        ability: id,
        cast: None,
        phase: AbilityPhase::Idle,
        progress: None,
        stage: None,
        selected: None,
        cooldown_until: None,
        waiting_for_funds: false,
        suspended: false,
        zero_speed: false,
        busy: false,
    }
}
fn packet(c: &Compilation, request: &UiRequest, selected: Vec<SelectedEntity>) -> UiBindingPacket {
    let mut buttons: Vec<_> = request
        .buttons
        .iter()
        .map(|id| {
            let def = &c.rules.ui_buttons[id.0 as usize];
            Button {
                id: id.0,
                panel: def.panel.map(|p| p.0),
                sort_weight: def.sort_weight,
                value: ButtonValue::Known {
                    visible: true,
                    enabled: true,
                },
            }
        })
        .collect();
    buttons.sort_unstable_by_key(|button| (button.panel, button.sort_weight, button.id));
    UiBindingPacket {
        frame: 10,
        observer: request.observer.0,
        resources: vec![],
        selected,
        queues: vec![],
        buttons,
        binding_budget_exhausted: false,
    }
}

#[test]
fn cameo_uses_read_only_shp_palette_and_missing_art_falls_back() {
    use engine_assets::{ArchiveSource, AssetError, SharedBytes};
    struct Assets(bool);
    impl ArchiveSource for Assets {
        fn read(&self, name: &str, _max: usize) -> Result<Option<SharedBytes>, AssetError> {
            if !self.0 {
                return Ok(None);
            }
            let bytes = if name == "cameo.pal" {
                vec![21u8; 768]
            } else if name == "test.shp" {
                let mut bytes = Vec::new();
                for value in [0u16, 2, 2, 1, 0, 0, 2, 2] {
                    bytes.extend(value.to_le_bytes());
                }
                bytes.extend([0u8; 12]);
                bytes.extend(32u32.to_le_bytes());
                bytes.extend([1, 2, 3, 0]);
                bytes
            } else {
                return Ok(None);
            };
            Ok(Some(SharedBytes::from(Arc::<[u8]>::from(bytes))))
        }
    }
    let c = compiled(HOUSE);
    let ui = HOUSE_UI.replace("Label=Build", "Label=Build\nCameo=test.shp");
    let config = SidebarConfig::compile("house.ui.ini", &ui, &c.rules, &c.symbols).unwrap();
    let mut sidebar = Sidebar::new(config);
    sidebar.load_cameos(&Assets(true));
    let image = sidebar.cameos.get("test.shp").expect("decoded icon");
    assert_eq!((image.width, image.height), (2, 2));
    assert_eq!(
        image
            .runs
            .iter()
            .map(|(_, left, right, _)| right - left)
            .sum::<u16>(),
        3
    );
    sidebar.load_cameos(&Assets(false));
    assert!(sidebar.cameos.is_empty());
}

#[test]
fn font_path_is_relative_to_the_sidebar_file() {
    let c = compiled(HOUSE);
    let ui = HOUSE_UI.replace("[Sidebar]", "[Sidebar]\nFont=fonts/ui.ttf");
    let config = SidebarConfig::compile("scenario/sidebar.ini", &ui, &c.rules, &c.symbols).unwrap();
    let sidebar = Sidebar::new(config);
    assert_eq!(
        sidebar.font_path(),
        Some(std::path::Path::new("scenario/fonts/ui.ttf"))
    );
    let invalid = HOUSE_UI.replace("[Sidebar]", "[Sidebar]\nFont=../outside.ttf");
    assert!(
        SidebarConfig::compile("scenario/sidebar.ini", &invalid, &c.rules, &c.symbols).is_err()
    );
}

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
fn localized_labels_hints_and_literal_fallback_reach_layout() {
    let compiled = compiled(HOUSE);
    let ui = HOUSE_UI
        .replace("Label=Commands", "LabelKey=UI:CommandTab")
        .replace("Label=Build", "Label=Build\nLabelKey=UI:BuildButton")
        .replace("Label=Funds", "LabelKey=UI:Credits\nLabel=Funds");
    let strings = StringTable::compile(
        None,
        Some((
            "strings.ini",
            "[Strings]\nUI:CommandTab=指令\nUI:BuildButton=建造\nUI:SelectTarget=选择目标",
        )),
    )
    .unwrap();
    let config = SidebarConfig::compile_with_strings(
        "house.ui.ini",
        &ui,
        &compiled.rules,
        &compiled.symbols,
        &strings,
    )
    .unwrap();
    let mut sidebar = Sidebar::new(config);
    let request = sidebar.ui_request(HouseId(0), &[], None).unwrap();
    let packet = packet(&compiled, &request, vec![]);
    let layout = sidebar.layout_with_hints(
        &packet,
        [800, 600],
        &[],
        &[],
        &[("UI:SELECTTARGET", "SELECT TARGET")],
    );
    let labels = layout
        .draws
        .iter()
        .filter_map(|draw| match draw {
            SidebarDraw::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(labels.contains(&"指令"));
    assert!(labels.contains(&"建造"));
    assert!(labels.contains(&"Funds: ?"));
    assert!(labels.contains(&"选择目标"));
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
fn invalid_names_scopes_actions_and_selection_are_reported() {
    let c = compiled(HOUSE);
    for bad in [
        HOUSE_UI.replace("RulePanel=Commands", "RulePanel=Missing"),
        HOUSE_UI.replace("Counter=Funds", "Counter=Stock"),
        HOUSE_UI.replace("Action=RequestAbility", "Action=Untrusted"),
        HOUSE_UI.replace("Context=Entity", "Context=House"),
        HOUSE_UI.replace(
            "Action=PreviewBlueprint",
            "Action=PreviewBlueprint\nAbility=MarkEntity",
        ),
        HOUSE_UI.replace(
            "Action=PreviewBlueprint",
            "Action=PreviewBlueprint\nAbility=MarkArea",
        ),
    ] {
        assert!(SidebarConfig::compile("bad.ui.ini", &bad, &c.rules, &c.symbols).is_err());
    }
    let mut sidebar =
        Sidebar::new(SidebarConfig::compile("ui", HOUSE_UI, &c.rules, &c.symbols).unwrap());
    assert!(sidebar.ui_request(HouseId(0), &[], Some(id(1))).is_err());
    assert!(
        sidebar
            .ui_request(HouseId(0), &vec![id(1); 257], None)
            .is_err()
    );
}

#[test]
fn tactical_bindings_are_explicit_validated_and_tabs_are_unique() {
    let c = compiled(ENTITY);
    let source = ENTITY_UI
        .replace("\r\n", "\n")
        .replace(
            "Context=Entity\nLabel=Commands",
            "Context=Entity\nTacticalTab=Structure\nLabel=Commands",
        )
        .replace(
            "Context=Entity\nLabel=Preview",
            "Context=Entity\nTacticalTab=Unit\nLabel=Preview",
        )
        .replace(
            "RuleButton=MarkEntityButton",
            "TacticalAction=Deploy\nRuleButton=MarkEntityButton",
        );
    let config = SidebarConfig::compile("ui", &source, &c.rules, &c.symbols).unwrap();
    let mut sidebar = Sidebar::new(config);
    assert_eq!(sidebar.tactical_bindings(TacticalAbility::Deploy).len(), 1);
    assert!(
        sidebar
            .tactical_bindings(TacticalAbility::Repair)
            .is_empty()
    );
    assert!(sidebar.select_tactical_tab(TacticalTab::Unit));
    assert!(!sidebar.select_tactical_tab(TacticalTab::Defense));
    assert!(sidebar.select_tactical_tab(TacticalTab::Structure));
    let duplicate = source.replace("TacticalTab=Unit", "TacticalTab=Structure");
    assert!(
        SidebarConfig::compile("ui", &duplicate, &c.rules, &c.symbols)
            .unwrap_err()
            .message
            .contains("duplicate TacticalTab")
    );
    let bad_action = source.replace("TacticalAction=Deploy", "TacticalAction=Unknown");
    assert!(SidebarConfig::compile("ui", &bad_action, &c.rules, &c.symbols).is_err());
    let preview = source.replace(
        "Action=PreviewBlueprint",
        "TacticalAction=Sell\nAction=PreviewBlueprint",
    );
    assert!(SidebarConfig::compile("ui", &preview, &c.rules, &c.symbols).is_err());
    let c = compiled(HOUSE);
    let house = HOUSE_UI.replace(
        "RuleButton=MarkEntityButton",
        "TacticalAction=Deploy\nRuleButton=MarkEntityButton",
    );
    assert!(SidebarConfig::compile("ui", &house, &c.rules, &c.symbols).is_err());
}

#[test]
fn placement_preview_requires_immediate_placement_including_nested_sets() {
    let ui = HOUSE_UI.replace(
        "Action=PreviewBlueprint",
        "Action=PreviewBlueprint\nAbility=PlacePlan",
    );
    for (effect, definitions, accepted) in [
        ("Eff_PlaceBlueprintAt(Self,TargetCell)", "", true),
        ("Eff_PlaceBlueprintAt(Source,TargetCell)", "", true),
        (
            "Bundle",
            "\n[Effect:Bundle]\nSet=Nested\n[Effect:Nested]\nSet=Placement\n[Effect:Placement]\nOp=Eff_PlaceBlueprintAt(Self,TargetCell)\n",
            true,
        ),
        (
            "Later",
            "\n[Effect:Later]\nSequence=Placement\n[Effect:Placement]\nOp=Eff_PlaceBlueprintAt(Self,TargetCell)\n",
            false,
        ),
    ] {
        let rules = HOUSE.replace("\r\n", "\n").replace(
            "[Ability:PlacePlan]\nTriggerMode=Active\nEffects=Eff_PlaceBlueprint(Self)",
            &format!("[Ability:PlacePlan]\nTriggerMode=Active\nCastSteps=PlaceCell\n[CastStep:PlaceCell]\nInput=Cell\nEffects={effect}"),
        ) + definitions;
        let c = compiled(&rules);
        assert_eq!(
            SidebarConfig::compile("ui", &ui, &c.rules, &c.symbols).is_ok(),
            accepted,
            "{effect}"
        );
    }
}

#[test]
fn house_rejects_entity_queues_but_entity_panels_accept_either_scope() {
    let entity = compiled(ENTITY);
    let error =
        SidebarConfig::compile("bad.ui.ini", HOUSE_UI, &entity.rules, &entity.symbols).unwrap_err();
    assert!(
        error
            .message
            .contains("House context cannot use an Entity-scope queue")
    );
    assert_eq!(error.section, "Button:Build");
    SidebarConfig::compile("entity.ui.ini", ENTITY_UI, &entity.rules, &entity.symbols).unwrap();
    let house = compiled(HOUSE);
    SidebarConfig::compile("entity.ui.ini", ENTITY_UI, &house.rules, &house.symbols).unwrap();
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
fn sidebar_bounds_and_identity_do_not_depend_on_revision() {
    let c = compiled(HOUSE);
    let mut sidebar =
        Sidebar::new(SidebarConfig::compile("ui", HOUSE_UI, &c.rules, &c.symbols).unwrap());
    let request = sidebar.ui_request(HouseId(0), &[], None).unwrap();
    let packet = packet(&c, &request, vec![]);
    let layout = sidebar.layout(&packet, [800, 600], &[], &[], &[]);
    assert!(sidebar.contains([800, 600], [560.0, 0.0]));
    assert!(!sidebar.contains([800, 600], [800.0, 10.0]));
    assert_eq!(
        layout.identity_at([740.0, 10.0]),
        Some(SidebarHit::Panel(1))
    );
    sidebar.scroll(1);
    assert!(sidebar.contains([800, 600], [560.0, 0.0]));
    assert_eq!(
        layout.identity_at([740.0, 10.0]),
        Some(SidebarHit::Panel(1))
    );
    assert_eq!(
        sidebar.click(&layout, [740.0, 10.0]),
        SidebarAction::Consumed
    );
}

#[test]
fn unavailable_snapshot_preserves_sidebar_and_tab_navigation() {
    let c = compiled(HOUSE);
    let mut sidebar =
        Sidebar::new(SidebarConfig::compile("ui", HOUSE_UI, &c.rules, &c.symbols).unwrap());
    let initial = sidebar.unavailable_layout([800, 600], 9);
    assert_eq!(initial.observer, u32::MAX);
    let request = sidebar.ui_request(HouseId(3), &[], None).unwrap();
    let packet = packet(&c, &request, vec![]);
    let healthy = sidebar.layout(&packet, [800, 600], &[], &[], &[]);
    let unavailable = sidebar.unavailable_layout([800, 600], 11);
    assert_eq!(unavailable.frame, 11);
    assert_eq!(unavailable.observer, 3);
    // Background and tabs use the same drawings as the healthy snapshot.
    assert_eq!(&healthy.draws[..5], &unavailable.draws[..5]);
    assert!(
        unavailable
            .draws
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text == "UI UNAVAILABLE"))
    );
    assert_eq!(unavailable.identity_at([565.0, 45.0]), None);
    assert_eq!(
        sidebar.click(&unavailable, [565.0, 45.0]),
        SidebarAction::Consumed
    );
    assert_eq!(
        unavailable.identity_at([740.0, 10.0]),
        Some(SidebarHit::Panel(1))
    );
    assert_eq!(
        sidebar.click(&unavailable, [740.0, 10.0]),
        SidebarAction::PanelChanged
    );
    assert_eq!(
        sidebar.click(&unavailable, [740.0, 10.0]),
        SidebarAction::Consumed
    );
    let next = sidebar.unavailable_layout([800, 600], 12);
    assert_eq!(next.identity_at([565.0, 10.0]), Some(SidebarHit::Panel(0)));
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

#[test]
fn status_area_limits_lines_and_clips_button_draws_and_hits() {
    let c = compiled(HOUSE);
    let mut sidebar =
        Sidebar::new(SidebarConfig::compile("ui", HOUSE_UI, &c.rules, &c.symbols).unwrap());
    let req = sidebar.ui_request(HouseId(0), &[], None).unwrap();
    let build = c.symbols.ability("BuildPlan").unwrap();
    let caster = Handle((1_u64 << 32) | 7);
    let mut p = packet(&c, &req, vec![]);
    p.queues.push(ProductionQueue {
        key: QueueKey::House {
            manager: req.house_managers[0].0,
        },
        capacity: 2,
        orders: vec![],
    });
    let layout = sidebar.layout(
        &p,
        [800, 112],
        &[(caster, build.0)],
        &[],
        &["GREEN = AVAILABLE", "RED = BLOCKED", "PREVIEW", "HIDDEN"],
    );
    assert!(
        layout.draws.iter().any(
            |draw| matches!(draw, SidebarDraw::Text { text, .. } if text == "GREEN = AVAILABLE")
        )
    );
    assert!(
        layout
            .draws
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text == "RED = BLOCKED"))
    );
    assert!(
        !layout
            .draws
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text == "HIDDEN"))
    );
    assert_eq!(
        sidebar.click(&layout, [565.0, 50.0]),
        SidebarAction::RequestAbility {
            caster,
            ability: build
        }
    );
    assert_eq!(layout.identity_at([565.0, 70.0]), None);
    assert_eq!(
        sidebar.click(&layout, [565.0, 70.0]),
        SidebarAction::Consumed
    );
}
