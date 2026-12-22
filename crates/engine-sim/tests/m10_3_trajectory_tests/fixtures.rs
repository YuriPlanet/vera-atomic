// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Rule compilation, maps and spawn helpers for A1 trajectories.

use crate::*;
use engine_map::TerrainCell;
use engine_schema::{Compilation, RuleKind, RuleSources, Symbols, compile_layers};
use std::path::PathBuf;
use std::sync::OnceLock;

// ---------------------------------------------------------------------------
// Rules and maps
// ---------------------------------------------------------------------------

pub(super) fn pack() -> &'static Compilation {
    static PACK: OnceLock<Compilation> = OnceLock::new();
    PACK.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../engine-client/scenarios/skirmish-pack");
        let sources = RuleSources::read(&root.join("rules.ini")).unwrap();
        compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap()
    })
}

pub(super) fn sandbox() -> &'static Compilation {
    static SANDBOX: OnceLock<Compilation> = OnceLock::new();
    SANDBOX.get_or_init(|| {
        let root =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../engine-client/scenarios/yr-sandbox");
        let sources = RuleSources::read(&root.join("rules.ini")).unwrap();
        compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap()
    })
}

pub(super) fn terrain_cell(land_type: u8) -> TerrainCell {
    TerrainCell {
        ramp: 0,
        land_type,
        height: 0,
        blocked: false,
        edges: 15,
    }
}

pub(super) fn flat_map(width: i32, height: i32) -> Arc<StaticMap> {
    let cells = (0..height)
        .flat_map(|y| (0..width).map(move |x| (CellCoord { x, y }, terrain_cell(0))))
        .collect();
    Arc::new(StaticMap::from_cells(cells).unwrap())
}

pub(super) fn coast_map(width: i32, height: i32) -> Arc<StaticMap> {
    let cells = (0..height)
        .flat_map(|y| {
            (0..width).map(move |x| {
                (
                    CellCoord { x, y },
                    terrain_cell(if x >= 20 { 3 } else { 0 }),
                )
            })
        })
        .collect();
    Arc::new(StaticMap::from_cells(cells).unwrap())
}

pub(super) fn centered(x: i32, y: i32) -> Position {
    let center = |v: i32| SimFixed::from_bits((i64::from(v) << 32) + (1 << 31));
    Position {
        x: center(x),
        y: center(y),
    }
}

pub(super) fn spawn(s: &Symbols, house: u32, name: &str, x: i32, y: i32) -> Command {
    Command::Spawn {
        template: s
            .template(name)
            .unwrap_or_else(|| panic!("template {name}")),
        house: HouseId(house),
        position: centered(x, y),
    }
}

pub(super) fn resource(s: &Symbols, name: &str) -> engine_schema::TileResourceId {
    let id = s
        .iter()
        .find(|i| i.kind == RuleKind::TileResource && i.name == name)
        .unwrap_or_else(|| panic!("tile resource {name}"))
        .id;
    engine_schema::TileResourceId(id)
}
