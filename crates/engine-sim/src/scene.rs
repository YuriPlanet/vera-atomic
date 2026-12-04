// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Trusted, one-shot scene initialization before the first event phase.

use super::*;
use crate::frame_observer::NoFrameObserver;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InitialTileResource {
    pub cell: CellCoord,
    pub resource: TileResourceId,
    pub amount: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InitialEntitySpawn {
    pub cell: CellCoord,
    pub template: TemplateId,
    pub house: HouseId,
    /// Unsigned turn: +X is zero and +Y is one quarter turn.
    pub facing: u16,
    pub health_override: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InitialScene {
    /// Replace the complete rule-defined cell list for each specified resource.
    pub replace_resource_cells: Vec<TileResourceId>,
    pub resources: Vec<InitialTileResource>,
    pub spawns: Vec<InitialEntitySpawn>,
}

#[derive(Debug)]
pub enum SceneInitError {
    Rules(InitError),
    Replacement { index: usize, problem: SceneProblem },
    Resource { index: usize, problem: SceneProblem },
    Spawn { index: usize, problem: SceneProblem },
    Setup(StepError),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SceneProblem {
    InvalidResource(TileResourceId),
    DuplicateResource(TileResourceId, CellCoord),
    InvalidResourceAmount(TileResourceId, i64),
    ResourceCapacity,
    InvalidCell(CellCoord),
    DuplicateReplacement(TileResourceId),
    InvalidTemplate(TemplateId),
    InvalidHouse(HouseId),
    InvalidHealth(TemplateId, i64),
    InvalidProjectile(TemplateId),
    InvalidFootprint(CellCoord),
    EntityCapacity,
    Commit(StepError),
}

impl std::fmt::Display for SceneInitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for SceneInitError {}

impl Sim {
    /// Assemble a trusted scene, then run its setup as the first simulation frame.
    /// No partially initialized simulation is returned on error.
    pub fn try_start_on_map(
        rules: Rules,
        houses: Vec<HouseSetup>,
        map: Arc<StaticMap>,
        scene: &InitialScene,
        setup: &[Command],
    ) -> Result<Self, SceneInitError> {
        if houses.len() > MAX_PLAYERS as usize {
            return Err(SceneInitError::Rules(InitError {
                player_limit_exceeded: true,
                ..InitError::default()
            }));
        }
        let prepared = if scene.replace_resource_cells.is_empty() && scene.resources.is_empty() {
            None
        } else {
            Some(
                tile_resources::TileResources::prepare(Some(&map), &rules, Some(scene)).map_err(
                    |error| match error {
                        tile_resources::TileResourceInitError::Rule(id) => {
                            SceneInitError::Rules(resource_rule_error(id))
                        }
                        tile_resources::TileResourceInitError::Replacement { index, problem } => {
                            SceneInitError::Replacement { index, problem }
                        }
                        tile_resources::TileResourceInitError::Resource { index, problem } => {
                            SceneInitError::Resource { index, problem }
                        }
                    },
                )?,
            )
        };
        let mut sim = Self::try_new_inner(rules, houses, Some(map), prepared)
            .map_err(SceneInitError::Rules)?;
        sim.validate_scene_spawns(&scene.spawns)?;
        let mut failed_spawn = None;
        sim.step_with_receipt_inner::<false, false>(
            setup,
            &mut NoFrameObserver,
            &scene.spawns,
            &mut failed_spawn,
        )
        .map_err(|error| match failed_spawn {
            Some((index, source)) => SceneInitError::Spawn {
                index,
                problem: SceneProblem::Commit(source),
            },
            None => SceneInitError::Setup(error),
        })?;
        Ok(sim)
    }

    fn validate_scene_spawns(&self, spawns: &[InitialEntitySpawn]) -> Result<(), SceneInitError> {
        if spawns.is_empty() {
            return Ok(());
        }
        if spawns.len() > MAX_ENTITIES {
            return Err(SceneInitError::Spawn {
                index: MAX_ENTITIES,
                problem: SceneProblem::EntityCapacity,
            });
        }
        let map = self.map.as_deref().expect("scene has map");
        let mut occupied = vec![false; map.bounds().map_or(0, |bounds| bounds.len())];
        for (index, spawn) in spawns.iter().enumerate() {
            let reject = |problem| SceneInitError::Spawn { index, problem };
            if spawn.house.0 as usize >= self.houses.len() {
                return Err(reject(SceneProblem::InvalidHouse(spawn.house)));
            }
            let Some(def) = self.rules.templates().get(spawn.template.0 as usize) else {
                return Err(reject(SceneProblem::InvalidTemplate(spawn.template)));
            };
            if def
                .locomotor
                .and_then(|id| self.rules.locomotors.get(id.0 as usize))
                .is_some_and(|l| l.mode == Some(engine_schema::LocomotorMode::Ballistic))
            {
                return Err(reject(SceneProblem::InvalidProjectile(spawn.template)));
            }
            if let Some(hp) = spawn.health_override
                && !def.max_hp.is_some_and(|max| hp > 0 && hp <= max)
            {
                return Err(reject(SceneProblem::InvalidHealth(spawn.template, hp)));
            }
            let position = Position::at_cell_center(spawn.cell);
            if !self.can_spawn_topology_as(spawn.template, position, true) {
                return Err(reject(SceneProblem::InvalidFootprint(spawn.cell)));
            }
            if self.template_air_profile(spawn.template).is_some()
                || self.nonexclusive_template(spawn.template)
            {
                continue;
            }
            let cells = self
                .template_cells(spawn.template, spawn.cell)
                .ok_or_else(|| reject(SceneProblem::InvalidFootprint(spawn.cell)))?;
            for cell in &cells {
                let Some(at) = map.bounds().and_then(|bounds| bounds.index(*cell)) else {
                    return Err(reject(SceneProblem::InvalidFootprint(*cell)));
                };
                if occupied[at.as_usize()] {
                    return Err(reject(SceneProblem::InvalidFootprint(*cell)));
                }
            }
            for cell in cells {
                let at = map
                    .bounds()
                    .and_then(|bounds| bounds.index(cell))
                    .expect("validated cell");
                occupied[at.as_usize()] = true;
            }
        }
        Ok(())
    }
}

pub(super) fn resource_rule_error(id: TileResourceId) -> InitError {
    let mut error = InitError::default();
    error.reject(
        RuntimeUnsupported::TileResource(id),
        None,
        RuntimeUnsupportedReason::Field("initial resource cells, map or resource capacity"),
    );
    error
}
