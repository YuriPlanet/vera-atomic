// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::app::session::{RuleLayerFile, ScenarioSession};
use crate::sidebar::SidebarDraw;
use crate::window::canvas_cast::CanvasCast;
use engine_map::{StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{IniLayer, compile_layers};
use engine_sim::{HouseSetup, Position};

fn track(cast: &mut CanvasCast, host: &SessionHost, command: &Command) {
    let Command::RequestAbility {
        caster: engine_sim::AbilityCaster::Entity(caster),
        ability,
        ..
    } = *command
    else {
        panic!("ability request")
    };
    assert_eq!(cast.request(host, caster, ability).as_ref(), Some(command));
}

fn submit(cast: &mut CanvasCast, host: &mut SessionHost, command: &Command) {
    let receipt = host
        .step_with_ability_receipts(std::slice::from_ref(command))
        .unwrap()
        .single(0);
    cast.after_step(host, Some(command), receipt);
}

fn submit_target(
    cast: &mut CanvasCast,
    sidebar: &mut WindowSidebar,
    host: &mut SessionHost,
    step: WaitingTarget,
    target: AbilityTarget,
) {
    let command = step.choose(target);
    host.step(std::slice::from_ref(&command)).unwrap();
    cast.after_step(host, Some(&command), None);
    cast.target_submitted(step, target);
    if let Some(feedback) = cast.observe_target_submission(host) {
        sidebar.set_feedback(feedback, host.sim().frame());
    }
}

mod batch;
mod canvas;
mod casters;
mod production_visibility;
mod rail;
mod resource_readouts;
mod secret_lab_visibility;
mod selection;
mod targeting;

#[test]
fn minimap_leaves_room_for_small_window_controls() {
    use crate::sidebar::hud_layout::HudLayout;
    let inset = |screen| {
        HudLayout::new(screen, 240, true, true)
            .radar_outer
            .map_or(0.0, |area| area[3] + 4.0)
    };
    assert_eq!(inset([800, 180]), 0.0);
    assert_eq!(inset([800, 300]), 80.0);
    assert_eq!(inset([800, 600]), 156.0);
}

#[test]
fn configured_blueprint_preview_confirms_the_selected_cell() {
    let mut cast = CanvasCast::default();
    let rules = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/sidebar-house.ini")).replace("\r\n", "\n").replace("Initial=100", "Initial=0").replace(
        "[Ability:PlacePlan]\nTriggerMode=Active\nEffects=Eff_PlaceBlueprint(Self)",
        "[Ability:PlacePlan]\nTriggerMode=Active\nCostMode=Prepay\nCost=Funds(10)\nCastSteps=PlaceCell\n[CastStep:PlaceCell]\nInput=Cell\nEffects=Eff_PlaceBlueprintAt(Self,TargetCell)");
    let compiled = compile_layers(&[
        IniLayer {
            name: "demo.ini",
            text: crate::app::session::BASE_RULES,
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
    let ui = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/sidebar-house.ui.ini"
    ))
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
        feedback: None,
        cache: None,
        canvas_grids: BTreeMap::new(),
        canvas_snapshot: None,
        rail: Default::default(),
        presented_panels: None,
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
    assert!(sidebar.click(button(&sidebar, "Preview"), &host).is_none());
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
    assert_eq!(sidebar.preview, Some(entity));
    // Funds can change between presentation and submission; the sim must
    // still reject the stale request and release targeting state.
    host.step(&[Command::AddCounter {
        target: engine_sim::ScopeTarget::House(LOCAL_HOUSE),
        counter: funds,
        delta: -10,
    }])
    .unwrap();
    track(&mut cast, &host, &request);
    submit(&mut cast, &mut host, &request);
    assert!(!host.sim().ability_diagnostics().is_empty());
    assert!(sidebar.command_submitted(
        &request,
        &host,
        !host.sim().ability_diagnostics().is_empty(),
    ));
    assert_eq!(sidebar.preview, None);
    assert!(!cast.active());
    sidebar
        .refresh(&host, &host.snapshot(), &selection, [800, 600])
        .unwrap();
    assert!(shows(&sidebar, "ORDER REJECTED"));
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
        caster: scout_entity.into(),
        ability,
    };
    track(&mut cast, &host, &request);
    let receipt = host
        .step_with_ability_receipts(&[request.clone(), unrelated])
        .unwrap()
        .single(0);
    cast.after_step(&host, Some(&request), receipt);
    assert!(!host.sim().ability_diagnostics().is_empty());
    assert!(!sidebar.command_submitted(&request, &host, receipt.is_none()));
    assert_eq!(sidebar.preview, Some(entity));
    assert!(cast.active());
    let mut queue = std::collections::VecDeque::new();
    assert!(cast.cancel(&mut queue));
    let (cancel, _) = queue.pop_front().unwrap().resolve(&host).unwrap().unwrap();
    let [cancel]: [Command; 1] = cancel.try_into().expect("expected one command");
    host.step(&[cancel]).unwrap();
    sidebar
        .refresh(&host, &host.snapshot(), &selection, [800, 600])
        .unwrap();
    assert!(!cast.active());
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
    track(&mut cast, &host, &request);
    submit(&mut cast, &mut host, &request);
    assert!(host.sim().ability_diagnostics().is_empty());
    sidebar.command_submitted(&request, &host, false);
    sidebar
        .refresh(&host, &host.snapshot(), &selection, [800, 600])
        .unwrap();
    let target = cast.current(&host).unwrap();
    assert_eq!(target.input, CastInput::Cell);
    let blocked = AbilityTarget::Cell(CellCoord { x: 1, y: 1 });
    submit_target(&mut cast, &mut sidebar, &mut host, target, blocked);
    sidebar
        .refresh(&host, &host.snapshot(), &selection, [800, 600])
        .unwrap();
    assert_eq!(sidebar.preview, Some(entity));
    assert!(shows(&sidebar, "TARGET REJECTED"));
    assert!(!target.is_current(&host));
    let target = cast.current(&host).unwrap();
    assert!(target.is_current(&host));
    assert_eq!(target.attempt, 1);
    let cell = CellCoord { x: 6, y: 4 };
    submit_target(
        &mut cast,
        &mut sidebar,
        &mut host,
        target,
        AbilityTarget::Cell(cell),
    );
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
fn entity_queue_fallback_keeps_factory_identity_for_pause_and_resume() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let rules = RuleLayerFile::read(&fixtures.join("sidebar-entity.ini")).unwrap();
    let cells = (0..24)
        .flat_map(|y| {
            (0..24).map(move |x| {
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
        .collect();
    let map = StaticMap::from_cells(cells).unwrap();
    let mut session = ScenarioSession::from_map_with_layer(map, 1, Some(&rules)).unwrap();
    let host = &mut session.host;
    let mut sidebar = WindowSidebar::load(&fixtures.join("sidebar-entity.ui.ini"), host).unwrap();
    let empty = BTreeSet::new();
    let viewport = [800, 600];
    sidebar
        .refresh(host, &host.snapshot(), &empty, viewport)
        .unwrap();
    let build = sidebar.click(button(&sidebar, "Build"), host).unwrap();
    let caster = match &build {
        Command::RequestAbility {
            caster: engine_sim::AbilityCaster::Entity(caster),
            ..
        } => *caster,
        _ => panic!("expected production"),
    };
    host.step(&[build]).unwrap();
    sidebar
        .refresh(host, &host.snapshot(), &empty, viewport)
        .unwrap();
    // A second order is unaffordable, but pausing the existing one remains legal.
    let funds = host.symbols().counter("Funds").unwrap();
    host.step(&[Command::AddCounter {
        target: engine_sim::ScopeTarget::House(LOCAL_HOUSE),
        counter: funds,
        delta: -90,
    }])
    .unwrap();
    sidebar
        .refresh(host, &host.snapshot(), &empty, viewport)
        .unwrap();
    let point = button(&sidebar, "Build");
    assert!(sidebar.click(point, host).is_none());
    assert!(
        sidebar
            .layout
            .as_ref()
            .unwrap()
            .tooltip(point)
            .iter()
            .any(|draw| matches!(draw, SidebarDraw::Text{text,..} if text=="Insufficient funds"))
    );
    let hold = sidebar.right_click(button(&sidebar, "Build")).unwrap();
    assert!(
        matches!(&hold, Command::SetOperationHold { operation: OperationId::EntityProduction { entity, .. }, held: true, .. } if *entity == caster)
    );
    host.step(&[hold]).unwrap();
    sidebar
        .refresh(host, &host.snapshot(), &empty, viewport)
        .unwrap();
    let resume = sidebar.click(button(&sidebar, "Build"), host).unwrap();
    assert!(
        matches!(resume, Command::SetOperationHold { operation: OperationId::EntityProduction { entity, .. }, held: false, .. } if entity == caster)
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
                        ramp: 0,
                        land_type: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
        })
        .collect();
    let map = StaticMap::from_cells(cells).unwrap();
    let mut session = ScenarioSession::from_map_with_layer(map, 1, Some(&rules)).unwrap();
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
        matches!(hit, Some(crate::sidebar::SidebarHit::Button(SidebarAction::PreviewBlueprint { entity, .. })) if entity == plan)
    );
    let mut controller = CanvasCast::default();
    let cast = sidebar
        .click(button(&sidebar, "Mark Entity"), host)
        .unwrap();
    track(&mut controller, host, &cast);
    submit(&mut controller, host, &cast);
    sidebar.command_submitted(&cast, host, false);
    sidebar
        .refresh(host, &host.snapshot(), &no_selection, viewport)
        .unwrap();
    let next = controller.current(host).unwrap();
    assert_eq!(next.input, CastInput::Entity);
    sidebar.note_target_miss(host.sim().frame());
    sidebar
        .refresh(host, &host.snapshot(), &no_selection, viewport)
        .unwrap();
    assert!(
        sidebar
            .status(host.sim().frame(), false, false, Some(next.into()))
            .iter()
            .any(|(_, text)| *text == "NO TARGET AT CURSOR")
    );
    submit_target(
        &mut controller,
        &mut sidebar,
        host,
        next,
        AbilityTarget::Entity(unit),
    );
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
    track(&mut controller, host, &cast);
    submit(&mut controller, host, &cast);
    sidebar.command_submitted(&cast, host, false);
    sidebar
        .refresh(host, &host.snapshot(), &no_selection, viewport)
        .unwrap();
    let unit_cell = host.sim().position(unit).unwrap().cell_floor();
    let far = CellCoord {
        x: if unit_cell.x < 12 { 23 } else { 0 },
        y: if unit_cell.y < 12 { 23 } else { 0 },
    };
    let step = controller.current(host).unwrap();
    let rejected = step.choose(AbilityTarget::Cell(far));
    host.step(std::slice::from_ref(&rejected)).unwrap();
    controller.after_step(host, Some(&rejected), None);
    assert!(
        host.sim()
            .ability_diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.kind == engine_sim::AbilityDiagnosticKind::InvalidTarget)
    );
    controller.target_submitted(step, AbilityTarget::Cell(far));
    if let Some(feedback) = controller.observe_target_submission(host) {
        sidebar.set_feedback(feedback, host.sim().frame());
    }
    sidebar
        .refresh(host, &host.snapshot(), &no_selection, viewport)
        .unwrap();
    assert!(shows(&sidebar, "TARGET REJECTED"));
    assert!(sidebar.target_marker(host.sim().frame()).is_none());
    let mut queue = std::collections::VecDeque::new();
    assert!(controller.cancel(&mut queue));
    let (cancel, _) = queue.pop_front().unwrap().resolve(host).unwrap().unwrap();
    let [cancel]: [Command; 1] = cancel.try_into().expect("expected one command");
    host.step(&[cancel]).unwrap();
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
