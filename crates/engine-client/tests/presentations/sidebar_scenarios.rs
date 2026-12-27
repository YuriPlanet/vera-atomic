// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#![cfg(feature = "app")]

use engine_client::session::{SessionHost, ui::UiRequest};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_render_proto::{Handle, ui::QueueKey};
use engine_schema::{IniLayer, RuleKind, Scope, UiButtonId, compile_layers};
use engine_sim::{
    AbilityTarget, CastId, Command, EntityId, HouseId, HouseSetup, Position, ScopeTarget,
    UiButtonContext,
};

const BASE: &str = include_str!("../../src/app/session/demo.ini");
const HOUSE: &str = include_str!("../fixtures/sidebar-house.ini");
const ENTITY: &str = include_str!("../fixtures/sidebar-entity.ini");
const HOUSE_UI: &str = include_str!("../fixtures/sidebar-house.ui.ini");
const ENTITY_UI: &str = include_str!("../fixtures/sidebar-entity.ui.ini");

fn scenario(layer: &str, house_scope: bool) {
    let compiled = compile_layers(&[
        IniLayer {
            name: "demo.ini",
            text: BASE,
        },
        IniLayer {
            name: "sidebar.ini",
            text: layer,
        },
    ])
    .unwrap();
    let scout = compiled.symbols.template("Scout").unwrap();
    let plan = compiled.symbols.template("Plan").unwrap();
    let funds = compiled.symbols.counter("Funds").unwrap();
    let build = compiled.symbols.ability("BuildPlan").unwrap();
    let mark_entity = compiled.symbols.ability("MarkEntity").unwrap();
    let mark_area = compiled.symbols.ability("MarkArea").unwrap();
    let marked = compiled.symbols.tag("Marked").unwrap();
    let area_marked = compiled.symbols.tag("AreaMarked").unwrap();
    let manager = compiled.rules.abilities[build.0 as usize]
        .queue_manager
        .unwrap();
    assert_eq!(
        compiled.rules.queue_managers[manager.0 as usize].scope,
        if house_scope {
            Scope::House
        } else {
            Scope::Entity
        }
    );
    let button = UiButtonId(
        compiled
            .symbols
            .iter()
            .find(|entry| entry.kind == RuleKind::UiButton && entry.name == "BuildPlanButton")
            .unwrap()
            .id,
    );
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
    let setup = vec![Command::Spawn {
        template: scout,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits((2_i64 << 32) + (1 << 31)),
            y: SimFixed::from_bits((2_i64 << 32) + (1 << 31)),
        },
    }];
    let mut host = SessionHost::new(
        map,
        compiled,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        setup,
    )
    .unwrap();
    let caster = host.sim().entities().next().unwrap();
    let config = engine_client::sidebar::SidebarConfig::compile(
        "sidebar.ui.ini",
        if house_scope { HOUSE_UI } else { ENTITY_UI },
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let mut sidebar = engine_client::sidebar::Sidebar::new(config);
    let observed = sidebar
        .ui_request(HouseId(0), &[caster], Some(caster))
        .unwrap();
    let packet = host.ui_snapshot(&observed).unwrap();
    let casters = [(Handle(caster.to_wire()), build.0)];
    assert!(
        !sidebar
            .layout(&packet, [960, 600], &casters, &[], &[])
            .draws
            .is_empty()
    );
    let request = UiRequest {
        observer: HouseId(0),
        selection: vec![caster],
        house_counters: vec![funds],
        house_managers: if house_scope { vec![manager] } else { vec![] },
        button_context: if house_scope {
            UiButtonContext::House
        } else {
            UiButtonContext::Entity(caster)
        },
        buttons: vec![button],
        statuses: vec![],
        condition_budget: 256,
        binding_budget: 256,
        operation_budget: 256,
    };
    let before = host.ui_snapshot(&request).unwrap();
    assert_eq!(before.resources[0].value, 100);
    assert_eq!(before.selected[0].bindings[0].value, 12);
    assert_eq!(before.queues.len(), 1);
    assert!(before.queues[0].orders.is_empty());
    assert_eq!(
        before.buttons[0].value,
        engine_render_proto::ui::ButtonValue::Known {
            visible: true,
            enabled: true
        }
    );

    host.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability: build,
    }])
    .unwrap();
    let queued = host.ui_snapshot(&request).unwrap();
    assert_eq!(queued.resources[0].value, 90);
    assert_eq!(queued.queues[0].orders.len(), 1);
    let expected_key = if house_scope {
        QueueKey::House { manager: manager.0 }
    } else {
        QueueKey::Entity {
            entity: Handle(caster.to_wire()),
            manager: manager.0,
        }
    };
    assert_eq!(queued.queues[0].key, expected_key);
    let start = queued.queues[0].orders[0].progress.unwrap();
    for _ in 0..5 {
        host.step(&[]).unwrap();
    }
    let running = host.ui_snapshot(&request).unwrap().queues[0].orders[0]
        .progress
        .unwrap();
    assert_eq!(running.total, 30);
    assert!(running.whole > start.whole);
    for _ in 0..35 {
        host.step(&[]).unwrap();
    }
    assert!(
        host.ui_snapshot(&request).unwrap().queues[0]
            .orders
            .is_empty()
    );
    let blueprint = host
        .sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(plan))
        .unwrap();
    assert_eq!(host.sim().is_blueprint_pending(blueprint), Some(true));
    assert!(
        host.snapshot()
            .entities
            .iter()
            .any(|e| e.handle == Handle(blueprint.to_wire()) && e.blueprint_pending)
    );
    let before_preview = host.sim().state_hash();
    let green = host
        .sim()
        .preview_blueprint_at(HouseId(0), blueprint, CellCoord { x: 5, y: 5 })
        .unwrap();
    assert!(green.valid && green.cells.iter().all(|cell| cell.available));
    let red = host
        .sim()
        .preview_blueprint_at(HouseId(0), blueprint, CellCoord { x: 1, y: 2 })
        .unwrap();
    assert!(!red.valid && red.cells.iter().any(|cell| !cell.available));
    assert_eq!(host.sim().state_hash(), before_preview);

    cast(
        &mut host,
        &request,
        caster,
        mark_entity,
        AbilityTarget::Entity(caster),
    );
    assert!(host.sim().has_tag(ScopeTarget::Entity(caster), marked));
    let area_cast = begin_cast(&mut host, &request, caster, mark_area);
    host.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(caster),
        cast: area_cast,
        target: AbilityTarget::Cell(CellCoord { x: 7, y: 7 }),
    }])
    .unwrap();
    assert!(!host.sim().has_tag(ScopeTarget::Entity(caster), area_marked));
    assert_eq!(
        host.sim()
            .cast_sessions(caster)
            .into_iter()
            .next()
            .unwrap()
            .id,
        area_cast
    );
    host.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: host.sim().cast_session(caster, area_cast).unwrap().attempt,
        house: HouseId(0),
        caster: engine_sim::AbilityCaster::Entity(caster),
        cast: area_cast,
        target: AbilityTarget::Cell(CellCoord { x: 2, y: 2 }),
    }])
    .unwrap();
    assert!(host.sim().has_tag(ScopeTarget::Entity(caster), area_marked));
}

