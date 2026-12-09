// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, TemplateId, compile_ini};
use engine_sim::{Command, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

pub fn position(x: i64, y: i64) -> Position {
    Position {
        x: SimFixed::from_bits((x << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits((y << 32) + (1_i64 << 31)),
    }
}

pub fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..16)
                .flat_map(|y| {
                    (0..16).map(move |x| {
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

pub fn setup(ini: &str) -> (Sim, Symbols) {
    let compiled = compile_ini("pr3.ini", ini).unwrap();
    let houses = (0..2)
        .map(|side| HouseSetup {
            side,
            alliance: side,
        })
        .collect();
    (
        Sim::try_new_on_map(compiled.rules, houses, map()).unwrap(),
        compiled.symbols,
    )
}

pub fn spawn(template: TemplateId, house: u32, x: i64, y: i64) -> Command {
    Command::Spawn {
        template,
        house: HouseId(house),
        position: position(x, y),
    }
}
