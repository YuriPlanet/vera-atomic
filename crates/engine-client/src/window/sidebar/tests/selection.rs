// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{rail::session, secret_lab_visibility::spawn_new, *};
use crate::{sidebar::SelectionPreferences, window::controls::selection::groups::Selection};

fn input<'a>(host: &'a SessionHost, sidebar: &'a WindowSidebar) -> Selection<'a> {
    Selection {
        sim: host.sim(),
        rules: Some(sidebar.model().selection_rules()),
        prefs: SelectionPreferences::default(),
    }
}
fn set<const N: usize>(ids: [EntityId; N]) -> BTreeSet<Handle> {
    ids.into_iter().map(|id| Handle(id.to_wire())).collect()
}

#[test]
fn priority_applies_to_the_new_drag_and_only_to_owned_objects() {
    let (mut host, sidebar, _) = session(0);
    let low1 = spawn_new(&mut host, "HARV", 0, 9, 8);
    let low2 = spawn_new(&mut host, "CMIN", 0, 12, 8);
    let enemy = spawn_new(&mut host, "HTNK", 1, 31, 32);
    let normal = spawn_new(&mut host, "MTNK", 0, 14, 8);
    let mut view = input(&host, &sidebar);
    let mut just_miners = set([low1, low2, enemy]);
    view.filter_box(&mut just_miners);
    assert_eq!(just_miners, set([low1, low2]));
    let mut mixed = set([normal, low2, low1, enemy]);
    view.filter_box(&mut mixed);
    assert_eq!(mixed, set([normal]));
    let config = crate::app::cncnet::parse(
        "[Settings]\nSide=0\n",
        "[Phobos]\nPrioritySelectionFiltering=no\nTypeSelectUseIFVMode=no\n",
    )
    .unwrap();
    assert!(config.unconsumed.is_empty());
    assert!(config.selection.ignore_modes);
    view.prefs = config.selection;
    let mut all = set([normal, low2, low1, enemy]);
    view.filter_box(&mut all);
    assert_eq!(all, set([normal, low1, low2]));
}

#[test]
fn class_selection_includes_all_seeds_and_only_unseen_matches_on_the_second_tap() {
    let (mut host, sidebar, _) = session(0);
    let mobile = spawn_new(&mut host, "AMCV", 0, 10, 8);
    let yard = spawn_new(&mut host, "GACNST", 0, 12, 12);
    let soviet = spawn_new(&mut host, "SMCV", 0, 15, 8);
    let other = spawn_new(&mut host, "E1", 0, 11, 8);
    let far = spawn_new(&mut host, "E1_FormDeployed", 0, 26, 8);
    let enemy = spawn_new(&mut host, "E1", 1, 33, 8);
    let view = input(&host, &sidebar);
    let frame = host.snapshot_for(LOCAL_HOUSE, None);
    let select = |ids: &BTreeSet<Handle>| {
        view.expand(&frame.entities, &BTreeSet::new(), ids, true, |e| {
            e.handle.0 != far.to_wire()
        })
    };
    let nearby = select(&set([mobile, other]));
    assert_eq!(nearby, set([yard, mobile, other]));
    let all = select(&nearby);
    assert_eq!(all, set([yard, mobile, other, far]));
    assert!(all.is_disjoint(&set([enemy, soviet])));
    let mut deploy = vec![mobile, other, far];
    view.filter_deploy(&mut deploy);
    assert_eq!(deploy, [other]);
    for actor in [mobile, far, other] {
        let mut single = vec![actor];
        view.filter_deploy(&mut single);
        assert_eq!(single, [actor]);
        assert!(sidebar.mounts_tactical_ability(&host, actor, TacticalAbility::Deploy));
    }
    for (a, b) in [
        ("AMCV", "GACNST"),
        ("SMCV", "NACNST"),
        ("PCV", "YACNST"),
        ("SMIN", "YAREFN"),
    ] {
        let rules = view.rules.unwrap();
        let a = host.symbols().template(a).unwrap();
        let b = host.symbols().template(b).unwrap();
        assert_eq!(rules.group(a), rules.group(b));
        assert!(rules.low_deploy(a) && !rules.low_deploy(b));
    }
}

