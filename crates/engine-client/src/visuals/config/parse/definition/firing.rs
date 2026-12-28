// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve attack clips against the actual mounted operation, including elite variants.
use super::*;
use crate::visuals::config::infantry::FiringAction;

pub(super) fn bindings(
    fields: &mut Fields,
    source: &str,
    section: &str,
    rules: &Rules,
    symbols: &Symbols,
    index: usize,
    animation: &Clips,
) -> Result<Vec<FiringAction>, IniError> {
    let mut actions = Vec::<FiringAction>::new();
    for key in ["SecondaryAction", "ChargeAction"] {
        let Some((at, names)) = fields.remove(key) else {
            continue;
        };
        let sequence = animation.infantry.as_deref().ok_or_else(|| {
            error(
                source,
                section,
                at,
                format!("{key} requires an infantry sequence"),
            )
        })?;
        let mut seen = BTreeSet::new();
        for name in names.split(',').map(str::trim) {
            let id = symbols
                .ability(name)
                .filter(|id| rules.templates()[index].abilities.contains(id) && seen.insert(id.0))
                .ok_or_else(|| {
                    error(
                        source,
                        section,
                        at,
                        format!("{key} requires a unique mounted ability {name}"),
                    )
                })?;
            let entry = if let Some(entry) = actions.iter_mut().find(|a| a.ability == id) {
                entry
            } else {
                actions.push(FiringAction {
                    ability: id,
                    lead: 0,
                    conditional: rules.abilities[id.0 as usize]
                        .activation
                        .charge_condition
                        .is_some(),
                    secondary: false,
                });
                actions.last_mut().expect("inserted action")
            };
            if key == "SecondaryAction" {
                if sequence.layout(40).is_none() {
                    return Err(error(
                        source,
                        section,
                        at,
                        "SecondaryAction requires Action.SecondaryFire",
                    ));
                }
                entry.secondary = true;
            } else {
                let ticks = rules.abilities[id.0 as usize]
                    .charge_time
                    .and_then(|n| u64::try_from(n).ok())
                    .unwrap_or_default();
                // A strike at the end of a strip consumes its last visible frame.
                let action = sequence.firing_action(true, false, entry.secondary, false);
                if ticks == 0 || sequence.layout(action).is_none_or(|l| ticks > l.duration()) {
                    return Err(error(
                        source,
                        section,
                        at,
                        format!(
                            "ChargeAction {name} requires positive ChargeTime within its firing strip"
                        ),
                    ));
                }
                entry.lead = ticks;
            }
        }
    }
    Ok(actions)
}
