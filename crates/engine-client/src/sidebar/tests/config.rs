// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{ENTITY, ENTITY_UI, HOUSE, HOUSE_UI, compiled, id};
use crate::sidebar::{Sidebar, SidebarConfig, TacticalAbility, TacticalTab};
use engine_sim::HouseId;

#[test]
fn item_gates_are_limited_to_house_tactical_panels() {
    let c = compiled(HOUSE);
    let source = "[Sidebar]\nWidth=240\n[Panel:Production]\nContext=House\nTacticalTab=Structure\nRequireItems=yes\nLabel=Production\n";
    assert!(SidebarConfig::compile("panels.ini", source, &c.rules, &c.symbols).is_ok());
    for invalid in [
        source.replace("Context=House", "Context=Entity"),
        source.replace("TacticalTab=Structure\n", ""),
        source.replace("RequireItems=yes", "RequireItems=maybe"),
    ] {
        assert!(SidebarConfig::compile("panels.ini", &invalid, &c.rules, &c.symbols).is_err());
    }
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
fn invalid_names_scopes_actions_and_selection_are_reported() {
    let c = compiled(HOUSE);
    for bad in [
        HOUSE_UI.replace("Panel=Commands", "Panel=Missing"),
        HOUSE_UI.replace("[Panel:Commands]", "[Panel:Commands]\nRulePanel=Commands"),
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
            .tactical_bindings(TacticalAbility::pick("Repair").unwrap())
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
        "TacticalAction=PickSelf\nAction=PreviewBlueprint",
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
fn panel_reconfiguration_preserves_name_when_order_or_membership_changes() {
    let c = compiled(HOUSE);
    let original = SidebarConfig::compile("ui", HOUSE_UI, &c.rules, &c.symbols).unwrap();
    let mut sidebar = Sidebar::new(original);
    let preview = sidebar.panel_id("Preview").unwrap();
    assert!(sidebar.set_active_panel(preview));
    let extra = HOUSE_UI.replace(
        "[Panel:Commands]",
        "[Panel:AAA]\nContext=House\nLabel=New\n[Panel:Commands]",
    );
    let config = SidebarConfig::compile("ui", &extra, &c.rules, &c.symbols).unwrap();
    let next = sidebar.reconfigured(config);
    assert_eq!(next.active_panel(), next.panel_id("Preview").unwrap());
    let first = "[Panel:Commands]\nContext=House\nLabel=Commands\n";
    let second = "[Panel:Preview]\nContext=Entity\nLabel=Preview\n";
    let ui = HOUSE_UI.replace("\r\n", "\n");
    assert!(ui.contains(first) && ui.contains(second));
    let reordered = ui
        .replace(first, "")
        .replace(second, &format!("{second}{first}"));
    let config = SidebarConfig::compile("ui", &reordered, &c.rules, &c.symbols).unwrap();
    let after = sidebar.reconfigured(config);
    assert_eq!(after.active_panel(), after.panel_id("Preview").unwrap());
}

#[test]
fn extended_tips_resolve_queue_duration_and_match_all_rated_deltas() {
    use std::{collections::BTreeMap, path::Path};
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let paths = engine_schema::RuleSources::read(&pack.join("rules.ini")).unwrap();
    let compiled = engine_schema::compile_layers(&paths.layers().collect::<Vec<_>>()).unwrap();
    let ui = crate::ini::read_bundle(&pack.join("sidebar.ini"), 1024 * 1024).unwrap();
    let compile =
        |s: &str| SidebarConfig::compile("sidebar.ini", s, &compiled.rules, &compiled.symbols);
    let config = compile(&ui).unwrap();
    assert_eq!(
        config.price_counter,
        compiled.symbols.counter("Economy_Credits")
    );
    assert!(config.extended_tips);
    // Test-only consistency check reads the actual naked or preset arguments.
    // Runtime tooltips never execute or inspect gameplay expressions.
    let mut rated = BTreeMap::new();
    for layer in paths.layers() {
        let mut object = None;
        for raw in layer.text.lines() {
            let line = raw.split(';').next().unwrap().trim();
            if line.starts_with('[') {
                object = line
                    .strip_prefix("[Entity:")
                    .and_then(|s| s.strip_suffix(']'))
                    .and_then(|s| compiled.symbols.template(s));
            } else if let Some(template) = object {
                for part in line.split(['(', ',', ')', '.']) {
                    for (key, sign) in [("Supply=", 1), ("Demand=", -1)] {
                        if let Some(n) = part
                            .trim()
                            .strip_prefix(key)
                            .and_then(|s| s.parse::<i32>().ok())
                        {
                            rated.insert(template.0, n * sign);
                        }
                    }
                }
            }
        }
    }
    let mut checked = 0;
    for button in &config.buttons {
        let Some(output) = button.output else {
            continue;
        };
        let id = button.ability().unwrap();
        let ability = &compiled.rules.abilities[id.0 as usize];
        let actual = button.production_stats.as_deref().unwrap_or("");
        assert_eq!(
            actual.contains("Power "),
            rated.contains_key(&output),
            "{}",
            button.label
        );
        if let Some(n) = rated.get(&output) {
            assert!(
                actual.starts_with(&format!("Power {n:+}  Time ")),
                "{}: {actual}",
                button.label
            );
            checked += 1;
        }
        if let Some(ticks) = ability.charge_time.filter(|n| *n > 0)
            && button.manager.is_some()
        {
            let seconds = (ticks as u64).div_ceil(15);
            assert!(actual.ends_with(&format!("Time {}:{:02}", seconds / 60, seconds % 60)));
        }
    }
    assert_eq!(checked, 44);
    for chars in ["n/a", "-999999999999999999"] {
        assert!(
            compile(&ui.replace("DisplayDelta=+200", &format!("DisplayDelta={chars}"))).is_err()
        );
    }
    for (from, to) in [
        ("PriceCounter=Economy_Credits", "PriceCounter=Invalid"),
        ("ExtendedTips=yes", "ExtendedTips=maybe"),
        ("DeltaLabel=Power", ""),
    ] {
        assert!(compile(&ui.replace(from, to)).is_err());
    }
}
