// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn tactical_actions_require_owned_mounted_and_enabled_bindings() {
    let extra = "\n[Tag:AltMarker]\n[Entity:AltScout]\nAbilities=AltDeploy\n[Ability:AltDeploy]\nTriggerMode=Active\nEffects=Eff_SetTag(Self,AltMarker,true)\n[UiButton:AltDeployButton]\nVisibleCondition=Cond_HasTag(Self,AltScout)\n";
    let rules = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/rts-controls.ini"
    ));
    let compiled = compile_layers(&[
        IniLayer {
            name: "demo.ini",
            text: crate::app::session::BASE_RULES,
        },
        IniLayer {
            name: "rts-controls.ini",
            text: rules,
        },
        IniLayer {
            name: "extra.ini",
            text: extra,
        },
    ])
    .unwrap();
    let scout = compiled.symbols.template("Scout").unwrap();
    let alt = compiled.symbols.template("AltScout").unwrap();
    let deploy = compiled.symbols.ability("Deploy").unwrap();
    let alt_deploy = compiled.symbols.ability("AltDeploy").unwrap();
    let map = StaticMap::from_cells(
        (0..8)
            .flat_map(|y| {
                (0..8).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let spawn = |template, house, x| Command::Spawn {
        template,
        house,
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits((1_i64 << 32) + (1 << 31)),
        },
    };
    let mut host = SessionHost::new(
        map,
        compiled,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        vec![
            spawn(scout, LOCAL_HOUSE, 1),
            spawn(alt, LOCAL_HOUSE, 3),
            spawn(scout, HouseId(1), 7),
        ],
    )
    .unwrap();
    let ui = format!(
        "{}\n[Button:AltDeploy]\nPanel=Orders\nRuleButton=AltDeployButton\nAbility=AltDeploy\nAction=RequestAbility\nTacticalAction=Deploy\nLabel=Alt Deploy\n",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/rts-controls.ui.ini"
        ))
    );
    let config = SidebarConfig::compile("ui", &ui, host.rules(), host.symbols()).unwrap();
    let mut sidebar = WindowSidebar {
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
    let ids: Vec<_> = host.sim().entities().collect();
    let owned = ids[0];
    let alternate = ids[1];
    let enemy = ids[2];
    assert!(sidebar.mounts_tactical_ability(&host, owned, TacticalAbility::Deploy));
    assert!(!sidebar.mounts_tactical_ability(&host, enemy, TacticalAbility::Deploy));
    assert!(!sidebar.mounts_tactical_ability(&host, owned, TacticalAbility::pick("Sell").unwrap()));
    let before = host.snapshot_for(LOCAL_HOUSE, None);
    assert!(!sidebar.has_tool_target(&host, &before, TacticalAbility::pick("Sell").unwrap()));
    assert!(!sidebar.has_tool_target(&host, &before, TacticalAbility::pick("Repair").unwrap()));
    assert!(
        sidebar
            .tactical_ability(&host, enemy, TacticalAbility::Deploy)
            .is_none()
    );
    assert!(
        sidebar
            .tactical_ability(&host, owned, TacticalAbility::pick("Repair").unwrap())
            .is_none()
    );
    assert!(
        sidebar
            .tactical_ability(&host, owned, TacticalAbility::pick("Sell").unwrap())
            .is_none()
    );
    assert!(
        matches!(sidebar.tactical_ability(&host, alternate, TacticalAbility::Deploy), Some(Command::RequestAbility { caster: engine_sim::AbilityCaster::Entity(caster), ability, .. }) if caster == alternate && ability == alt_deploy)
    );
    let command = sidebar
        .tactical_ability(&host, owned, TacticalAbility::Deploy)
        .unwrap();
    assert!(
        matches!(command, Command::RequestAbility { caster: engine_sim::AbilityCaster::Entity(caster), ability, .. } if caster == owned && ability == deploy)
    );
    host.step(&[command]).unwrap();
    assert!(
        sidebar
            .tactical_ability(&host, owned, TacticalAbility::Deploy)
            .is_none()
    );
    let outpost = host
        .sim()
        .entities()
        .find(|&id| host.sim().template(id) == host.symbols().template("Outpost"))
        .unwrap();
    assert!(
        matches!(sidebar.tactical_ability(&host, outpost, TacticalAbility::pick("Sell").unwrap()), Some(Command::RequestAbility { caster: engine_sim::AbilityCaster::Entity(caster), .. }) if caster == outpost)
    );
    assert!(sidebar.select_tactical_tab(TacticalTab::Structure));
    assert!(sidebar.select_tactical_tab(TacticalTab::Unit));
    assert!(!sidebar.select_tactical_tab(TacticalTab::Defense));
    let deployed = host.snapshot_for(LOCAL_HOUSE, None);
    assert!(sidebar.has_tool_target(&host, &deployed, TacticalAbility::pick("Sell").unwrap()));
    let sell = sidebar
        .tactical_ability(&host, outpost, TacticalAbility::pick("Sell").unwrap())
        .unwrap();
    host.step(&[sell]).unwrap();
    assert!(!sidebar.has_tool_target(
        &host,
        &host.snapshot_for(LOCAL_HOUSE, None),
        TacticalAbility::pick("Sell").unwrap()
    ));
    assert!(
        !sidebar.has_tool_target(&host, &deployed, TacticalAbility::pick("Sell").unwrap()),
        "stale handle cannot keep a tool armed"
    );
}

