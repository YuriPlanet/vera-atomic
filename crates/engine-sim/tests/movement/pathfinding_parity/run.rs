// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Execute fixture commands against the real simulation and retain observations.
use std::sync::Arc;

use engine_map::CellCoord;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{
    Command, EntityId, HouseId, HouseSetup, InitialEntitySpawn, InitialScene,
    MovementDiagnosticKind, Sim,
};

use super::fixture::{Fixture, ObstacleKind};

#[derive(Default)]
pub struct ActorRun {
    pub cells: Vec<CellCoord>,
    pub first_target: Option<u64>,
    pub retired: Option<u64>,
    pub health: Option<(i64, i64)>,
    pub house: Option<HouseId>,
    pub distance_q32: u128,
    pub previous: Option<(i64, i64)>,
    pub positions: Vec<Option<(i64, i64)>>,
}

pub struct Run {
    pub actors: Vec<ActorRun>,
    pub search_pops: usize,
    pub zone_rejects: usize,
    pub accepted: usize,
    pub searches_by_urgency: [usize; 3],
    pub urgency_by_frame: Vec<[usize; 3]>,
    pub path_cost_checks: usize,
    pub diagnostics: Vec<(u64, Option<EntityId>, MovementDiagnosticKind)>,
    pub rejections: Vec<(u64, Option<EntityId>, MovementDiagnosticKind)>,
    pub hashes: Vec<u64>,
}

fn template(symbols: &Symbols, reference_type: &str) -> engine_schema::TemplateId {
    let name = match reference_type {
        "TANK" => "Tank",
        "GI" => "Infantry",
        "SLOWGI" => "SlowInfantry",
        "HOVER" => "Amphibious",
        other => panic!("unknown reference actor {other}"),
    };
    symbols.template(name).unwrap()
}

pub fn execute(fixture: &Fixture, rules: &str) -> Run {
    let compilation = compile_ini("pathfinding-parity-rules.ini", rules)
        .unwrap_or_else(|diagnostics| panic!("{}: {diagnostics:?}", fixture.name));
    let mut scene = InitialScene::default();
    for actor in &fixture.actors {
        scene.spawns.push(InitialEntitySpawn {
            surface_id: 0,
            cell: actor.cell,
            template: template(&compilation.symbols, &actor.kind),
            house: actor.house,
            facing: 0,
            health_override: actor.health,
        });
    }
    for &(kind, cell) in &fixture.obstacles {
        let name = match kind {
            ObstacleKind::Building => "Blocker",
            ObstacleKind::Wall => "Wall",
        };
        scene.spawns.push(InitialEntitySpawn {
            surface_id: 0,
            cell,
            template: compilation.symbols.template(name).unwrap(),
            house: HouseId(0),
            facing: 0,
            health_override: None,
        });
    }
    let houses = (0..2)
        .map(|id| HouseSetup {
            side: id,
            alliance: id,
        })
        .collect();
    let mut sim = Sim::try_start_on_map(
        compilation.rules,
        houses,
        Arc::new(fixture.map.clone()),
        &scene,
        &[],
    )
    .unwrap_or_else(|error| panic!("{}: {error}", fixture.name));
    let entities: Vec<_> = sim.entities().collect();
    assert_eq!(
        entities.len(),
        scene.spawns.len(),
        "{}: missing initial entity",
        fixture.name
    );
    for (&entity, spawn) in entities.iter().zip(&scene.spawns) {
        assert_eq!(
            sim.owner(entity),
            Some(spawn.house),
            "{}: spawn owner",
            fixture.name
        );
        assert_eq!(
            sim.template(entity),
            Some(spawn.template),
            "{}: spawn template",
            fixture.name
        );
        assert_eq!(
            sim.position(entity).map(|p| p.cell_floor()),
            Some(spawn.cell),
            "{}: spawn cell",
            fixture.name
        );
    }
    let mut result = Run {
        actors: (0..fixture.actors.len())
            .map(|_| ActorRun::default())
            .collect(),
        search_pops: 0,
        zone_rejects: 0,
        accepted: 0,
        searches_by_urgency: [0; 3],
        urgency_by_frame: vec![[0; 3]],
        path_cost_checks: 0,
        diagnostics: Vec::new(),
        rejections: Vec::new(),
        hashes: Vec::new(),
    };
    for frame in 0..=fixture.frames {
        if frame > 0 {
            let mut commands = Vec::new();
            for action in fixture.moves.iter().filter(|action| action.frame == frame) {
                commands.push(Command::Move {
                    house: fixture.actors[action.actor].house,
                    entities: vec![entities[action.actor]],
                    target: action.target,
                    append: false,
                });
            }
            for action in fixture.retire.iter().filter(|action| action.frame == frame) {
                let index = fixture
                    .obstacles
                    .iter()
                    .position(|&(kind, cell)| kind == action.kind && cell == action.cell)
                    .unwrap_or_else(|| panic!("{}: missing gate", fixture.name));
                commands.push(Command::Despawn {
                    entity: entities[fixture.actors.len() + index],
                });
            }
            sim.step(&commands)
                .unwrap_or_else(|error| panic!("{}: frame {frame}: {error:?}", fixture.name));
            let work = sim.movement_work();
            result.search_pops += work.search_pops;
            result.zone_rejects += work.zone_rejects;
            result.accepted += work.orders_accepted;
            for (total, frame_count) in result
                .searches_by_urgency
                .iter_mut()
                .zip(work.searches_by_urgency)
            {
                *total += frame_count;
            }
            result.urgency_by_frame.push(work.searches_by_urgency);
            result.path_cost_checks += work.path_cost_checks;
            result.diagnostics.extend(
                sim.movement_diagnostics()
                    .iter()
                    .map(|item| (frame, item.entity, item.kind)),
            );
            result.rejections.extend(
                sim.movement_diagnostics()
                    .iter()
                    .filter(|item| item.kind.is_order_rejection())
                    .map(|item| (frame, item.entity, item.kind)),
            );
        }
        result.hashes.push(sim.state_hash());
        for (index, (&entity, observed)) in entities.iter().zip(&mut result.actors).enumerate() {
            let Some(position) = sim.position(entity) else {
                observed.positions.push(None);
                observed.retired.get_or_insert(frame);
                observed.health = None;
                observed.house = None;
                continue;
            };
            let cell = position.cell_floor();
            if observed.cells.last() != Some(&cell) {
                observed.cells.push(cell);
            }
            if fixture.moves.iter().any(|action| {
                action.actor == index && action.target == cell && action.frame <= frame
            }) {
                observed.first_target.get_or_insert(frame);
            }
            let (x, y) = (position.x.to_bits(), position.y.to_bits());
            observed.positions.push(Some((x, y)));
            if let Some((previous_x, previous_y)) = observed.previous {
                let dx = i128::from(x) - i128::from(previous_x);
                let dy = i128::from(y) - i128::from(previous_y);
                observed.distance_q32 += (dx * dx + dy * dy).unsigned_abs().isqrt();
            }
            observed.previous = Some((x, y));
            observed.health = sim.health(entity);
            observed.house = sim.owner(entity);
        }
    }
    result
}
