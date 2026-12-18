// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Per-material palette adjustments for indexed SHP artwork.
//! Semantic colours are resolved once per decoded frame, never per draw.

use super::{Remap, effects};
use crate::ini::{Fields, IniError, diagnostic};
use engine_assets::pal_file::Palette;

#[derive(Clone, Debug, Default, Ord, PartialOrd, Eq, PartialEq)]
pub(crate) struct PaletteStyle {
    pub unlit: bool,
    ramps: Vec<Ramp>,
}

#[derive(Clone, Debug, Ord, PartialOrd, Eq, PartialEq)]
struct Ramp {
    first: u8,
    last: u8,
    from: [u8; 3],
    to: [u8; 3],
}

impl Ramp {
    fn parse(index: &str, value: &str) -> Option<Self> {
        let (first, last, from, to) = if let Some((lo, hi)) = index.split_once("..") {
            let (a, b) = value.split_once(',')?;
            let lo = lo.parse::<u8>().ok()?;
            let hi = hi.parse::<u8>().ok()?;
            if lo >= hi {
                return None;
            }
            (lo, hi, a, b)
        } else {
            let i = index.parse::<u8>().ok()?;
            (i, i, value, value)
        };
        (first != 0).then_some(Self {
            first,
            last,
            from: effects::rgb_hex(from.trim())?,
            to: effects::rgb_hex(to.trim())?,
        })
    }
    fn at(&self, index: u8) -> [u8; 3] {
        let n = u16::from(self.last - self.first).max(1);
        let k = u16::from(index - self.first);
        std::array::from_fn(|c| {
            ((u16::from(self.from[c]) * (n - k) + u16::from(self.to[c]) * k + n / 2) / n) as u8
        })
    }
}

pub(super) fn compile(
    fields: &mut Fields,
    source: &str,
    section: &str,
    vxl: bool,
) -> Result<(Remap, PaletteStyle), IniError> {
    let remap = match fields.remove("Remap") {
        None => Remap::None,
        Some((_, value)) if value == "None" => Remap::None,
        Some((_, value)) if value == "House" => Remap::House,
        Some((_, value)) if value == "Viewer" => Remap::Viewer,
        Some((at, _)) => {
            return Err(diagnostic(
                source,
                section,
                at,
                "Remap must be None, Viewer or House",
            ));
        }
    };
    let mut style = PaletteStyle::default();
    if vxl {
        // The voxel lighting path consumes a VPL, not an indexed SHP ramp.
        return Ok((remap, style));
    }
    style.unlit = effects::flag(fields, source, section, "Unlit")?;
    const PREFIX: &str = "PaletteRamp.";
    let mut used = [false; 256];
    if remap != Remap::None {
        used[16..32].fill(true);
    }
    for (key, (line, value)) in fields
        .range(PREFIX.to_owned()..)
        .take_while(|(k, _)| k.starts_with(PREFIX))
    {
        let ramp = Ramp::parse(&key[PREFIX.len()..], value).ok_or_else(|| {
            diagnostic(
                source,
                section,
                *line,
                "PaletteRamp requires i=RRGGBB or i..j=RRGGBB,RRGGBB with 1 <= i < j <= 255",
            )
        })?;
        let range = &mut used[usize::from(ramp.first)..=usize::from(ramp.last)];
        if range.contains(&true) {
            return Err(diagnostic(
                source,
                section,
                *line,
                "PaletteRamp overlaps another ramp or the house remap",
            ));
        }
        range.fill(true);
        style.ramps.push(ramp);
    }
    if !style.ramps.is_empty() {
        fields.retain(|k, _| !k.starts_with(PREFIX));
        style.ramps.sort_unstable();
    }
    Ok((remap, style))
}

impl PaletteStyle {
    pub(crate) fn apply(&self, base: &Palette) -> Palette {
        if self.ramps.is_empty() {
            return base.clone();
        }
        let mut ramps = self.ramps.iter().peekable();
        Palette::from_rgb(|index| {
            if let Some(r) = ramps.peek()
                && index >= r.first
            {
                let color = r.at(index);
                if index == r.last {
                    ramps.next();
                }
                return color;
            }
            let c = base.color(index);
            [c.r, c.g, c.b]
        })
    }
}
