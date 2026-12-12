// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Static validation for sparse, periodically updated map resources.

use super::parse::{Index, Parse, Reader, call};
use super::typed::TileResourceDef;
use std::collections::BTreeSet;

#[derive(PartialEq)]
struct Cell(i32, i32, i64);

impl Parse for Cell {
    fn parse(text: &str, index: &mut Index) -> Result<Self, String> {
        let (name, args) = call(text)?;
        let ("Cell", [x, y, amount]) = (name, args.as_slice()) else {
            return Err("expected Cell(x,y,amount)".into());
        };
        Ok(Self(
            i32::parse(x, index)?,
            i32::parse(y, index)?,
            i64::parse(amount, index)?,
        ))
    }
}

pub(super) fn compile(reader: &mut Reader<'_>) -> TileResourceDef {
    let capacity: i64 = reader.required("Capacity").unwrap_or_default();
    let interval: u64 = reader.required("Interval").unwrap_or_default();
    let growth: i64 = reader.optional("Growth").unwrap_or_default();
    let spread: i64 = reader.optional("Spread").unwrap_or_default();
    let pulse = reader.optional("Pulse");
    let land_types = reader.optional("LandTypes").unwrap_or_default();
    let cells: Vec<Cell> = reader.optional("Cells").unwrap_or_default();
    for (key, valid, message) in [
        ("Capacity", capacity > 0, "Capacity must be positive"),
        ("Interval", interval > 0, "Interval must be positive"),
        ("Growth", growth >= 0, "Growth must be nonnegative"),
        ("Spread", spread >= 0, "Spread must be nonnegative"),
    ] {
        if !valid && let Some(field) = reader.section.fields.get(key) {
            reader.report(field, message);
        }
    }
    if let Some(field) = reader.section.fields.get("Cells") {
        if cells.len() > 20_000 {
            reader.report(field, "Cells must contain at most 20000 entries");
        }
        let mut seen = BTreeSet::new();
        if cells.iter().any(|cell| !seen.insert((cell.0, cell.1))) {
            reader.report(field, "duplicate resource Cell coordinates");
        }
        if cells.iter().any(|cell| !(0..=capacity).contains(&cell.2)) {
            reader.report(field, "Cell amount must be between 0 and Capacity");
        }
    }
    let mut cells: Vec<_> = cells
        .into_iter()
        .map(|Cell(x, y, amount)| (x, y, amount))
        .collect();
    cells.sort_unstable_by_key(|&(x, y, _)| (y, x));
    TileResourceDef {
        capacity,
        interval,
        growth,
        spread,
        pulse,
        cells,
        land_types,
    }
}
