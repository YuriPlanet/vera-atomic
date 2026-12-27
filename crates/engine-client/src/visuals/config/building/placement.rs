// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Trigger sources for one-shot building layers.
use super::{Fields, IniError, Symbols, TagId, diagnostic};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Placement {
    Blueprint,
    Producer,
    Delivery,
    Notice(TagId),
}

pub(super) fn parse(
    fields: &mut Fields,
    source: &str,
    section: &str,
    symbols: &Symbols,
) -> Result<Option<Placement>, IniError> {
    let Some((at, value)) = fields.remove("When.Event") else {
        return Ok(None);
    };
    Ok(Some(match value.as_str() {
        "BlueprintPlaced" => Placement::Blueprint,
        "ProductPlaced" => Placement::Producer,
        "UnitProduced" => Placement::Delivery,
        _ => {
            let tag = value
                .strip_prefix("Notice(")
                .and_then(|s| s.strip_suffix(')'))
                .and_then(|name| symbols.tag(name.trim()))
                .ok_or_else(|| diagnostic(
                    source,
                    section,
                    at,
                    "When.Event requires BlueprintPlaced, ProductPlaced, UnitProduced or Notice(known tag)",
                ))?;
            Placement::Notice(tag)
        }
    }))
}