#[test]
fn target_feedback_uses_its_cast_and_stage_without_global_diagnostics() {
    let step = WaitingTarget {
        caster: EntityId::from_wire((1_u64 << 32) | 1).unwrap().into(),
        cast: CastId(4),
        ability: AbilityId(2),
        input: CastInput::Cell,
        stage: 1,
        attempt: 0,
    };
    let target = AbilityTarget::Cell(CellCoord { x: 2, y: 3 });
    let mut view = engine_sim::UiAbility {
        upfront_affordable: true,
        ability: step.ability,
        cast: Some(step.cast),
        phase: UiAbilityPhase::Resolving,
        progress: None,
        stage: Some(step.stage),
        attempt: Some(step.attempt),
        selected: Some(target),
        cooldown_until: None,
        waiting_for_funds: false,
        suspended: false,
        zero_speed: false,
        busy: true,
    };
    assert_eq!(
        target_outcome(step, target, Some(view)),
        (Feedback::TargetProcessing(target), true)
    );
    // Blocked effects may return to this state without any diagnostic.
    view.phase = UiAbilityPhase::WaitingTarget;
    view.selected = None;
    assert_eq!(
        target_outcome(step, target, Some(view)),
        (Feedback::TargetRejected, false)
    );
    view.stage = Some(step.stage + 1);
    assert_eq!(
        target_outcome(step, target, Some(view)),
        (Feedback::TargetAccepted(target), false)
    );
    view.cast = Some(CastId(step.cast.0 + 1));
    assert_eq!(
        target_outcome(step, target, Some(view)),
        (Feedback::TargetSubmitted(target), false)
    );
    assert_eq!(
        target_outcome(step, target, None),
        (Feedback::TargetSubmitted(target), false)
    );
}

