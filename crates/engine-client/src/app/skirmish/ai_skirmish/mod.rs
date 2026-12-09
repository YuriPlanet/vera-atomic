// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Test-only support for the deterministic AI and economy match.
use crate::app::{
    scenario::scene::SceneFile,
    session::{RuleLayerFile, ScenarioSession},
};
use crate::session::ai::{AiPlan, MAX_CONFIG_BYTES};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_sim::{HouseId, HouseOutcome};
use std::{
    error::Error,
    path::{Path, PathBuf},
};

mod match_observation;
mod tests;
mod threat_tests;

const DEFAULT_FRAMES: u64 = 4_000;

fn test_map() -> StaticMap {
    let elevated = [(14, 8), (14, 9), (15, 8), (15, 9), (11, 18), (36, 18)];
    StaticMap::from_cells(
        (0..28)
            .flat_map(|y| {
                (0..48).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: i16::from(elevated.contains(&(x, y))),
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap()
}

fn configure(session: &mut ScenarioSession, ai: &Path) -> Result<(), Box<dyn Error>> {
    let host = &mut session.host;
    let text = crate::ini::read(ai, MAX_CONFIG_BYTES)?;
    let plan = AiPlan::compile(
        &ai.to_string_lossy(),
        &text,
        host.rules(),
        host.symbols(),
        host.houses().len(),
    )?;
    host.configure_ai(Some(plan))?;
    Ok(())
}

fn winner(session: &ScenarioSession) -> Option<HouseId> {
    (0..session.host.houses().len() as u32)
        .map(HouseId)
        .find(|&house| session.host.sim().house_outcome(house) == Some(HouseOutcome::Victorious))
}