fn cast(
    host: &mut SessionHost,
    request: &UiRequest,
    caster: EntityId,
    ability: engine_schema::AbilityId,
    target: AbilityTarget,
) {
    let cast = begin_cast(host, request, caster, ability);
    host.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: HouseId(0),
        caster: caster.into(),
        cast,
        target,
    }])
    .unwrap();
}

fn begin_cast(
    host: &mut SessionHost,
    request: &UiRequest,
    caster: EntityId,
    ability: engine_schema::AbilityId,
) -> CastId {
    host.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    }])
    .unwrap();
    let packet = host.ui_snapshot(request).unwrap();
    let observed = packet.selected[0]
        .abilities
        .iter()
        .find(|a| a.ability == ability.0)
        .unwrap();
    assert_eq!(
        observed.phase,
        engine_render_proto::ui::AbilityPhase::WaitingTarget
    );
    CastId(observed.cast.unwrap())
}

#[test]
fn house_queue_uses_the_window_rule_layer() {
    scenario(HOUSE, true);
}

#[test]
fn entity_queue_uses_the_window_rule_layer() {
    scenario(ENTITY, false);
}

#[test]
fn queue_scope_controls_sharing_between_two_scouts() {
    for (layer, house_scope) in [(HOUSE, true), (ENTITY, false)] {
        let compiled = compile_layers(&[
            IniLayer {
                name: "demo.ini",
                text: BASE,
            },
            IniLayer {
                name: "sidebar.ini",
                text: layer,
            },
        ])
        .unwrap();
        let scout = compiled.symbols.template("Scout").unwrap();
        let build = compiled.symbols.ability("BuildPlan").unwrap();
        let funds = compiled.symbols.counter("Funds").unwrap();
        let manager = compiled.rules.abilities[build.0 as usize]
            .queue_manager
            .unwrap();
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
        let spawn = |x| Command::Spawn {
            template: scout,
            house: HouseId(0),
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
            vec![spawn(2), spawn(5)],
        )
        .unwrap();
        let scouts: Vec<_> = host.sim().entities().collect();
        let orders: Vec<_> = scouts
            .iter()
            .map(|&caster| Command::RequestAbility {
                house: HouseId(0),
                caster: caster.into(),
                ability: build,
            })
            .collect();
        host.step(&orders).unwrap();
        let packet = host
            .ui_snapshot(&UiRequest {
                observer: HouseId(0),
                selection: scouts,
                house_counters: vec![funds],
                house_managers: if house_scope { vec![manager] } else { vec![] },
                button_context: UiButtonContext::House,
                buttons: vec![],
                statuses: vec![],
                condition_budget: 256,
                binding_budget: 256,
                operation_budget: 256,
            })
            .unwrap();
        assert_eq!(packet.resources[0].value, 80);
        if house_scope {
            assert_eq!(packet.queues.len(), 1);
            assert_eq!(packet.queues[0].orders.len(), 2);
        } else {
            assert_eq!(packet.queues.len(), 2);
            assert_ne!(packet.queues[0].key, packet.queues[1].key);
            assert!(packet.queues.iter().all(|queue| queue.orders.len() == 1));
        }
    }
}

