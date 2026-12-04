// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only structure placements from the native scenario INI.

use super::{Sections, error, value};
use crate::{CellCoord, MapError};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StructureRecord {
    pub key: String,
    pub owner: String,
    pub type_id: String,
    /// Native health fraction; 256 is full strength. Admission is the caller's job.
    pub health: i32,
    pub cell: CellCoord,
    /// Native facing in 256 turns, with zero at north.
    pub facing: u8,
}

pub(super) fn parse(source: &str, sections: &Sections) -> Result<Vec<StructureRecord>, MapError> {
    let Some(rows) = sections.get("structures") else {
        return Ok(Vec::new());
    };
    let format = value(sections, "basic", "newiniformat")
        .map(str::parse::<i32>)
        .transpose()
        .map_err(|_| error(source, "Basic", "invalid NewINIFormat"))?
        .unwrap_or(0);
    rows.iter()
        .map(|(key, row)| parse_row(source, key, row, format))
        .collect()
}

fn parse_row(source: &str, key: &str, row: &str, format: i32) -> Result<StructureRecord, MapError> {
    let fields: Vec<_> = row.split(',').map(str::trim).collect();
    let invalid = |reason: &str| error(source, "Structures", format!("key {key}: {reason}"));
    let modern = format >= 4;
    if fields.len() < if modern { 6 } else { 5 } {
        return Err(invalid("missing required fields"));
    }
    if fields[0].is_empty() || fields[1].is_empty() {
        return Err(invalid("owner and type must be present"));
    }
    let number = |field: &str| {
        field
            .parse::<i32>()
            .map_err(|_| invalid("invalid numeric field"))
    };
    let health = number(fields[2])?;
    let (cell, facing_field) = if modern {
        (
            CellCoord {
                x: number(fields[3])?,
                y: number(fields[4])?,
            },
            fields[5],
        )
    } else {
        let packed = number(fields[3])?;
        if !(0..128 * 512).contains(&packed) {
            return Err(invalid("packed coordinate outside legacy grid"));
        }
        (
            CellCoord {
                x: packed % 128,
                y: packed / 128,
            },
            fields[4],
        )
    };
    if !(0..512).contains(&cell.x) || !(0..512).contains(&cell.y) {
        return Err(invalid("coordinate outside retail grid"));
    }
    let facing =
        u8::try_from(number(facing_field)?).map_err(|_| invalid("facing outside 0..255"))?;
    Ok(StructureRecord {
        key: key.to_owned(),
        owner: fields[0].to_owned(),
        type_id: fields[1].to_owned(),
        health,
        cell,
        facing,
    })
}