#[test]
fn house_chooses_ready_caster_and_tracks_only_one_interactive_cast() {
    let caster_rules = r#"
[Ability:MarkEntity]
Cooldown=100
CastSteps=PickEntity,PickEntityAgain

[CastStep:PickEntityAgain]
Input=Entity
Effects=Eff_SetTag(Target,Marked,true)

[Ability:BuildPlan]
StartCondition=Cond_HasTag(Self,FactoryEligible)

[Tag:FactoryEligible]

[Entity:ScoutReady]
Abilities=BuildPlan,MarkEntity,MarkArea
Counters=Stock
UiBindings=StockBar
Tags=FactoryEligible
"#;
    let compiled = compile_layers(&[
        IniLayer {
            name: "demo.ini",
            text: crate::app::session::BASE_RULES,
        },
        IniLayer {
            name: "sidebar-house.ini",
            text: include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/sidebar-house.ini"
            )),
        },
        IniLayer {
            name: "sidebar-caster-conditions.ini",
            text: caster_rules,
        },
    ])
    .unwrap();
    let scout = compiled.symbols.template("Scout").unwrap();
    let ready_scout = compiled.symbols.template("ScoutReady").unwrap();
    let mark = compiled.symbols.ability("MarkEntity").unwrap();
    let build = compiled.symbols.ability("BuildPlan").unwrap();
    let map = StaticMap::from_cells(
        (0..8)
            .flat_map(|y| {
                (0..8).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let spawn = |template, x| Command::Spawn {
        template,
        house: LOCAL_HOUSE,
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits((2_i64 << 32) + (1 << 31)),
        },
    };
    let mut host = SessionHost::new(
        map,
        compiled,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![spawn(scout, 2), spawn(ready_scout, 4)],
    )
    .unwrap();
    let config = SidebarConfig::compile(
        "sidebar.ui.ini",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/sidebar-house.ui.ini"
        )),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let mut sidebar = WindowSidebar {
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
    let frame = host.snapshot();
    let mut handles: Vec<_> = frame.entities.iter().map(|e| e.handle).collect();
    handles.sort_unstable();
    assert_eq!(handles.len(), 2);
    let candidates = house_casters(&host, &frame, &[mark, build]);
    assert!(candidates.contains(&(handles[0], mark.0)));
    assert!(candidates.contains(&(handles[1], build.0)));
    let empty = BTreeSet::new();
    sidebar.refresh(&host, &frame, &empty, [800, 600]).unwrap();
    assert!(matches!(
        sidebar.click(button(&sidebar, "Build"), &host),
        Some(Command::RequestAbility { caster: engine_sim::AbilityCaster::Entity(caster), ability, .. })
            if caster.to_wire() == handles[1].0 && ability == build
    ));
    let first = sidebar
        .click(button(&sidebar, "Mark Entity"), &host)
        .unwrap();
    let mut cast = CanvasCast::default();
    track(&mut cast, &host, &first);
    assert!(cast.active());
    let mut queue = std::collections::VecDeque::new();
    queue.push_back(crate::window::input::PendingInput::Ability(first));
    assert!(cast.cancel(&mut queue));
    assert!(queue.is_empty());
    assert!(!cast.active());
    let first = sidebar
        .click(button(&sidebar, "Mark Entity"), &host)
        .unwrap();
    track(&mut cast, &host, &first);
    let other = sidebar.click(button(&sidebar, "Mark Area"), &host).unwrap();
    let Command::RequestAbility {
        caster: engine_sim::AbilityCaster::Entity(caster),
        ability,
        ..
    } = other
    else {
        panic!("ability")
    };
    assert!(cast.request(&host, caster, ability).is_none());
    submit(&mut cast, &mut host, &first);
    sidebar.command_submitted(&first, &host, false);
    sidebar
        .refresh(&host, &host.snapshot(), &empty, [800, 600])
        .unwrap();
    let target = cast.current(&host).unwrap();
    assert!(target.is_current(&host));
    assert!(matches!(target.cancel(), Command::CancelOperation { .. }));
    sidebar.set_unavailable(&host, [800, 600]);
    assert_eq!(cast.current(&host), Some(target));
    assert!(sidebar.contains([800, 600], [799.0, 95.0]));
    assert!(sidebar.click([799.0, 95.0], &host).is_none());
    sidebar
        .refresh(&host, &host.snapshot(), &empty, [800, 600])
        .unwrap();
    let selected = AbilityTarget::Entity(EntityId::from_wire(handles[0].0).unwrap());
    crate::window::input::queue_target(&mut queue, target, selected);
    crate::window::input::queue_target(&mut queue, target, selected);
    assert_eq!(queue.len(), 1);
    let (command, token) = queue.pop_front().unwrap().resolve(&host).unwrap().unwrap();
    let [command]: [Command; 1] = command.try_into().expect("expected one command");
    assert_eq!(token, Some((target, selected)));
    host.step(std::slice::from_ref(&command)).unwrap();
    cast.after_step(&host, Some(&command), None);
    cast.target_submitted(target, selected);
    if let Some(feedback) = cast.observe_target_submission(&host) {
        sidebar.set_feedback(feedback, host.sim().frame());
    }
    assert!(
        matches!(sidebar.feedback_at(host.sim().frame()), Some(Feedback::TargetAccepted(actual)) if actual == selected)
    );
    assert!(!target.is_current(&host));
    sidebar
        .refresh(&host, &host.snapshot(), &empty, [800, 600])
        .unwrap();
    let next = cast.current(&host).unwrap();
    assert_eq!(target.cast, next.cast);
    assert_ne!(target.stage, next.stage);
    assert!(next.is_current(&host));
    crate::window::input::queue_target(&mut queue, target, selected);
    assert!(queue.pop_front().unwrap().resolve(&host).unwrap().is_none());
    crate::window::input::queue_target(&mut queue, next, selected);
    crate::window::input::queue_cancel(&mut queue, next.cancel());
    crate::window::input::queue_cancel(&mut queue, next.cancel());
    assert_eq!(queue.len(), 1);
    let (cancel, token) = queue.pop_front().unwrap().resolve(&host).unwrap().unwrap();
    let [cancel]: [Command; 1] = cancel.try_into().expect("expected one command");
    assert_eq!(cancel, next.cancel());
    assert_eq!(token, None);
    queue.clear();
    // Selecting an already marked unit is an empty final step. It must
    // neither consume the prompt nor start the cooldown.
    crate::window::input::queue_target(&mut queue, next, selected);
    let (empty_step, _) = queue.pop_front().unwrap().resolve(&host).unwrap().unwrap();
    host.step(&empty_step).unwrap();
    cast.after_step(&host, empty_step.first(), None);
    assert!(!next.is_current(&host));
    crate::window::input::queue_target(&mut queue, next, selected);
    assert!(queue.pop_front().unwrap().resolve(&host).unwrap().is_none());
    let retry = cast.current(&host).expect("empty step retains a prompt");
    assert_eq!(retry.cast, next.cast);
    assert_eq!(retry.stage, next.stage);
    assert_eq!(retry.attempt, next.attempt + 1);
    let next = retry;
    let selected = AbilityTarget::Entity(EntityId::from_wire(handles[1].0).unwrap());
    crate::window::input::queue_target(&mut queue, next, selected);
    let (command, token) = queue.pop_front().unwrap().resolve(&host).unwrap().unwrap();
    let [command]: [Command; 1] = command.try_into().expect("expected one command");
    assert_eq!(token, Some((next, selected)));
    host.step(std::slice::from_ref(&command)).unwrap();
    cast.after_step(&host, Some(&command), None);
    cast.target_submitted(next, selected);
    if let Some(feedback) = cast.observe_target_submission(&host) {
        sidebar.set_feedback(feedback, host.sim().frame());
    }
    sidebar
        .refresh(&host, &host.snapshot(), &empty, [800, 600])
        .unwrap();
    assert!(!cast.active());
    let candidates = house_casters(&host, &host.snapshot(), &[mark, build]);
    assert!(candidates.contains(&(handles[1], mark.0)));
    assert!(candidates.contains(&(handles[1], build.0)));
    let second = sidebar
        .click(button(&sidebar, "Mark Entity"), &host)
        .unwrap();
    assert!(
        matches!(second, Command::RequestAbility { caster: engine_sim::AbilityCaster::Entity(caster), .. } if caster.to_wire() == handles[1].0)
    );
}
