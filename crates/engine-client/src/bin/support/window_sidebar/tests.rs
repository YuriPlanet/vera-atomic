// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::support::demo::{DemoSession, RuleLayerFile};
use engine_client::sidebar::SidebarDraw;
use engine_map::{StaticMap, TerrainCell};
use engine_math::SimFixed;

#[test]
fn minimap_leaves_room_for_small_window_controls() {
    assert_eq!(super::minimap_inset([800, 180]), 0.0);
    assert_eq!(super::minimap_inset([800, 300]), 80.0);
    assert_eq!(super::minimap_inset([800, 600]), 156.0);
}
use engine_schema::{IniLayer, compile_layers};
use engine_sim::{HouseSetup, Position};

#[test]
fn configured_blueprint_preview_confirms_the_selected_cell() {
    let rules = include_str!("../../../../tests/fixtures/sidebar-house.ini").replace("\r\n", "\n").replace("Initial=100", "Initial=0").replace(
        "[Ability:PlacePlan]\nTriggerMode=Active\nEffects=Eff_PlaceBlueprint(Self)",
        "[Ability:PlacePlan]\nTriggerMode=Active\nCostMode=Prepay\nCost=Funds(10)\nCastSteps=PlaceCell\n[CastStep:PlaceCell]\nInput=Cell\nEffects=Eff_PlaceBlueprintAt(Self,TargetCell)");
    let compiled = compile_layers(&[
        IniLayer {
            name: "demo.ini",
            text: include_str!("../demo.ini"),
        },
        IniLayer {
            name: "sidebar-house.ini",
            text: &rules,
        },
    ])
    .unwrap();
    let scout = compiled.symbols.template("Scout").unwrap();
    let plan = compiled.symbols.template("Plan").unwrap();
    let map = StaticMap::from_cells(
        (0..8)
            .flat_map(|y| {
                (0..8).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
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
    let spawn = |template, x, y| Command::Spawn {
        template,
        house: LOCAL_HOUSE,
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
        },
    };
    let mut host = SessionHost::new(
        map,
        compiled,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![spawn(scout, 1, 1), spawn(plan, 4, 4)],
    )
    .unwrap();
    let ui = include_str!("../../../../tests/fixtures/sidebar-house.ui.ini")
        .replace("\r\n", "\n")
        .replace(
            "Action=PreviewBlueprint",
            "Action=PreviewBlueprint\nAbility=PlacePlan",
        );
    let config = SidebarConfig::compile("ui.ini", &ui, host.rules(), host.symbols()).unwrap();
    let mut sidebar = WindowSidebar {
        sidebar: Sidebar::new(config),
        minimap_enabled: false,
        layout: None,
        preview: None,
        target: None,
        tracked: None,
        request_pending: false,
        tracked_cast: None,
        feedback: None,
        pending_target: None,
        cache: None,
    };
    let entity = host
        .sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(plan))
        .unwrap();
    let selection = BTreeSet::from([Handle(entity.to_wire())]);
    sidebar
        .refresh(&host, &host.snapshot(), &selection, [800, 600])
        .unwrap();
    assert!(sidebar.click(button(&sidebar, "Preview"), &host).is_none());
    sidebar
        .refresh(&host, &host.snapshot(), &selection, [800, 600])
        .unwrap();
    let request = sidebar.click(button(&sidebar, "Preview"), &host).unwrap();
    assert_eq!(sidebar.preview, Some(entity));
    host.step(std::slice::from_ref(&request)).unwrap();
    assert!(!host.sim().ability_diagnostics().is_empty());
    assert!(sidebar.command_submitted(
        &request,
        &host,
        !host.sim().ability_diagnostics().is_empty(),
    ));
    assert_eq!(sidebar.preview, None);
    assert!(!sidebar.cast_active());
    sidebar
        .refresh(&host, &host.snapshot(), &selection, [800, 600])
        .unwrap();
    assert!(shows(&sidebar, "ORDER REJECTED"));
    let funds = host.symbols().counter("Funds").unwrap();
    host.step(&[Command::AddCounter {
        target: engine_sim::ScopeTarget::House(LOCAL_HOUSE),
        counter: funds,
        delta: 10,
    }])
    .unwrap();
    sidebar
        .refresh(&host, &host.snapshot(), &selection, [800, 600])
        .unwrap();
    let request = sidebar.click(button(&sidebar, "Preview"), &host).unwrap();
    let scout_entity = host
        .sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(scout))
        .unwrap();
    let ability = host.symbols().ability("PlacePlan").unwrap();
    let unrelated = Command::RequestAbility {
        house: LOCAL_HOUSE,
        caster: scout_entity,
        ability,
    };
    host.step(&[unrelated, request.clone()]).unwrap();
    assert!(!host.sim().ability_diagnostics().is_empty());
    assert!(!sidebar.command_submitted(&request, &host, true));
    assert_eq!(sidebar.preview, Some(entity));
    assert!(sidebar.cast_active());
    let cancel = sidebar
        .cancel_cast()
        .expect("successful cast is cancellable");
    host.step(&[cancel]).unwrap();
    sidebar
        .refresh(&host, &host.snapshot(), &selection, [800, 600])
        .unwrap();
    assert!(!sidebar.cast_active());
    host.step(&[Command::AddCounter {
        target: engine_sim::ScopeTarget::House(LOCAL_HOUSE),
        counter: funds,
        delta: 10,
    }])
    .unwrap();
    sidebar
        .refresh(&host, &host.snapshot(), &selection, [800, 600])
        .unwrap();
    let request = sidebar.click(button(&sidebar, "Preview"), &host).unwrap();
    host.step(std::slice::from_ref(&request)).unwrap();
    assert!(host.sim().ability_diagnostics().is_empty());
    sidebar.command_submitted(&request, &host, false);
    sidebar
        .refresh(&host, &host.snapshot(), &selection, [800, 600])
        .unwrap();
    let target = sidebar.target.unwrap();
    assert_eq!(target.input, CastInput::Cell);
    let blocked = AbilityTarget::Cell(CellCoord { x: 1, y: 1 });
    host.step(&[target.choose(blocked)]).unwrap();
    sidebar.target_submitted(target, blocked);
    sidebar.observe_target_submission(&host);
    sidebar
        .refresh(&host, &host.snapshot(), &selection, [800, 600])
        .unwrap();
    assert_eq!(sidebar.preview, Some(entity));
    assert!(shows(&sidebar, "TARGET REJECTED"));
    assert!(sidebar.target.unwrap().is_current(&host));
    let cell = CellCoord { x: 6, y: 4 };
    host.step(&[target.choose(AbilityTarget::Cell(cell))])
        .unwrap();
    assert_eq!(host.sim().position(entity).unwrap().cell_floor(), cell);
    assert_eq!(host.sim().is_blueprint_pending(entity), Some(false));
}