#[test]
fn transport_classes_use_live_passenger_weapon_conditions_not_turret_art() {
    let (mut host, sidebar, _) = session(0);
    let mut hulls = Vec::new();
    for (i, crew) in [
        Some("E1"),
        Some("E2"),
        Some("ENGINEER"),
        Some("GHOST"),
        None,
    ]
    .into_iter()
    .enumerate()
    {
        let x = 6 + 5 * i as i32;
        let hull = spawn_new(&mut host, "FV", 0, x, 9);
        hulls.push(hull);
        if let Some(name) = crew {
            let id = spawn_new(&mut host, name, 0, x - 1, 9);
            host.step(&[Command::RequestAbility {
                house: LOCAL_HOUSE,
                caster: id.into(),
                ability: host.symbols().ability("Ability_EmbarkCarrier").unwrap(),
            }])
            .unwrap();
            host.step(&[Command::SelectAbilityTarget {
                house: LOCAL_HOUSE,
                caster: id.into(),
                cast: host.sim().cast_sessions(id)[0].id,
                stage: 0,
                attempt: 0,
                target: AbilityTarget::Entity(hull),
            }])
            .unwrap();
            for _ in 0..4 {
                host.step(&[]).unwrap();
            }
            assert_eq!(host.sim().container_templates(hull).count(), 1);
        }
    }
    let [rifle, rifle2, repair, seal, empty] = <[EntityId; 5]>::try_from(hulls).unwrap();
    let select = |host: &SessionHost, id, ignore| {
        let frame = host.snapshot_for(LOCAL_HOUSE, None);
        let mut view = input(host, &sidebar);
        view.prefs.ignore_modes = ignore;
        view.expand(&frame.entities, &BTreeSet::new(), &set([id]), true, |_| {
            true
        })
    };
    assert_eq!(select(&host, rifle, false), set([rifle, rifle2]));
    // A mod can bind the same public predicate directly to a screen filter.
    let config=crate::sidebar::SidebarConfig::compile(
        "pick.ini",
        "[Sidebar]\n[Panel:Commands]\nContext=House\nLabel=Commands\n[Selection]\nSelect.Rifle=Condition.Transport_SeatRifle",
        host.rules(), host.symbols()
    ).unwrap();
    let configured = crate::sidebar::Sidebar::new(config);
    let predicate = configured
        .selection_rules()
        .selector(crate::sidebar::ToolName::new("Rifle").unwrap())
        .unwrap()
        .predicate;
    assert_eq!(
        input(&host, &sidebar).matching(
            &host.snapshot_for(LOCAL_HOUSE, None),
            &BTreeSet::new(),
            predicate,
            |_| true
        ),
        Some(set([rifle, rifle2]))
    );
    assert_eq!(select(&host, repair, false), set([repair]));
    assert_eq!(select(&host, seal, false), set([seal]));
    assert_eq!(
        select(&host, empty, true),
        set([rifle, rifle2, repair, seal, empty])
    );
    host.step(&[Command::RequestAbility {
        house: LOCAL_HOUSE,
        caster: repair.into(),
        ability: host.symbols().ability("Ability_ExitCarrier").unwrap(),
    }])
    .unwrap();
    for _ in 0..5 {
        host.step(&[]).unwrap();
    }
    assert_eq!(select(&host, empty, false), set([empty, repair]));
}

#[test]
fn screen_selectors_apply_visibility_control_type_and_live_ownership() {
    use crate::sidebar::{SelectionPredicate, ToolName};
    let (mut host, sidebar, _) = session(9);
    let picker = sidebar
        .model()
        .selection_rules()
        .selector(ToolName::new("TemporaryControl").unwrap())
        .unwrap();
    assert_eq!(picker.predicate, SelectionPredicate::Temporary);
    assert_eq!(picker.messages.as_ref().unwrap()[1], "Nothing selected");
    let source = spawn_new(&mut host, "YURI", 0, 16, 16);
    let target = spawn_new(&mut host, "AMCV", 1, 18, 16);
    for _ in 0..12 {
        host.step(&[]).unwrap();
    }
    assert_eq!(host.sim().owner_link_count(source), 1);
    let mut frame = host.snapshot_for(LOCAL_HOUSE, None);
    let view = input(&host, &sidebar);
    let none = BTreeSet::new();
    assert_eq!(
        view.matching(&frame, &none, picker.predicate, |_| true),
        Some(set([target]))
    );
    assert_eq!(
        view.matching(&frame, &none, SelectionPredicate::Permanent, |_| true),
        Some(set([]))
    );
    assert_eq!(
        view.matching(&frame, &none, picker.predicate, |_| false),
        Some(set([]))
    );
    assert_eq!(
        view.matching(&frame, &set([target]), picker.predicate, |_| true),
        Some(set([]))
    );
    frame.observer = None;
    assert_eq!(
        view.matching(&frame, &none, picker.predicate, |_| true),
        None
    );
    frame.observer = Some(LOCAL_HOUSE.0);
    host.step(&[Command::Despawn { entity: source }]).unwrap();
    // An old visible packet cannot select a just-released enemy actor.
    assert_eq!(
        input(&host, &sidebar).matching(&frame, &none, picker.predicate, |_| true),
        Some(set([]))
    );
}

