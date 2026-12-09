// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, Sim, StepError};

pub const RULES: &str = include_str!("../../fixtures/subcell-occupancy.ini");

pub fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

pub fn center(cell: CellCoord) -> Position {
    let fixed = |n: i32| SimFixed::from_bits((i64::from(n) << 32) + (1_i64 << 31));
    Position {
        x: fixed(cell.x),
        y: fixed(cell.y),
    }
}

pub fn setup(corridor: bool) -> (Sim, Symbols) {
    setup_with("", corridor)
}

/// Preserve a contact-only fixture for the crush and immunity assertions.
pub fn setup_contact() -> (Sim, Symbols) {
    setup_rules(
        &RULES.replacen(
            "[Pathfinding]",
            "[Pathfinding]\nPreScatterOnContact=false\nScatterChainDepth=0\nScatterAllSubCells=false",
            1,
        ),
        true,
    )
}

pub fn setup_with(extra: &str, corridor: bool) -> (Sim, Symbols) {
    setup_rules(&format!("{RULES}\n{extra}"), corridor)
}

pub fn setup_ray() -> (Sim, Symbols) {
    setup_rules(
        &RULES.replacen("[Pathfinding]", "[Pathfinding]\nPathSmoothing=DirectRay", 1),
        false,
    )
}

fn setup_rules(input: &str, corridor: bool) -> (Sim, Symbols) {
    let compiled = compile_ini("subcell-occupancy.ini", input).unwrap();
    let map = StaticMap::from_cells(
        (0..12)
            .flat_map(|y| {
                (0..16).map(move |x| {
                    (
                        cell(x, y),
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: corridor && y != 2,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 1,
            alliance: 0,
        },
        HouseSetup {
            side: 2,
            alliance: 2,
        },
    ];
    let sim = Sim::try_start_on_map(
        compiled.rules,
        houses,
        Arc::new(map),
        &Default::default(),
        &[],
    )
    .unwrap();
    (sim, compiled.symbols)
}

pub fn spawn(
    sim: &mut Sim,
    symbols: &Symbols,
    name: &str,
    house: u32,
    at: CellCoord,
) -> Option<EntityId> {
    let before: Vec<_> = sim.entities().collect();
    let state: Vec<_> = before
        .iter()
        .map(|&id| {
            (
                id,
                sim.owner(id),
                sim.health(id),
                sim.position(id),
                sim.ground_subcell(id),
            )
        })
        .collect();
    let result = sim.step(&[Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: center(at),
    }]);
    match result {
        Ok(_) => sim.entities().find(|id| !before.contains(id)),
        Err(StepError::InvalidPosition) => {
            assert_eq!(sim.entities().collect::<Vec<_>>(), before);
            for (id, owner, health, position, slot) in state {
                assert!(sim.is_alive(id));
                assert_eq!(sim.owner(id), owner);
                assert_eq!(sim.health(id), health);
                assert_eq!(sim.position(id), position);
                assert_eq!(sim.ground_subcell(id), slot);
            }
            None
        }
        Err(error) => panic!("unexpected spawn error: {error:?}"),
    }
}

pub fn order(sim: &mut Sim, ids: &[EntityId], target: CellCoord) {
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: ids.to_vec(),
        target,
        append: false,
    }])
    .unwrap();
}
