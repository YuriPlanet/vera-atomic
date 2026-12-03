// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compile shape-specific parameters into a single typed area shape.

use super::super::error;
use super::super::parse::{Fixed, Index, Parse, Reader};
use super::super::typed::AreaShape;

enum ShapeName {
    Cylinder,
    Sphere,
    Cone,
    Line,
}
impl Parse for ShapeName {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        match s.trim() {
            "Cylinder" => Ok(Self::Cylinder),
            "Sphere" => Ok(Self::Sphere),
            "Cone" => Ok(Self::Cone),
            "Line" => Ok(Self::Line),
            _ => Err(format!("invalid area shape {s}")),
        }
    }
}

pub(super) fn shape(reader: &mut Reader<'_>) -> AreaShape {
    let name = reader
        .optional::<ShapeName>("Shape")
        .unwrap_or(ShapeName::Cylinder);
    let cosine = reader.optional::<Fixed>("CosHalfAngle").map(|v| v.0);
    let width = reader.optional::<Fixed>("HalfWidth").map(|v| v.0);
    for (key, valid, message) in [
        (
            "CosHalfAngle",
            matches!(name, ShapeName::Cone)
                && cosine.is_some_and(|v| (0..=(1_i64 << 32)).contains(&v)),
            "CosHalfAngle requires Cone and must be between 0 and 1",
        ),
        (
            "HalfWidth",
            matches!(name, ShapeName::Line)
                && width.is_some_and(|v| (0..=(64_i64 << 32)).contains(&v)),
            "HalfWidth requires Line and must be between 0 and 64",
        ),
    ] {
        if !valid && let Some(field) = reader.section.fields.get(key) {
            reader.report(field, message);
        }
    }
    let missing = match name {
        ShapeName::Cone if cosine.is_none() => Some("Cone requires CosHalfAngle"),
        ShapeName::Line if width.is_none() => Some("Line requires HalfWidth"),
        _ => None,
    };
    if let Some(message) = missing {
        let loc = &reader.section.location;
        reader
            .errors
            .push(error(&loc.source, &loc.section, loc.line, message));
    }
    match name {
        ShapeName::Cylinder => AreaShape::Cylinder,
        ShapeName::Sphere => AreaShape::Sphere,
        ShapeName::Cone => AreaShape::Cone {
            cos_half_angle: cosine.unwrap_or(0),
        },
        ShapeName::Line => AreaShape::Line {
            half_width: width.unwrap_or(0),
        },
    }
}