#[test]
fn permanent_control_is_unavailable_to_the_temporary_filter() {
    use crate::sidebar::SelectionPredicate;
    let (mut host, sidebar, _) = session(9);
    spawn_new(&mut host, "YACNST", 0, 11, 11);
    spawn_new(&mut host, "SMCV", 1, 32, 32);
    host.step(&[Command::AddCounter {
        target: engine_sim::ScopeTarget::House(LOCAL_HOUSE),
        counter: host.symbols().counter("Power_Supply").unwrap(),
        delta: 900,
    }])
    .unwrap();
    let site = super::production_visibility::place(&mut host, "YAPPET", 15, 10);
    let target = spawn_new(&mut host, "AMCV", 1, 18, 10);
    host.step(&[Command::AddCounter {
        target: engine_sim::ScopeTarget::Entity(site),
        counter: host.symbols().counter("YAPPET_Charge").unwrap(),
        delta: 2,
    }])
    .unwrap();
    host.step(&[Command::RequestAbility {
        house: LOCAL_HOUSE,
        caster: site.into(),
        ability: host.symbols().ability("PsychicDominatorSpecial").unwrap(),
    }])
    .unwrap();
    host.step(&[Command::SelectAbilityTarget {
        house: LOCAL_HOUSE,
        caster: site.into(),
        cast: host.sim().cast_sessions(site)[0].id,
        stage: 0,
        attempt: 0,
        target: AbilityTarget::Cell(CellCoord { x: 18, y: 10 }),
    }])
    .unwrap();
    for _ in 0..14 {
        host.step(&[]).unwrap();
    }
    assert!(host.sim().owner_bound(target));
    assert_eq!(
        host.sim().owner_binding(target),
        Some(engine_sim::OwnerBinding::Permanent)
    );
    let frame = host.snapshot_for(LOCAL_HOUSE, None);
    let view = input(&host, &sidebar);
    assert_eq!(
        view.matching(
            &frame,
            &BTreeSet::new(),
            SelectionPredicate::Temporary,
            |_| true
        ),
        Some(set([]))
    );
    assert_eq!(
        view.matching(
            &frame,
            &BTreeSet::new(),
            SelectionPredicate::Permanent,
            |_| true
        ),
        Some(set([target]))
    );
}

#[test]
fn rejects_unknown_templates_modes_duplicate_group_and_invalid_deploy_eligibility() {
    let (host, _, _) = session(0);
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack/sidebar.ini");
    let input = crate::ini::read_bundle(&file, 1024 * 1024).unwrap();
    for (a, b) in [
        ("AMCV,GACNST", "AMCV,Nothing"),
        ("SMCV,NACNST", "AMCV,NACNST"),
        (
            "Stances.Form_Rifle=E1,E1_FormDeployed",
            "Stances.Form_Rifle=E1",
        ),
        (
            "Stances.Form_Rifle=E1,E1_FormDeployed",
            "Stances.Form_Rifle=E1,HTNK",
        ),
        ("Modes.FV=Transport_SeatRifle", "Modes.FV=NotACondition"),
        (
            "Modes.FV=Transport_SeatRifle",
            "Modes.FV=Transport_SeatRepair",
        ),
        ("LowBoxPriority=HORNET", "LowBoxPriority=HARV"),
        (
            "PreferredProducer=Factory_ChosenProducer",
            "PreferredProducer=Undefined",
        ),
        (
            "Factory_ChosenProducer,TXT_PRIMARY,主厂",
            "Factory_ChosenProducer,TXT_PRIMARY",
        ),
        ("TacticalAction=ClickSelf", "TacticalAction=ClickOthers"),
        ("Binding.Temporary", "Binding.Persistent"),
        ("Binding.Temporary", "Condition.Unregistered"),
        ("Binding.Temporary", "Binding.Temporary,NotAName"),
        ("Select.TemporaryControl", "Select.**"),
    ] {
        assert!(input.contains(a));
        assert!(
            crate::sidebar::SidebarConfig::compile(
                "sidebar",
                &input.replace(a, b),
                host.rules(),
                host.symbols()
            )
            .is_err(),
            "{b}"
        );
    }
}
