// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Test-only support for the deterministic AI and economy match.
use crate::support::{
    demo::{DemoSession, RuleLayerFile},
    scene::SceneFile,
};
use engine_client::session::ai::{AiPlan, MAX_CONFIG_BYTES};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_sim::{HouseId, HouseOutcome};
use std::{
    error::Error,
    path::{Path, PathBuf},
};

#[path = "ai_skirmish/match_observation.rs"]
mod match_observation;
#[path = "ai_skirmish/tests.rs"]
mod tests;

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

fn configure(session: &mut DemoSession, ai: &Path) -> Result<(), Box<dyn Error>> {
    let host = &mut session.host;
    let text = engine_client::ini::read(ai, MAX_CONFIG_BYTES)?;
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

fn winner(session: &DemoSession) -> Option<HouseId> {
    (0..session.host.houses().len() as u32)
        .map(HouseId)
        .find(|&house| session.host.sim().house_outcome(house) == Some(HouseOutcome::Victorious))
}
