// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Map-independent authored surfaces and directed navigation links.
use super::parse::{Index, Parse, Reader};
use super::terrain::LandType;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SurfacePoint {
    pub x: i32,
    pub y: i32,
    pub surface_id: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum OccupiedSurfacePolicy {
    Reject,
    Destroy,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SurfaceSpanDef {
    pub surface_id: u16,
    pub from: (i32, i32),
    pub to: (i32, i32),
    pub height: i16,
    pub land_type: LandType,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SurfaceLinkDef {
    pub from: SurfacePoint,
    pub to: SurfacePoint,
    /// Entry headings in order E, S, W, N, SE, SW, NW, NE.
    pub entry_mask: u8,
    /// Logical ticks out of world space while holding the exit lease.
    pub transit_ticks: u16,
}

#[derive(PartialEq)]
struct Point((i32, i32));
impl Parse for Point {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        let mut parts = s.split(',').map(str::trim);
        let x = parts
            .next()
            .ok_or("expected x,y")?
            .parse()
            .map_err(|_| "invalid x")?;
        let y = parts
            .next()
            .ok_or("expected x,y")?
            .parse()
            .map_err(|_| "invalid y")?;
        if parts.next().is_some() {
            return Err("expected x,y".into());
        }
        Ok(Self((x, y)))
    }
}
impl Parse for SurfacePoint {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        let mut parts = s.split(',').map(str::trim);
        let x = parts
            .next()
            .ok_or("expected x,y,surface")?
            .parse()
            .map_err(|_| "invalid x")?;
        let y = parts
            .next()
            .ok_or("expected x,y,surface")?
            .parse()
            .map_err(|_| "invalid y")?;
        let surface_id = parts
            .next()
            .ok_or("expected x,y,surface")?
            .parse()
            .map_err(|_| "invalid surface")?;
        if parts.next().is_some() {
            return Err("expected x,y,surface".into());
        }
        Ok(Self { x, y, surface_id })
    }
}
#[derive(PartialEq)]
struct Height(i16);
impl Parse for Height {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        s.trim()
            .parse()
            .map(Self)
            .map_err(|_| "invalid height".into())
    }
}
#[derive(PartialEq)]
struct EntryDirections(u8);
impl Parse for EntryDirections {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        if s.trim() == "Any" {
            return Ok(Self(u8::MAX));
        }
        let mut mask = 0;
        for direction in s.split(',').map(str::trim) {
            let bit = match direction {
                "E" => 0,
                "S" => 1,
                "W" => 2,
                "N" => 3,
                "SE" => 4,
                "SW" => 5,
                "NW" => 6,
                "NE" => 7,
                _ => return Err(format!("invalid entry direction {direction}")),
            };
            if mask & (1 << bit) != 0 {
                return Err(format!("duplicate entry direction {direction}"));
            }
            mask |= 1 << bit;
        }
        Ok(Self(mask))
    }
}

pub(super) fn span(reader: &mut Reader<'_>) -> SurfaceSpanDef {
    let surface_id = reader.required::<u16>("SurfaceId").unwrap_or(0);
    let from = reader.required::<Point>("From").map_or((0, 0), |v| v.0);
    let to = reader.required::<Point>("To").map_or((0, 0), |v| v.0);
    let height = reader.required::<Height>("Height").map_or(0, |v| v.0);
    let land_type = reader.required("LandType").unwrap_or(LandType::Clear);
    if surface_id == 0
        && let Some(field) = reader.section.fields.get("SurfaceId")
    {
        reader.report(field, "SurfaceId 0 is reserved for base terrain");
    }
    let width = i64::from(to.0) - i64::from(from.0) + 1;
    let height_cells = i64::from(to.1) - i64::from(from.1) + 1;
    if (!(1..=512).contains(&width) || !(1..=512).contains(&height_cells))
        && let Some(field) = reader.section.fields.get("To")
    {
        reader.report(
            field,
            "span bounds must be ordered and at most 512 cells per axis",
        );
    }
    SurfaceSpanDef {
        surface_id,
        from,
        to,
        height,
        land_type,
    }
}

pub(super) fn link(reader: &mut Reader<'_>) -> SurfaceLinkDef {
    let fallback = SurfacePoint {
        x: 0,
        y: 0,
        surface_id: 0,
    };
    let from = reader.required("From").unwrap_or(fallback);
    let to = reader.required("To").unwrap_or(fallback);
    let entry_mask = reader
        .optional::<EntryDirections>("EntryDirections")
        .map_or(u8::MAX, |v| v.0);
    if from == to
        && let Some(field) = reader.section.fields.get("To")
    {
        reader.report(field, "link endpoints must differ");
    }
    SurfaceLinkDef {
        from,
        to,
        entry_mask,
        transit_ticks: reader.optional("TransitTicks").unwrap_or(0),
    }
}
