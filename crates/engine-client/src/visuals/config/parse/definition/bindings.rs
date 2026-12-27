// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve authored infantry action and weapon presentation bindings.
use super::*;
use engine_schema::TagId;

type ActionBindings = (
    Option<TagId>,
    Vec<(u8, TagId)>,
    Vec<(u8, TagId)>,
    BTreeMap<u32, crate::visuals::FrameLayout>,
);
use crate::visuals::config::beam::FireMount;
type WeaponBindings = (BTreeMap<u32, FireMount>, BTreeSet<u32>, BTreeSet<u32>);

fn mount_offset(
    fields: &mut Fields,
    source: &str,
    section: &str,
    key: &str,
) -> Result<[i32; 2], IniError> {
    let Some((at, text)) = fields.remove(key) else {
        return Ok([0; 2]);
    };
    let xy = array::<2>(source, section, at, key, &text)?;
    if xy.iter().any(|n| n.unsigned_abs() > 16384) {
        return Err(error(source, section, at, format!("{key} out of range")));
    }
    Ok(xy)
}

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
    let mut notice_actions = Vec::new();
    for (index, name) in crate::visuals::config::infantry::ACTION_NAMES
        .iter()
        .enumerate()
    {
        for prefix in ["ActionTag", "ActionNotice"] {
            let key = format!("{prefix}.{name}");
            let Some((at, tag)) = fields.remove(&key) else {
                continue;
            };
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
            if prefix == "ActionNotice" {
                if is_layer || notice_actions.iter().any(|&(_, value)| value == tag) {
                    return Err(error(
                        source,
                        section,
                        at,
                        "ActionNotice requires one action per tag on the primary Visual",
                    ));
                }
                notice_actions.push((index as u8, tag));
            } else {
                action_tags.push((index as u8, tag));
            }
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
    Ok((prone_tag, action_tags, notice_actions, inf_death_warheads))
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
    let mirror_at = fields.get("FireMirrorBurst").map(|(line, _)| *line);
    let mirror = effects::flag(fields, source, section, "FireMirrorBurst")?;
    let [x, y] = mount_offset(fields, source, section, "FireOrigin")?;
    let mut fire_beam = BTreeSet::new();
    let mut assist_fire = BTreeSet::new();
    let keys: Vec<_> = fields
        .keys()
        .filter(|key| {
            key.starts_with("AssistAction.")
                || key.starts_with("FireFLH.")
                || key.starts_with("FireBeam.")
        })
        .cloned()
        .collect();
    for key in keys {
        let (at, value) = fields.remove(&key).unwrap();
        let (operation, ability_name) = key.split_once('.').expect("binding key");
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
        if operation == "AssistAction" {
            if value != "Fire" {
                return Err(error(source, section, at, "AssistAction requires Fire"));
            }
            assist_fire.insert(ability.id);
        } else if operation == "FireBeam" {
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
            let flh = array(source, section, at, &key, &value)?;
            let key = format!("FirePixelOffset.{ability_name}");
            let [u, v] = mount_offset(fields, source, section, &key)?;
            // Inverse isometric projection, expressed once in the mount's world axes.
            let origin = [x + (u + 2 * v) * 256 / 60, y + (2 * v - u) * 256 / 60];
            let aim = match fields.remove(&format!("FireFacing.{ability_name}")) {
                None => false,
                Some((_, v)) if v == "Aim" => true,
                Some((line, _)) => {
                    return Err(error(source, section, line, "FireFacing requires Aim"));
                }
            };
            let mirror_burst =
                mirror && rules.abilities[ability.id as usize].burst > 1 && flh[1] != 0;
            fire_flh.insert(
                ability.id,
                FireMount {
                    origin,
                    flh,
                    aim,
                    mirror_burst,
                },
            );
        }
    }
    if let Some(at) = mirror_at
        && mirror
        && !fire_flh.values().any(|m| m.mirror_burst)
    {
        return Err(error(
            source,
            section,
            at,
            "FireMirrorBurst requires a burst weapon with lateral FireFLH",
        ));
    }
    Ok((fire_flh, fire_beam, assist_fire))
}

pub(super) fn ports(
    fields: &mut Fields,
    source: &str,
    section: &str,
    template: &engine_schema::EntityDef,
) -> Result<Vec<[i32; 2]>, IniError> {
    let Some((line, text)) = fields.remove("FirePorts") else {
        return Ok(Vec::new());
    };
    if template.fire_from_host.is_none()
        || text.split('|').count() != usize::from(template.container_capacity.unwrap_or_default())
    {
        return Err(error(
            source,
            section,
            line,
            "FirePorts requires one offset per firing seat",
        ));
    }
    text.split('|')
        .map(|v| {
            let xy = array::<2>(source, section, line, "FirePorts", v)?;
            if xy.iter().any(|n| n.unsigned_abs() > 16384) {
                return Err(error(
                    source,
                    section,
                    line,
                    "FirePorts offset out of bounds",
                ));
            }
            Ok(xy)
        })
        .collect()
}

pub(super) fn seat(
    rules: &Rules,
    symbols: &Symbols,
    fields: &mut Fields,
    source: &str,
    section: &str,
    template: &engine_schema::EntityDef,
    is_layer: bool,
) -> Result<Option<crate::visuals::config::VisibleSeat>, IniError> {
    fields
        .remove("VisibleSeat")
        .map(|(line, value)| {
            let offset = array::<4>(source, section, line, "VisibleSeat", &value)?;
            if is_layer
                || template.container_capacity != Some(1)
                || offset[..3].iter().any(|x| x.unsigned_abs() > 4096)
                || offset[3].unsigned_abs() > 256
            {
                return Err(error(
                    source,
                    section,
                    line,
                    "VisibleSeat needs one seat, local XYZ leptons and depth bias",
                ));
            }
            let facing = fields
                .remove("VisibleSeat.Facing")
                .map(|(at, raw)| {
                    raw.parse::<u16>().map_err(|_| {
                        error(source, section, at, "VisibleSeat.Facing must be 0..65535")
                    })
                })
                .transpose()?;
            let entry_status = fields
                .remove("VisibleSeat.EntryStatus")
                .map(|(at, raw)| {
                    symbols
                        .iter()
                        .find(|item| item.kind == RuleKind::Status && item.name == raw)
                        .map(|item| engine_schema::StatusId(item.id))
                        .filter(|id| rules.statuses[id.0 as usize].duration.is_some())
                        .ok_or_else(|| {
                            error(
                                source,
                                section,
                                at,
                                "VisibleSeat.EntryStatus requires a finite status",
                            )
                        })
                })
                .transpose()?;
            let exit_ticks = fields
                .remove("VisibleSeat.ExitTicks")
                .map(|(at, raw)| {
                    raw.parse::<std::num::NonZeroU16>()
                        .map(|n| n.get())
                        .map_err(|_| {
                            error(
                                source,
                                section,
                                at,
                                "VisibleSeat.ExitTicks must be 1..65535",
                            )
                        })
                })
                .transpose()?
                .unwrap_or(0);
            Ok(crate::visuals::config::VisibleSeat {
                offset,
                facing,
                entry_status,
                exit_ticks,
            })
        })
        .transpose()
}
