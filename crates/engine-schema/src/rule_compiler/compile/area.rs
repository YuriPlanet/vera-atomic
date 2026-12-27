// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compile shape-specific parameters into a single typed area shape.

use super::super::error;
use super::super::parse::{Fixed, Index, Parse, Reader, call, list};
use super::super::typed::{AreaPriorityDef, AreaShape, AreaSort};
use crate::{TagId, TemplateId};
use std::collections::BTreeSet;

#[derive(PartialEq)]
struct Weights<T>(Vec<(T, i32)>);
impl<T: Parse + Ord + Copy> Parse for Weights<T> {
    fn parse(s: &str, index: &mut Index) -> Result<Self, String> {
        let mut result = Vec::new();
        let mut seen = BTreeSet::new();
        for item in list(s)? {
            let (name, args) = call(item)?;
            let [weight] = args.as_slice() else {
                return Err("expected Name(weight)".into());
            };
            let id = T::parse(name, index)?;
            if !seen.insert(id) {
                return Err("duplicate priority reference".into());
            }
            result.push((id, i32::parse(weight, index)?));
        }
        Ok(Self(result))
    }
}

pub(super) fn priority(reader: &mut Reader<'_>, sort: AreaSort) -> Option<AreaPriorityDef> {
    let templates = reader.optional::<Weights<TemplateId>>("PriorityTemplates");
    let tags = reader.optional::<Weights<TagId>>("PriorityTags");
    if sort != AreaSort::HighestPriority {
        for key in ["PriorityTemplates", "PriorityTags"] {
            if let Some(field) = reader.section.fields.get(key) {
                reader.report(field, "priority weights require SortMode=HighestPriority");
            }
        }
        return None;
    }
    Some(AreaPriorityDef {
        templates: templates.map_or_else(Vec::new, |x| x.0),
        tags: tags.map_or_else(Vec::new, |x| x.0),
    })
}

#[derive(PartialEq)]
enum ShapeName {
    Cylinder,
    Sphere,
    Square,
    GridSquare,
    Cone,
    Line,
}
impl Parse for ShapeName {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        match s.trim() {
            "Cylinder" => Ok(Self::Cylinder),
            "Sphere" => Ok(Self::Sphere),
            "Square" => Ok(Self::Square),
            "GridSquare" => Ok(Self::GridSquare),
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
        ShapeName::Square => AreaShape::Square,
        ShapeName::GridSquare => AreaShape::GridSquare,
        ShapeName::Cone => AreaShape::Cone {
            cos_half_angle: cosine.unwrap_or(0),
        },
        ShapeName::Line => AreaShape::Line {
            half_width: width.unwrap_or(0),
            stop_at_target: reader.optional("StopAtTarget").unwrap_or(false),
        },
    }
}
