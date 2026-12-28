// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Static compilation of signed elevation difference multipliers.

use super::parse::{Fixed, Index, Parse, Reader, call};
use super::typed::ElevationModelDef;

impl Parse for super::typed::RangeElevation {
    fn parse(text: &str, index: &mut Index) -> Result<Self, String> {
        let (name, args) = call(text)?;
        let ("Planar" | "Spatial", [levels, increment, cap]) = (name, args.as_slice()) else {
            return Err(
                "expected Planar(levels,increment,cap) or Spatial(levels,increment,cap)".into(),
            );
        };
        let profile = Self {
            levels: u16::parse(levels, index)?,
            increment: Fixed::parse(increment, index)?.0,
            cap: Fixed::parse(cap, index)?.0,
            spatial: name == "Spatial",
        };
        profile.validate()?;
        Ok(profile)
    }
}

#[derive(PartialEq)]
struct Entry(i32, i64);

impl Parse for Entry {
    fn parse(text: &str, index: &mut Index) -> Result<Self, String> {
        let (name, args) = call(text)?;
        let ("Delta", [difference, factor]) = (name, args.as_slice()) else {
            return Err("expected Delta(level_difference,multiplier)".into());
        };
        let difference = i32::parse(difference, index)?;
        let factor = Fixed::parse(factor, index)?.0;
        if !(-1024..=1024).contains(&difference) {
            return Err("elevation level difference must be between -1024 and 1024".into());
        }
        if !(0..=(64_i64 << 32)).contains(&factor) {
            return Err("elevation multiplier must be between 0 and 64".into());
        }
        Ok(Self(difference, factor))
    }
}

fn table(reader: &mut Reader<'_>, key: &'static str) -> Vec<(i32, i64)> {
    let entries: Vec<Entry> = reader.optional(key).unwrap_or_default();
    if entries.len() > 256
        && let Some(field) = reader.section.fields.get(key)
    {
        reader.report(field, "elevation table must contain at most 256 entries");
    }
    let mut entries: Vec<_> = entries
        .into_iter()
        .map(|Entry(delta, factor)| (delta, factor))
        .collect();
    entries.sort_unstable_by_key(|entry| entry.0);
    if entries.windows(2).any(|pair| pair[0].0 == pair[1].0)
        && let Some(field) = reader.section.fields.get(key)
    {
        reader.report(field, "duplicate elevation level difference");
    }
    entries
}

pub(super) fn compile(reader: &mut Reader<'_>) -> ElevationModelDef {
    ElevationModelDef {
        damage_by_delta: table(reader, "DamageByDelta"),
        range_by_delta: table(reader, "RangeByDelta"),
    }
}
