// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{CellCoord, StaticMap, invalid, required};
use engine_map::TerrainCell;
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};

const MAX_CELLS: usize = 65_536;

#[derive(Clone, Debug)]
pub(super) struct Grid {
    width: i32,
    height: i32,
    cells: BTreeMap<CellCoord, TerrainCell>,
}

impl Grid {
    pub(super) fn parse(
        source: &str,
        line: usize,
        fields: &mut BTreeMap<String, (usize, String)>,
    ) -> io::Result<Self> {
        let at = fields.get("Size").map_or(line, |entry| entry.0);
        let size = required(fields, source, "Map", line, "Size")?;
        let dimensions = size.split_once(',').and_then(|(width, height)| {
            Some((
                width.trim().parse::<i32>().ok()?,
                height.trim().parse::<i32>().ok()?,
            ))
        });
        let Some((width, height)) = dimensions.filter(|&(width, height)| {
            width > 0 && height > 0 && i64::from(width) * i64::from(height) <= MAX_CELLS as i64
        }) else {
            return Err(invalid(
                source,
                "Map",
                at,
                "Size must be width,height with 1..=65536 cells",
            ));
        };
        let mut cells = BTreeMap::new();
        let contains =
            |cell: CellCoord| (0..width).contains(&cell.x) && (0..height).contains(&cell.y);
        if let Some((at, heights)) = fields.remove("Heights") {
            for item in heights.split(',') {
                let Some((coords, value)) = item.rsplit_once(':') else {
                    return Err(invalid(
                        source,
                        "Map",
                        at,
                        "Heights must contain x:y:level values",
                    ));
                };
                let cell = coordinate(coords)
                    .filter(|&cell| contains(cell))
                    .ok_or_else(|| {
                        invalid(source, "Map", at, "invalid or out-of-bounds height cell")
                    })?;
                let height = value.trim().parse().map_err(|_| {
                    invalid(source, "Map", at, "height must be a signed 16-bit value")
                })?;
                if cells
                    .insert(cell, TerrainCell { height, ..flat() })
                    .is_some()
                {
                    return Err(invalid(source, "Map", at, "duplicate height cell"));
                }
            }
        }
        if let Some((at, blocked)) = fields.remove("Blocked") {
            for item in blocked.split(',') {
                let cell = coordinate(item)
                    .filter(|&cell| contains(cell))
                    .ok_or_else(|| {
                        invalid(source, "Map", at, "invalid or out-of-bounds blocked cell")
                    })?;
                let terrain = cells.entry(cell).or_insert_with(flat);
                if terrain.blocked {
                    return Err(invalid(source, "Map", at, "duplicate blocked cell"));
                }
                terrain.blocked = true;
            }
        }
        if let Some((at, land_types)) = fields.remove("LandTypes") {
            let mut seen = BTreeSet::new();
            for item in land_types.split(',') {
                let Some((coords, name)) = item.rsplit_once(':') else {
                    return Err(invalid(
                        source,
                        "Map",
                        at,
                        "LandTypes must contain x:y:LandType values",
                    ));
                };
                let cell = coordinate(coords)
                    .filter(|&cell| contains(cell))
                    .ok_or_else(|| {
                        invalid(source, "Map", at, "invalid or out-of-bounds LandType cell")
                    })?;
                if !seen.insert(cell) {
                    return Err(invalid(source, "Map", at, "duplicate LandType cell"));
                }
                use engine_schema::LandType;
                let land = match name.trim() {
                    "Clear" => LandType::Clear,
                    "Road" => LandType::Road,
                    "Rough" => LandType::Rough,
                    "Water" => LandType::Water,
                    "Beach" => LandType::Beach,
                    "Rock" => LandType::Rock,
                    "Cliff" => LandType::Cliff,
                    "Ice" => LandType::Ice,
                    "Paving" => LandType::Paving,
                    _ => return Err(invalid(source, "Map", at, "unknown LandType")),
                };
                cells.entry(cell).or_insert_with(flat).land_type = land as u8;
            }
        }
        Ok(Self {
            width,
            height,
            cells,
        })
    }

    pub(super) fn build(&self) -> io::Result<StaticMap> {
        let cells = (0..self.height)
            .flat_map(|y| (0..self.width).map(move |x| CellCoord { x, y }))
            .map(|cell| (cell, self.cells.get(&cell).copied().unwrap_or_else(flat)))
            .collect();
        StaticMap::from_cells(cells).map_err(io::Error::other)
    }
}

fn coordinate(text: &str) -> Option<CellCoord> {
    let (x, y) = text.split_once(':')?;
    Some(CellCoord {
        x: x.trim().parse().ok()?,
        y: y.trim().parse().ok()?,
    })
}

fn flat() -> TerrainCell {
    TerrainCell {
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    }
}