fn button(sidebar: &WindowSidebar, label: &str) -> [f32; 2] {
    sidebar
        .layout
        .as_ref()
        .unwrap()
        .draws
        .iter()
        .rev()
        .find_map(|draw| match draw {
            SidebarDraw::Text { origin, text, .. } if text.eq_ignore_ascii_case(label) => {
                Some([origin[0] + 1.0, origin[1] + 1.0])
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing sidebar button label {label}"))
}

fn shows(sidebar: &WindowSidebar, expected: &str) -> bool {
    sidebar
        .layout
        .as_ref()
        .unwrap()
        .draws
        .iter()
        .any(|draw| matches!(draw, SidebarDraw::Text { text, .. } if text == expected))
}

#[test]
fn tactical_actions_require_owned_mounted_and_enabled_bindings() {
    let extra = "\n[Tag:AltMarker]\n[Entity:AltScout]\nComponents=Transform,Abilities\nAbilities=AltDeploy\n[Ability:AltDeploy]\nTriggerMode=Active\nEffects=Eff_SetTag(Self,AltMarker,true)\n[UiButton:AltDeployButton]\nPanel=Orders\nVisibleCondition=Cond_HasTag(Self,AltScout)\n";
    let rules = include_str!("../../../../tests/fixtures/rts-controls.ini");
    let compiled = compile_layers(&[
        IniLayer {
            name: "demo.ini",
            text: include_str!("../demo.ini"),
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
        include_str!("../../../../tests/fixtures/rts-controls.ui.ini")
    );
    let config = SidebarConfig::compile("ui", &ui, host.rules(), host.symbols()).unwrap();
    let mut sidebar = WindowSidebar {
        sidebar: Sidebar::new(config),
        minimap_enabled: false,
        layout: None,
        preview: None,
        target: None,
        tracked: None,
        request_pending: false,
        tracked_cast: None,
        feedback: None,
        pending_target: None,
        cache: None,
    };
    let ids: Vec<_> = host.sim().entities().collect();
    let owned = ids[0];
    let alternate = ids[1];
    let enemy = ids[2];
    assert!(
        sidebar
            .tactical_ability(&host, enemy, TacticalAbility::Deploy)
            .is_none()
    );
    assert!(
        sidebar
            .tactical_ability(&host, owned, TacticalAbility::Repair)
            .is_none()
    );
    assert!(
        sidebar
            .tactical_ability(&host, owned, TacticalAbility::Sell)
            .is_none()
    );
    assert!(
        matches!(sidebar.tactical_ability(&host, alternate, TacticalAbility::Deploy), Some(Command::RequestAbility { caster, ability, .. }) if caster == alternate && ability == alt_deploy)
    );
    let command = sidebar
        .tactical_ability(&host, owned, TacticalAbility::Deploy)
        .unwrap();
    assert!(
        matches!(command, Command::RequestAbility { caster, ability, .. } if caster == owned && ability == deploy)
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
        matches!(sidebar.tactical_ability(&host, outpost, TacticalAbility::Sell), Some(Command::RequestAbility { caster, .. }) if caster == outpost)
    );
    assert!(sidebar.select_tactical_tab(TacticalTab::Structure));
    assert!(sidebar.select_tactical_tab(TacticalTab::Unit));
    assert!(!sidebar.select_tactical_tab(TacticalTab::Defense));
}

#[test]
fn target_feedback_uses_its_cast_and_stage_without_global_diagnostics() {
    let step = WaitingTarget {
        caster: EntityId::from_wire((1_u64 << 32) | 1).unwrap(),
        cast: CastId(4),
        ability: AbilityId(2),
        input: CastInput::Cell,
        stage: 1,
    };
    let target = AbilityTarget::Cell(CellCoord { x: 2, y: 3 });
    let mut view = engine_sim::UiAbility {
        ability: step.ability,
        cast: Some(step.cast),
        phase: UiAbilityPhase::Resolving,
        progress: None,
        stage: Some(step.stage),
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
Components=Transform,CommandQueue,Abilities,Counters,UiBindings
Abilities=BuildPlan,MarkEntity,MarkArea
Counters=Stock
UiBindings=StockBar
Tags=FactoryEligible
"#;
    let compiled = compile_layers(&[
        IniLayer {
            name: "demo.ini",
            text: include_str!("../demo.ini"),
        },
        IniLayer {
            name: "sidebar-house.ini",
            text: include_str!("../../../../tests/fixtures/sidebar-house.ini"),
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
        include_str!("../../../../tests/fixtures/sidebar-house.ui.ini"),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let mut sidebar = WindowSidebar {
        sidebar: Sidebar::new(config),
        minimap_enabled: false,
        layout: None,
        preview: None,
        target: None,
        tracked: None,
        request_pending: false,
        tracked_cast: None,
        feedback: None,
        pending_target: None,
        cache: None,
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
        Some(Command::RequestAbility { caster, ability, .. })
            if caster.to_wire() == handles[1].0 && ability == build
    ));
    let first = sidebar
        .click(button(&sidebar, "Mark Entity"), &host)
        .unwrap();
    assert!(sidebar.cast_active());
    assert_eq!(sidebar.cancel_pending_cast(), Some(first.clone()));
    assert!(!sidebar.cast_active());
    let first = sidebar
        .click(button(&sidebar, "Mark Entity"), &host)
        .unwrap();
    assert!(
        sidebar
            .click(button(&sidebar, "Mark Area"), &host)
            .is_none()
    );
    host.step(std::slice::from_ref(&first)).unwrap();
    sidebar.command_submitted(&first, &host, false);
    sidebar
        .refresh(&host, &host.snapshot(), &empty, [800, 600])
        .unwrap();
    let target = sidebar.target.unwrap();
    assert!(target.is_current(&host));
    assert!(sidebar.cancel_cast().is_some());
    sidebar.target = None;
    sidebar.set_unavailable(&host, [800, 600]);
    assert_eq!(sidebar.target, Some(target));
    assert!(sidebar.contains([800, 600], [799.0, 95.0]));
    assert!(sidebar.click([799.0, 95.0], &host).is_none());
    sidebar
        .refresh(&host, &host.snapshot(), &empty, [800, 600])
        .unwrap();
    let selected = AbilityTarget::Entity(EntityId::from_wire(handles[0].0).unwrap());
    let mut queue = std::collections::VecDeque::new();
    crate::window_input::queue_target(&mut queue, target, selected);
    crate::window_input::queue_target(&mut queue, target, selected);
    assert_eq!(queue.len(), 1);
    let (command, token) = queue.pop_front().unwrap().resolve(&host).unwrap().unwrap();
    assert_eq!(token, Some((target, selected)));
    host.step(&[command]).unwrap();
    sidebar.target_submitted(target, selected);
    sidebar.observe_target_submission(&host);
    assert!(
        matches!(sidebar.feedback_at(host.sim().frame()), Some(Feedback::TargetAccepted(actual)) if actual == selected)
    );
    assert!(!target.is_current(&host));
    sidebar
        .refresh(&host, &host.snapshot(), &empty, [800, 600])
        .unwrap();
    let next = sidebar.target.unwrap();
    assert_eq!(target.cast, next.cast);
    assert_ne!(target.stage, next.stage);
    assert!(next.is_current(&host));
    crate::window_input::queue_target(&mut queue, target, selected);
    assert!(queue.pop_front().unwrap().resolve(&host).unwrap().is_none());
    crate::window_input::queue_target(&mut queue, next, selected);
    crate::window_input::queue_cancel(&mut queue, next.cancel());
    crate::window_input::queue_cancel(&mut queue, next.cancel());
    assert_eq!(queue.len(), 1);
    queue.clear();
    crate::window_input::queue_target(&mut queue, next, selected);
    let (command, token) = queue.pop_front().unwrap().resolve(&host).unwrap().unwrap();
    assert_eq!(token, Some((next, selected)));
    host.step(&[command]).unwrap();
    sidebar.target_submitted(next, selected);
    sidebar.observe_target_submission(&host);
    sidebar
        .refresh(&host, &host.snapshot(), &empty, [800, 600])
        .unwrap();
    assert!(!sidebar.cast_active());
    let candidates = house_casters(&host, &host.snapshot(), &[mark, build]);
    assert!(candidates.contains(&(handles[1], mark.0)));
    assert!(candidates.contains(&(handles[1], build.0)));
    let second = sidebar
        .click(button(&sidebar, "Mark Entity"), &host)
        .unwrap();
    assert!(
        matches!(second, Command::RequestAbility { caster, .. } if caster.to_wire() == handles[1].0)
    );
}

#[test]
fn entity_queue_fallback_keeps_factory_identity_for_pause_and_resume() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let rules = RuleLayerFile::read(&fixtures.join("sidebar-entity.ini")).unwrap();
    let cells = (0..24)
        .flat_map(|y| {
            (0..24).map(move |x| {
                (
                    CellCoord { x, y },
                    TerrainCell {
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
        })
        .collect();
    let map = StaticMap::from_cells(cells).unwrap();
    let mut session = DemoSession::from_map_with_layer(map, 1, Some(&rules)).unwrap();
    let host = &mut session.host;
    let mut sidebar = WindowSidebar::load(&fixtures.join("sidebar-entity.ui.ini"), host).unwrap();
    let empty = BTreeSet::new();
    let viewport = [800, 600];
    sidebar
        .refresh(host, &host.snapshot(), &empty, viewport)
        .unwrap();
    let build = sidebar.click(button(&sidebar, "Build"), host).unwrap();
    let caster = match &build {
        Command::RequestAbility { caster, .. } => *caster,
        _ => panic!("expected production"),
    };
    host.step(&[build]).unwrap();
    sidebar
        .refresh(host, &host.snapshot(), &empty, viewport)
        .unwrap();
    let hold = sidebar.right_click(button(&sidebar, "Build")).unwrap();
    assert!(
        matches!(&hold, Command::SetProductionHold { operation: OperationId::EntityProduction { entity, .. }, held: true, .. } if *entity == caster)
    );
    host.step(&[hold]).unwrap();
    sidebar
        .refresh(host, &host.snapshot(), &empty, viewport)
        .unwrap();
    let resume = sidebar.click(button(&sidebar, "Build"), host).unwrap();
    assert!(
        matches!(resume, Command::SetProductionHold { operation: OperationId::EntityProduction { entity, .. }, held: false, .. } if entity == caster)
    );
}

#[test]
fn configured_hits_submit_trusted_production_and_targeting_then_preview_read_only() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let rules = RuleLayerFile::read(&fixtures.join("sidebar-house.ini")).unwrap();
    let cells = (0..24)
        .flat_map(|y| {
            (0..24).map(move |x| {
                (
                    CellCoord { x, y },
                    TerrainCell {
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
        })
        .collect();
    let map = StaticMap::from_cells(cells).unwrap();
    let mut session = DemoSession::from_map_with_layer(map, 1, Some(&rules)).unwrap();
    let host = &mut session.host;
    let mut sidebar = WindowSidebar::load(&fixtures.join("sidebar-house.ui.ini"), host).unwrap();
    let viewport = [800, 600];
    let no_selection = BTreeSet::new();
    sidebar
        .refresh(host, &host.snapshot(), &no_selection, viewport)
        .unwrap();
    let batch = sidebar.click_batch(button(&sidebar, "Build"), host, true);
    assert_eq!(batch.len(), 2, "the queue has room for two standard orders");
    assert!(batch.iter().all(|command| matches!(
        command,
        Command::RequestAbility {
            house: LOCAL_HOUSE,
            ..
        }
    )));
    let build = sidebar.click(button(&sidebar, "Build"), host).unwrap();
    assert!(matches!(
        build,
        Command::RequestAbility {
            house: LOCAL_HOUSE,
            ..
        }
    ));
    host.step(&[build]).unwrap();
    let funds = host.symbols().counter("Funds").unwrap();
    assert_eq!(
        host.sim()
            .counter(engine_sim::ScopeTarget::House(LOCAL_HOUSE), funds),
        Some(90)
    );
    for _ in 0..32 {
        host.step(&[]).unwrap();
    }

    let show = host.snapshot();
    let unit = EntityId::from_wire(
        show.entities
            .iter()
            .find(|entity| !entity.blueprint_pending)
            .unwrap()
            .handle
            .0,
    )
    .unwrap();
    let plan = show
        .entities
        .iter()
        .find(|entity| entity.blueprint_pending)
        .unwrap()
        .handle;
    sidebar
        .refresh(host, &show, &no_selection, viewport)
        .unwrap();
    assert!(shows(&sidebar, "BLUEPRINT READY"));
    let hit = sidebar
        .layout
        .as_ref()
        .unwrap()
        .identity_at(button(&sidebar, "Build"));
    assert!(
        matches!(hit, Some(engine_client::sidebar::SidebarHit::Button(SidebarAction::PreviewBlueprint { entity, .. })) if entity == plan)
    );
    let cast = sidebar
        .click(button(&sidebar, "Mark Entity"), host)
        .unwrap();
    host.step(std::slice::from_ref(&cast)).unwrap();
    sidebar.command_submitted(&cast, host, false);
    sidebar
        .refresh(host, &host.snapshot(), &no_selection, viewport)
        .unwrap();
    let next = sidebar.target.unwrap();
    assert_eq!(next.input, CastInput::Entity);
    sidebar.note_target_miss(host.sim().frame());
    sidebar
        .refresh(host, &host.snapshot(), &no_selection, viewport)
        .unwrap();
    assert!(shows(&sidebar, "NO TARGET AT CURSOR"));
    let selected = next.choose(AbilityTarget::Entity(unit));
    host.step(std::slice::from_ref(&selected)).unwrap();
    sidebar.target_submitted(next, AbilityTarget::Entity(unit));
    sidebar.observe_target_submission(host);
    sidebar
        .refresh(host, &host.snapshot(), &no_selection, viewport)
        .unwrap();
    assert!(shows(&sidebar, "TARGET SUBMITTED"));
    assert_eq!(
        sidebar.target_marker(host.sim().frame()),
        Some(Handle(unit.to_wire()))
    );
    let tag = host.symbols().tag("Marked").unwrap();
    assert!(
        host.sim()
            .has_tag(engine_sim::ScopeTarget::Entity(unit), tag)
    );

    let cast = sidebar.click(button(&sidebar, "Mark Area"), host).unwrap();
    host.step(std::slice::from_ref(&cast)).unwrap();
    sidebar.command_submitted(&cast, host, false);
    sidebar
        .refresh(host, &host.snapshot(), &no_selection, viewport)
        .unwrap();
    let unit_cell = host.sim().position(unit).unwrap().cell_floor();
    let far = CellCoord {
        x: if unit_cell.x < 12 { 23 } else { 0 },
        y: if unit_cell.y < 12 { 23 } else { 0 },
    };
    let step = sidebar.target.unwrap();
    let rejected = step.choose(AbilityTarget::Cell(far));
    host.step(std::slice::from_ref(&rejected)).unwrap();
    assert!(
        host.sim()
            .ability_diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.kind == engine_sim::AbilityDiagnosticKind::InvalidTarget)
    );
    sidebar.target_submitted(step, AbilityTarget::Cell(far));
    sidebar.observe_target_submission(host);
    sidebar
        .refresh(host, &host.snapshot(), &no_selection, viewport)
        .unwrap();
    assert!(shows(&sidebar, "TARGET REJECTED"));
    assert!(sidebar.target_marker(host.sim().frame()).is_none());
    host.step(&[sidebar.cancel_cast().unwrap()]).unwrap();
    sidebar.clear_feedback();
    sidebar
        .refresh(host, &host.snapshot(), &no_selection, viewport)
        .unwrap();
    let hash = host.sim().state_hash();
    assert!(sidebar.click(button(&sidebar, "Preview"), host).is_none());
    sidebar
        .refresh(host, &host.snapshot(), &no_selection, viewport)
        .unwrap();
    assert!(sidebar.click(button(&sidebar, "Preview"), host).is_none());
    assert_eq!(sidebar.preview, EntityId::from_wire(plan.0));
    sidebar
        .refresh(host, &host.snapshot(), &no_selection, viewport)
        .unwrap();
    assert!(shows(&sidebar, "GREEN = AVAILABLE"));
    assert!(shows(&sidebar, "RED = BLOCKED"));
    let terrain = TerrainIndex::new(host.terrain());
    let occupied = host.sim().position(unit).unwrap().cell_floor();
    let red = sidebar.footprint(host, &terrain, Some((occupied.x, occupied.y)));
    assert_eq!(red.len(), 2);
    assert!(red.iter().any(|cell| !cell.valid));
    let green = sidebar.footprint(host, &terrain, Some((2, 2)));
    assert_eq!(green.len(), 2);
    assert!(green.iter().all(|cell| cell.valid));
    assert_eq!(host.sim().state_hash(), hash);
}
