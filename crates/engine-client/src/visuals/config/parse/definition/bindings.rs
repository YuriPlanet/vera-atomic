// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve authored infantry action and weapon presentation bindings.
use super::*;
use engine_schema::TagId;

type ActionBindings = (
    Option<TagId>,
    Vec<(u8, TagId)>,
    BTreeMap<u32, crate::visuals::FrameLayout>,
);
type WeaponBindings = (BTreeMap<u32, [i32; 3]>, BTreeSet<u32>);

pub(super) struct ActionInput<'a> {
    pub source: &'a str,
    pub section: &'a str,
    pub animation: &'a Clips,
    pub sequences: &'a BTreeMap<String, Clips>,
    pub symbols: &'a Symbols,
    pub vxl: bool,
    pub is_layer: bool,
}

pub(super) fn actions(
    fields: &mut Fields,
    input: ActionInput<'_>,
) -> Result<ActionBindings, IniError> {
    let ActionInput {
        source,
        section,
        animation,
        sequences,
        symbols,
        vxl,
        is_layer,
    } = input;
    let mut action_tags = Vec::new();
    for (index, name) in crate::visuals::config::infantry::ACTION_NAMES
        .iter()
        .enumerate()
    {
        let key = format!("ActionTag.{name}");
        if let Some((at, tag)) = fields.remove(&key) {
            if animation
                .infantry
                .as_ref()
                .and_then(|sequence| sequence.layout(index as u8))
                .is_none()
            {
                return Err(error(
                    source,
                    section,
                    at,
                    format!("{key} requires its authored action"),
                ));
            }
            let tag = symbols
                .tag(&tag)
                .ok_or_else(|| error(source, section, at, format!("unknown tag {tag}")))?;
            action_tags.push((index as u8, tag));
        }
    }
    let mut inf_death_warheads = BTreeMap::new();
    let death_keys: Vec<_> = fields
        .keys()
        .filter(|key| key.starts_with("DeathWarhead."))
        .cloned()
        .collect();
    for key in death_keys {
        let (at, sequence) = fields.remove(&key).unwrap();
        if vxl || is_layer {
            return Err(error(
                source,
                section,
                at,
                "DeathWarhead requires a primary SHP Visual",
            ));
        }
        let name = key.strip_prefix("DeathWarhead.").unwrap();
        let warhead = symbols
            .iter()
            .find(|symbol| symbol.kind == RuleKind::Warhead && symbol.name == name)
            .ok_or_else(|| error(source, section, at, format!("unknown warhead {name}")))?;
        let layout = sequences
            .get(&sequence)
            .and_then(|clip| clip.inf_death)
            .ok_or_else(|| {
                error(
                    source,
                    section,
                    at,
                    format!("Sequence {sequence} has no InfDeath layout"),
                )
            })?;
        inf_death_warheads.insert(warhead.id, layout);
    }
    let prone_tag = if let Some((at, tag)) = fields.remove("ProneTag") {
        if !action_tags.is_empty()
            || is_layer
            || animation
                .infantry
                .as_ref()
                .is_none_or(|seq| [2, 5, 6, 7, 8].iter().any(|&i| seq.layout(i).is_none()))
        {
            return Err(error(
                source,
                section,
                at,
                "ProneTag requires primary Prone, Down, Crawl, Up and FireProne actions without ActionTag",
            ));
        }
        Some(
            symbols
                .tag(&tag)
                .ok_or_else(|| error(source, section, at, format!("unknown tag {tag}")))?,
        )
    } else {
        None
    };
    Ok((prone_tag, action_tags, inf_death_warheads))
}

pub(super) fn weapons(
    fields: &mut Fields,
    source: &str,
    section: &str,
    rules: &Rules,
    symbols: &Symbols,
    index: usize,
) -> Result<WeaponBindings, IniError> {
    let mut fire_flh = BTreeMap::new();
    let mut fire_beam = BTreeSet::new();
    let keys: Vec<_> = fields
        .keys()
        .filter(|key| key.starts_with("FireFLH.") || key.starts_with("FireBeam."))
        .cloned()
        .collect();
    for key in keys {
        let (at, value) = fields.remove(&key).unwrap();
        let (is_beam, ability_name) = if let Some(name) = key.strip_prefix("FireBeam.") {
            (true, name)
        } else {
            (false, key.strip_prefix("FireFLH.").unwrap())
        };
        let ability = symbols
            .iter()
            .find(|symbol| symbol.kind == RuleKind::Ability && symbol.name == ability_name)
            .ok_or_else(|| {
                error(
                    source,
                    section,
                    at,
                    format!("unknown ability {ability_name}"),
                )
            })?;
        if !rules.templates()[index]
            .abilities
            .iter()
            .any(|weapon| weapon.0 == ability.id)
        {
            return Err(error(
                source,
                section,
                at,
                format!("ability {ability_name} is not mounted"),
            ));
        }
        if is_beam {
            match value.as_str() {
                "yes" => {
                    fire_beam.insert(ability.id);
                }
                "no" => {}
                _ => {
                    return Err(error(source, section, at, "FireBeam must be yes or no"));
                }
            }
        } else {
            fire_flh.insert(ability.id, array(source, section, at, &key, &value)?);
        }
    }
    Ok((fire_flh, fire_beam))
}