#[cfg(feature = "window")]
#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_synthetic_sidebar_offscreen() {
    use engine_client::{
        Camera,
        geometry::{self, CacheStats, StaticGeometry},
        gpu::render_offscreen,
        sidebar::{Sidebar, SidebarAction, SidebarConfig, SidebarDraw},
        sidebar_render::{PreviewCell, append_footprint, append_sidebar},
        terrain::TerrainIndex,
    };
    use std::{collections::BTreeSet, io::Write};

    let compiled = compile_layers(&[
        IniLayer {
            name: "demo.ini",
            text: BASE,
        },
        IniLayer {
            name: "sidebar.ini",
            text: HOUSE,
        },
    ])
    .unwrap();
    let scout = compiled.symbols.template("Scout").unwrap();
    let build = compiled.symbols.ability("BuildPlan").unwrap();
    let entity_skill = compiled.symbols.ability("MarkEntity").unwrap();
    let area_skill = compiled.symbols.ability("MarkArea").unwrap();
    let map = StaticMap::from_cells(
        (0..10)
            .flat_map(|y| {
                (0..10).map(move |x| {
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
    let mut host = SessionHost::new(
        map,
        compiled,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![Command::Spawn {
            template: scout,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits((4_i64 << 32) + (1 << 31)),
                y: SimFixed::from_bits((4_i64 << 32) + (1 << 31)),
            },
        }],
    )
    .unwrap();
    let caster = host.sim().entities().next().unwrap();
    host.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability: build,
    }])
    .unwrap();
    for _ in 0..12 {
        host.step(&[]).unwrap();
    }
    let config =
        SidebarConfig::compile("sidebar.ui.ini", HOUSE_UI, host.rules(), host.symbols()).unwrap();
    let mut sidebar = Sidebar::new(config);
    let request = sidebar
        .ui_request(HouseId(0), &[caster], Some(caster))
        .unwrap();
    let packet = host.ui_snapshot(&request).unwrap();
    assert_eq!(packet.queues[0].orders.len(), 1);
    let progress = packet.queues[0].orders[0].progress.unwrap();
    assert!(progress.whole > 0 && progress.whole < progress.total);
    let handle = Handle(caster.to_wire());
    let casters = [
        (handle, build.0),
        (handle, entity_skill.0),
        (handle, area_skill.0),
    ];
    let layout = sidebar.layout(&packet, [960, 600], &casters, &[], &[]);
    assert!(
        layout.draws.iter().any(
            |draw| matches!(draw, SidebarDraw::Text { text, .. } if text.contains("BUILDING"))
        )
    );
    assert_eq!(
        sidebar.click(&layout, [900.0, 10.0]),
        SidebarAction::PanelChanged
    );
    for _ in 0..24 {
        host.step(&[]).unwrap();
    }
    let frame = host.snapshot();
    let plan = frame
        .entities
        .iter()
        .find(|entity| entity.blueprint_pending)
        .unwrap()
        .handle;
    let plan_id = EntityId::from_wire(plan.0).unwrap();
    let request = sidebar
        .ui_request(HouseId(0), &[plan_id], Some(plan_id))
        .unwrap();
    let packet = host.ui_snapshot(&request).unwrap();
    let layout = sidebar.layout(
        &packet,
        [960, 600],
        &[],
        &[plan],
        &["GREEN = AVAILABLE", "RED = BLOCKED", "ESC CLOSES PREVIEW"],
    );
    let terrain = host.terrain();
    let index = TerrainIndex::new(terrain);
    let cached = StaticGeometry::new(terrain, &CacheStats::default());
    let mut camera = Camera::fit(terrain, [960.0, 600.0]);
    camera.center[0] += 110.0 / camera.zoom;
    let mut geometry = geometry::build(
        &camera,
        &index,
        &cached,
        (&frame, &[]),
        &BTreeSet::from([plan]),
        None,
        &[],
    );
    let occupied = host.sim().position(caster).unwrap().cell_floor();
    let preview = host
        .sim()
        .preview_blueprint_at(HouseId(0), plan_id, occupied)
        .unwrap();
    let cells: Vec<_> = preview
        .cells
        .iter()
        .map(|cell| PreviewCell {
            x: cell.cell.x,
            y: cell.cell.y,
            height: index.height(cell.cell.x, cell.cell.y),
            valid: cell.available,
        })
        .collect();
    assert!(cells.iter().any(|cell| cell.valid) && cells.iter().any(|cell| !cell.valid));
    append_footprint(&mut geometry, &cells);
    append_sidebar(&mut geometry, &camera, &layout.draws);
    let rgba = pollster::block_on(render_offscreen(&camera, &cached, &geometry)).unwrap();
    assert_eq!(rgba.len(), 960 * 600 * 4);
    if let Some(directory) = std::env::var_os("VERA_TEST_ARTIFACT_DIR") {
        std::fs::create_dir_all(&directory).unwrap();
        let path = std::path::Path::new(&directory).join("sidebar-scenarios.ppm");
        let mut output = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
        writeln!(output, "P6\n960 600\n255").unwrap();
        for pixel in rgba.as_chunks::<4>().0 {
            output.write_all(&pixel[..3]).unwrap();
        }
        output.flush().unwrap();
    }
}
