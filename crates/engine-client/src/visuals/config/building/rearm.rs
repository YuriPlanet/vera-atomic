// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! An observed shot can select a layer by the remaining fraction of its cooldown.
use super::{Fields, IniError, Rules, Symbols, diagnostic};
use engine_schema::AbilityId;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stage {
    abilities: Vec<AbilityId>,
    index: u8,
    count: u8,
}

#[cfg(feature = "window")]
impl Stage {
    pub(crate) fn watches(&self, id: AbilityId) -> bool {
        self.abilities.binary_search(&id).is_ok()
    }

    pub(crate) fn matches(&self, id: AbilityId, remaining: u64, duration: u64) -> bool {
        if duration == 0 || remaining > duration || !self.watches(id) {
            return false;
        }
        let count = u128::from(self.count);
        let fraction = u128::from(remaining) * count / u128::from(duration);
        fraction.min(count - 1) == u128::from(self.index)
    }
}

pub(super) fn read(
    fields: &mut Fields,
    source: &str,
    section: &str,
    symbols: &Symbols,
    rules: &Rules,
) -> Result<Option<Stage>, IniError> {
    let Some((at, value)) = fields.remove("When.RearmStage") else {
        return Ok(None);
    };
    let invalid = || {
        diagnostic(
            source,
            section,
            at,
            "When.RearmStage requires distinct firing abilities with cooldown, index, count (0 <= index < count, 2..=255 stages)",
        )
    };
    let mut fields = value.split(',').map(str::trim);
    let mut abilities = fields
        .next()
        .ok_or_else(invalid)?
        .split('|')
        .map(|name| {
            let id = symbols.ability(name.trim()).ok_or_else(invalid)?;
            let def = &rules.abilities[id.0 as usize];
            if def.search_area.is_none() || def.cooldown.frames() <= 0 {
                return Err(invalid());
            }
            Ok(id)
        })
        .collect::<Result<Vec<_>, _>>()?;
    abilities.sort_unstable();
    let index = fields
        .next()
        .and_then(|s| s.parse::<u8>().ok())
        .ok_or_else(invalid)?;
    let count = fields
        .next()
        .and_then(|s| s.parse::<u8>().ok())
        .ok_or_else(invalid)?;
    if count < 2
        || index >= count
        || fields.next().is_some()
        || abilities.windows(2).any(|pair| pair[0] == pair[1])
    {
        return Err(invalid());
    }
    Ok(Some(Stage {
        abilities,
        index,
        count,
    }))
}
