// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{values::*, widgets::Location};
use crate::{
    ini::{Fields, IniError},
    ui_canvas::*,
};
use engine_schema::{RuleKind, Symbols, UiButtonId};
use std::{collections::BTreeMap, num::NonZeroU8};

pub(super) fn parse(
    fields: &mut Fields,
    images: &BTreeMap<String, ImageSpec>,
    symbols: &Symbols,
    loc: Location<'_>,
    grid: &SlotGrid,
) -> Result<Option<Box<ButtonRail>>, IniError> {
    let Location {
        source,
        section,
        line: at,
    } = loc;
    let Some((line, raw)) = field(fields, "Rail.Rows") else {
        return Ok(None);
    };
    let rows = raw
        .parse::<u16>()
        .ok()
        .filter(|n| (1..=256).contains(n))
        .ok_or_else(|| fail(source, section, line, "Rail.Rows must be 1..256"))?;
    let min_significance = integer(fields, source, section, "Rail.MinSignificance", 1u8)?;
    let pyramid = boolean(fields, source, section, "Rail.Pyramid", true)?;
    let toggle = field(fields, "Rail.ToggleSize")
        .map(|(n, raw)| tuple(&raw, source, section, n, "Rail.ToggleSize"))
        .transpose()?
        .unwrap_or([24u32, 18]);
    if matches!(grid.panel, PanelRef::Active)
        || grid.columns != 1
        || grid.row_chrome.is_some()
        || grid.origin[0] < 0
        || grid.origin[1] != 0
        || grid.pitch[0] < grid.cell_size[0] + grid.origin[0] as u32
        || grid.pitch[1] < grid.cell_size[1]
        || toggle.contains(&0)
        || toggle[0] > grid.pitch[0]
        || toggle[1] > 4096
    {
        return Err(fail(
            source,
            section,
            line,
            "rail requires a named single grid, non-overlapping pitch and a valid toggle",
        ));
    }
    let mut sides = BTreeMap::<String, Vec<u32>>::new();
    let take = |fields: &mut Fields, prefix: &str| {
        let keys = fields
            .keys()
            .filter(|name| name.starts_with(prefix))
            .cloned()
            .collect::<Vec<_>>();
        keys.into_iter()
            .map(|key| {
                let (line, raw) = fields.remove(&key).unwrap();
                (key[prefix.len()..].to_owned(), line, raw)
            })
            .collect::<Vec<_>>()
    };
    for (key, line, raw) in take(fields, "Rail.Sides.") {
        let bad = || fail(source, section, line, "invalid rail side group");
        let mut group = Vec::new();
        for item in raw.split(',') {
            let id = item.trim().parse::<u32>().map_err(|_| bad())?;
            if key.is_empty() || key == "*" || group.len() >= 256 || group.contains(&id) {
                return Err(bad());
            }
            group.push(id);
        }
        sides.insert(key, group);
    }
    let lookup = |name: &str, line| {
        sides.get(name).cloned().ok_or_else(|| {
            fail(
                source,
                section,
                line,
                format!("unknown rail side group {name}"),
            )
        })
    };
    let mut entries = BTreeMap::new();
    for (name, line, raw) in take(fields, "Rail.Button.") {
        let button = UiButtonId(reference(
            symbols,
            RuleKind::UiButton,
            &name,
            source,
            section,
            line,
        )?);
        let parts = raw.split(',').map(str::trim).collect::<Vec<_>>();
        let bad = || {
            fail(
                source,
                section,
                line,
                "Rail.Button needs significance, reset clock (or -), optional required and priority groups",
            )
        };
        if !(2..=4).contains(&parts.len()) {
            return Err(bad());
        }
        let significance = parts[0].parse().map_err(|_| bad())?;
        let timer = if parts[1] == "-" {
            None
        } else {
            Some(parts[1].parse::<NonZeroU8>().map_err(|_| bad())?)
        };
        let required = match parts.get(2) {
            Some(&"*") | None => Vec::new(),
            Some(name) => lookup(name, line)?,
        };
        let priority = match parts.get(3) {
            None => Vec::new(),
            Some(name) => lookup(name, line)?,
        };
        if !required.is_empty() && priority.iter().any(|side| !required.contains(side)) {
            return Err(bad());
        }
        entries.insert(
            button,
            RailEntry {
                significance,
                timer,
                required,
                priority,
            },
        );
    }
    if entries.is_empty() || entries.len() > usize::from(grid.max_slots) {
        return Err(fail(
            source,
            section,
            at,
            "rail requires 1..MaxSlots public buttons",
        ));
    }
    let mut skins = Vec::new();
    for (name, line, raw) in take(fields, "Rail.Skin.") {
        let allowed = lookup(&name, line)?;
        if skins
            .iter()
            .any(|skin: &RailSkin| skin.sides.iter().any(|x| allowed.contains(x)))
        {
            return Err(fail(source, section, line, "overlapping rail skins"));
        }
        let art =
            raw.split(',')
                .map(|key| {
                    images.get(key.trim()).cloned().ok_or_else(|| {
                        fail(source, section, line, format!("unknown UiImage {key}"))
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
        let [on, off, top, center, bottom, clock] = art.try_into().map_err(|_| {
            fail(
                source,
                section,
                line,
                "Rail.Skin needs on, off, top, center, bottom, clock",
            )
        })?;
        skins.push(RailSkin {
            sides: allowed,
            on,
            off,
            top,
            center,
            bottom,
            clock,
        });
    }
    Ok(Some(Box::new(ButtonRail {
        rows,
        pyramid,
        min_significance,
        toggle,
        entries,
        skins,
    })))
}
