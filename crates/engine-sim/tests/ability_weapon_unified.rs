// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{AbilityTarget, Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};

#[path = "ability_weapon_unified/burst.rs"]
mod burst;
#[path = "ability_weapon_unified/charge_condition.rs"]
mod charge_condition;
#[path = "ability_weapon_unified/queue.rs"]
mod queue;
#[path = "ability_weapon_unified/selection.rs"]
mod selection;
#[path = "ability_weapon_unified/sustain.rs"]
mod sustain;

fn spawn_at(symbols: &engine_schema::Symbols, name: &str, house: u32, x: i32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    }
}

fn setup_sample(ini: &str) -> (Sim, engine_schema::Symbols) {
    let compiled = compile_ini("ability-targets.ini", ini).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..8)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ],
        map,
    )
    .unwrap();
    (sim, compiled.symbols)
}
