// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Account scope and fee modes exercised through authored INI and public commands.

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::Rules;
use engine_sim::{HouseSetup, InitError, Position, Sim};
use std::sync::Arc;

#[path = "payer/availability.rs"]
mod availability;
#[path = "payer/concurrent.rs"]
mod concurrent;
#[path = "payer/cost_modes.rs"]
mod cost_modes;
#[path = "payer/funding.rs"]
mod funding;
#[path = "payer/queue_accounts.rs"]
mod queue_accounts;
#[path = "payer/transform.rs"]
mod transform;

fn position(x: i64, y: i64) -> Position {
    let axis = |value| SimFixed::from_bits((value << 32) + (1_i64 << 31));
    Position {
        x: axis(x),
        y: axis(y),
    }
}

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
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
        .unwrap(),
    )
}

fn houses() -> Vec<HouseSetup> {
    (0..2)
        .map(|side| HouseSetup {
            side,
            alliance: side,
        })
        .collect()
}

fn try_sim(rules: Rules) -> Result<Sim, InitError> {
    Sim::try_new_on_map(rules, houses(), map())
}
