// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Selected native building fields, resolved from caller-owned archive sources.
use super::{ArchiveSource, MapError, Sections, err, native, need};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StructureTypeMetadata {
    pub type_id: String,
    pub image: String,
    pub foundation: (u16, u16),
    pub produce_cash_startup: i64,
    pub produce_cash_amount: i64,
    pub produce_cash_delay: i64,
    /// Diagnostic origins in startup, amount, delay order.
    pub cash_sources: [String; 3],
}

pub(super) fn load(
    source: &impl ArchiveSource,
    rules: &Sections,
    map: &Sections,
    map_name: &str,
    selected: &[String],
) -> Result<Vec<StructureTypeMetadata>, MapError> {
    if selected.is_empty() {
        return Ok(Vec::new());
    }
    let art = native::ini(&need(source, "artmd.ini", 16 * 1024 * 1024)?, "artmd.ini")?;
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    for name in selected {
        let key = name.to_ascii_lowercase();
        if !seen.insert(key.clone()) {
            continue;
        }
        if !rules.contains_key(&key) && !map.contains_key(&key) {
            return Err(err(
                map_name,
                name,
                "selected native structure type is missing",
            ));
        }
        let effective = |field: &str| {
            native::value(map, &key, field).or_else(|| native::value(rules, &key, field))
        };
        let image = effective("image").unwrap_or(name).to_owned();
        let image_key = image.to_ascii_lowercase();
        let foundation = native::value(&art, &image_key, "foundation")
            .ok_or_else(|| err("artmd.ini", &image, "missing Foundation"))?;
        let (width, height) = foundation
            .split_once('x')
            .or_else(|| foundation.split_once('X'))
            .ok_or_else(|| err("artmd.ini", &image, "invalid Foundation"))?;
        let size = |value: &str| {
            value
                .trim()
                .parse::<u16>()
                .ok()
                .filter(|&v| v > 0 && v <= 64)
        };
        let foundation = (
            size(width).ok_or_else(|| err("artmd.ini", &image, "invalid Foundation width"))?,
            size(height).ok_or_else(|| err("artmd.ini", &image, "invalid Foundation height"))?,
        );
        let number = |field: &str| {
            effective(field)
                .ok_or_else(|| err(map_name, name, format!("missing {field}")))?
                .parse::<i64>()
                .map_err(|_| err(map_name, name, format!("invalid {field}")))
        };
        let origin = |field: &str| {
            if native::value(map, &key, field).is_some() {
                map_name.to_owned()
            } else {
                "rulesmd.ini".to_owned()
            }
        };
        result.push(StructureTypeMetadata {
            type_id: name.clone(),
            image,
            foundation,
            produce_cash_startup: number("producecashstartup")?,
            produce_cash_amount: number("producecashamount")?,
            produce_cash_delay: number("producecashdelay")?,
            cash_sources: [
                origin("producecashstartup"),
                origin("producecashamount"),
                origin("producecashdelay"),
            ],
        });
    }
    Ok(result)
}
