// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::path::PathBuf;

use crate::app::{
    scenario::scene::SceneFile,
    session::{RuleLayerFile, ScenarioSession},
};
use crate::{
    presentation::audio::AudioConfig,
    session::SessionHost,
    sidebar::{Sidebar, SidebarConfig},
    visuals::VisualConfig,
};
use engine_map::CellCoord;
use engine_math::SimFixed;
use engine_schema::{IniLayer, RuleKind, RuleSources, UiButtonId, compile_layers};
use engine_sim::{AbilityTarget, Command, EntityId, HouseId, Position, ScopeTarget};

const PLAYER: HouseId = HouseId(0);

mod ai_tests;
mod mixed_formation_tests;
mod passage_tests;
mod pathfinding_tests;
mod retail_tests;
mod subcell_tests;
mod surface_tests;
mod threat_tests;
mod visibility_tests;
mod weapon_bindings_tests;

fn try_compile_extra(extra: &[(&str, &str)]) -> Result<engine_schema::Compilation, String> {
    let sources = RuleSources::read(&scenario_file("rules.ini")).map_err(|e| format!("{e:?}"))?;
    let mut layers: Vec<IniLayer> = sources.layers().collect();
    for (name, text) in extra {
        layers.push(IniLayer { name, text });
    }
    compile_layers(&layers).map_err(|d| format!("{d:?}"))
}

// Only the unmodified pack is shared. Tests with patches or alternate inputs
// must still read and compile their own complete set of layers.
pub(crate) fn compiled_pack() -> engine_schema::Compilation {
    static PACK: std::sync::LazyLock<engine_schema::Compilation> =
        std::sync::LazyLock::new(|| compile_extra(&[]));
    PACK.clone()
}

pub(crate) fn compile_extra(extra: &[(&str, &str)]) -> engine_schema::Compilation {
    try_compile_extra(extra).expect("variant pack must compile")
}

pub(crate) fn scenario_file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("scenarios/skirmish-pack")
        .join(name)
}

fn read(name: &str) -> String {
    crate::ini::read_bundle(&scenario_file(name), 2 * 1024 * 1024).unwrap()
}

pub(crate) fn session() -> ScenarioSession {
    let scene = SceneFile::read(&scenario_file("scene.ini")).unwrap();
    let rules = RuleLayerFile::read(&scenario_file("rules.ini")).unwrap();
    let map =
        crate::app::scenario::map::load_scenario_map(&scenario_file("scenario.map"), None, &scene)
            .unwrap();
    ScenarioSession::from_map_with_scene(map.map, Some(&rules), &scene).unwrap()
}

pub(crate) fn map_cell(x: i32, y: i32) -> CellCoord {
    CellCoord {
        x: x + 80,
        y: y + 50,
    }
}

#[cfg(feature = "window")]
pub(crate) fn feedback_session() -> ScenarioSession {
    scenario_with("scene.ini", &read("testing/feedback.ini"))
}

#[cfg(feature = "window")]
pub(crate) fn feedback_visuals(host: &SessionHost) -> VisualConfig {
    let base = VisualConfig::read(scenario_file("visuals.ini")).unwrap();
    let extra = read("testing/feedback.visuals.ini");
    VisualConfig::compile(
        "visuals.ini",
        &format!("{base}\n{extra}"),
        host.rules(),
        host.symbols(),
    )
    .unwrap()
}
fn movement_scene(name: &str) -> ScenarioSession {
    fixture(
        &format!("{name}.scene.ini"),
        &read(&format!("testing/{name}.ini")),
    )
}

pub(crate) fn spawn_at(
    host: &mut SessionHost,
    template: &str,
    house: HouseId,
    cell: CellCoord,
) -> EntityId {
    let template = host.symbols().template(template).unwrap();
    let center = |n: i32| SimFixed::from_bits((i64::from(n) << 32) + (1 << 31));
    host.step(&[Command::Spawn {
        template,
        house,
        position: Position {
            x: center(cell.x),
            y: center(cell.y),
        },
    }])
    .unwrap();
    let sim = host.sim();
    sim.entities()
        .find(|&id| {
            sim.template(id) == Some(template)
                && sim.owner(id) == Some(house)
                && sim.position(id).is_some_and(|p| p.cell_floor() == cell)
        })
        .unwrap()
}

pub(crate) fn place_at(host: &mut SessionHost, name: &str, x: i32, y: i32) -> EntityId {
    let cell = map_cell(x, y);
    let id = spawn_at(host, name, PLAYER, cell);
    host.step(&[request(host, id, "Ability_PlaceBuilding")])
        .unwrap();
    let cast = host.sim().cast_sessions(id)[0].id;
    host.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: PLAYER,
        caster: id.into(),
        cast,
        target: AbilityTarget::Cell(cell),
    }])
    .unwrap();
    assert_eq!(
        host.sim().is_blueprint_pending(id),
        Some(false),
        "{name} at {cell:?}"
    );
    id
}

fn named(host: &SessionHost, kind: RuleKind, name: &str) -> u32 {
    host.symbols()
        .iter()
        .find(|entry| entry.kind == kind && entry.name == name)
        .unwrap_or_else(|| panic!("missing {kind:?} {name}"))
        .id
}

pub(crate) fn entity(host: &SessionHost, name: &str) -> EntityId {
    let template = host.symbols().template(name).unwrap();
    host.sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(template))
        .unwrap_or_else(|| panic!("missing spawned {name}"))
}

fn house_counter(host: &SessionHost, name: &str) -> i64 {
    host.sim()
        .counter(
            ScopeTarget::House(PLAYER),
            host.symbols().counter(name).unwrap(),
        )
        .unwrap()
}

pub(crate) fn request(host: &SessionHost, caster: EntityId, name: &str) -> Command {
    Command::RequestAbility {
        house: PLAYER,
        caster: caster.into(),
        ability: host.symbols().ability(name).unwrap(),
    }
}

pub(crate) fn fixture(name: &str, extra: &str) -> ScenarioSession {
    scenario_with(&format!("testing/{name}"), extra)
}

fn scenario_with(name: &str, extra: &str) -> ScenarioSession {
    let scene = SceneFile::read(&scenario_file(name)).unwrap();
    let map =
        crate::app::scenario::map::load_scenario_map(&scenario_file("scenario.map"), None, &scene)
            .unwrap();
    let compiled = compile_extra(&[(name, extra)]);
    ScenarioSession::from_compiled(std::sync::Arc::new(map.map), compiled, 0, Some(&scene)).unwrap()
}

mod skirmish_pack_tests;
