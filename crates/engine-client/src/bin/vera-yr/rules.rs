// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Pack, Result,
    ini::{Doc, Field, Report},
    templates::{Index, Object, named, registry},
};
use std::collections::BTreeMap;

fn value_matches_image(obj: &Object, value: &str) -> bool {
    value.eq_ignore_ascii_case(&obj.image) || value.eq_ignore_ascii_case(&obj.id)
}

fn frames(cost: u32, multiplier: &str) -> Result<u32> {
    // 15 ticks/s * 60 s/min * 0.7 min per 1000 credits. Truncate only once.
    let (whole, part) = multiplier.split_once('.').unwrap_or((multiplier, ""));
    if part.len() > 9
        || !part
            .bytes()
            .chain(whole.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return Err("invalid BuildTimeMultiplier".into());
    }
    let scale = 10u128.pow(part.len() as u32);
    let n = format!("{whole}{part}").parse::<u64>()?;
    if n == 0 {
        return Err("BuildTimeMultiplier must be positive".into());
    }
    // Convert YR's 54 equal progress intervals into an ordinary Atomic duration.
    let nominal = u128::from(cost) * 63 * u128::from(n) / (100 * scale);
    let interval = (nominal / 54).clamp(1, 255);
    Ok((54 * interval) as u32)
}

fn fraction(n: u32, denominator: u32) -> String {
    let whole = n / denominator;
    let part = (u64::from(n % denominator) * 100_000_000) / u64::from(denominator);
    if part == 0 {
        whole.to_string()
    } else {
        format!("{whole}.{part:08}")
            .trim_end_matches('0')
            .to_owned()
    }
}

fn raise(rules: &mut Doc, name: &str, key: &str, n: u32) -> Result<()> {
    let s = rules.edit(name)?;
    if s.require(key)?.parse::<u32>()? < n {
        s.set(key, n)
    }
    Ok(())
}
fn building_value(
    rules: &mut Doc,
    id: &str,
    suffix: &str,
    value: u32,
    counter: &str,
) -> Result<String> {
    let name = format!("Entity:{id}");
    let section = rules.section(&name)?;
    let mapping = format!("Map.{suffix}");
    let (key, preset) = rules
        .sections
        .iter()
        .filter(|s| s.name.starts_with("PresetCompat:") && s.get("HostKinds") == Some("Entity"))
        .find_map(|s| {
            let key = s.get(&mapping)?;
            section.get(key)?;
            Some((key.to_owned(), format!("Preset:{}", s.get("Preset")?)))
        })
        .ok_or_else(|| format!("{id} does not accept {suffix}"))?;
    rules.edit(&name)?.set(&key, value);
    if value == 0 && suffix != "Refund" {
        rules.edit(&preset)?.set(&format!("Min.{suffix}"), 0);
    }
    raise(rules, &format!("Counter:{counter}"), "Max", value)?;
    raise(rules, &preset, &format!("Max.{suffix}"), value)?;
    Ok(format!("[{name}] {key}, {counter}"))
}

impl Pack {
    pub fn rules_diff(
        &mut self,
        index: &Index,
        fields: &[Field],
        report: &mut Report,
    ) -> Result<()> {
        let mut multipliers = BTreeMap::new();
        let mut targets = BTreeMap::new();
        for f in fields.iter().filter(|f| !registry(f)) {
            let Some(obj) = index.resolve(&f.section) else {
                report.warn(f, "unsupported or skipped object");
                continue;
            };
            let key = f.key.to_ascii_uppercase();
            if let Some(line) = targets.insert((&obj.id, key.clone()), f.line) {
                report.record(f, "override", format!("{}:{line}", f.file));
            }
            let mapped = self
                .rule(index, obj, f, &key, &mut multipliers)
                .map_err(|e| format!("{}: {e}", f.at()))?;
            if let Some(target) = mapped {
                if key == "IMAGE"
                    && obj.kind == "BuildingTypes"
                    && !value_matches_image(obj, &f.value)
                {
                    report.record(
                        f,
                        "approximate",
                        format!("{target}, separate building layers keep their images"),
                    )
                } else {
                    report.record(f, "mapped", target)
                }
            } else {
                report.warn(f, "unsupported key or object type")
            }
        }
        Ok(())
    }
    fn rule(
        &mut self,
        index: &Index,
        obj: &Object,
        f: &Field,
        key: &str,
        multipliers: &mut BTreeMap<String, String>,
    ) -> Result<Option<String>> {
        let id = &obj.id;
        let value = f.value.as_str();
        let entity = format!("Entity:{id}");
        let building = obj.kind == "BuildingTypes";
        let target = match key {
            "STRENGTH" | "SIGHT" | "ARMOR" => {
                let wall = self
                    .rules
                    .section(&entity)?
                    .get("BarrierSegment.Refund")
                    .is_some();
                let (field, native) = match key {
                    "STRENGTH" => (
                        if wall {
                            "BarrierSegment.Strength"
                        } else {
                            "Vitality.MaxHP"
                        },
                        value.parse::<std::num::NonZeroU32>()?.to_string(),
                    ),
                    "SIGHT" => ("Vision.Radius", value.parse::<u32>()?.to_string()),
                    _ => (
                        if wall {
                            "BarrierSegment.Armor"
                        } else {
                            "Vitality.Armor"
                        },
                        named(&self.rules, "Armor", value)
                            .ok_or("unknown Armor")?
                            .to_owned(),
                    ),
                };
                for form in obj.forms() {
                    self.rules
                        .edit(&format!("Entity:{form}"))?
                        .set(field, &native)
                }
                format!("[{entity}] {field}")
            }
            "SPEED" | "ROT" if !building => {
                let old = self
                    .rules
                    .section(&entity)?
                    .require("Locomotor")?
                    .to_owned();
                let name = format!("{id}_Movement");
                let section = format!("Locomotor:{name}");
                if old != name {
                    let base = self.rules.section(&format!("Locomotor:{old}"))?.clone();
                    self.rules.insert(&section, base)?;
                    self.rules.edit(&entity)?.set("Locomotor", &name);
                }
                let loco = self.rules.edit(&section)?;
                let ground = loco.get("GroundTravel.Speed").is_some();
                let n = value.parse::<u32>()?;
                if key == "ROT" && obj.kind == "AircraftTypes" && n > 256 {
                    return Err("invalid flight ROT".into());
                }
                let (field, text) = if ground && key == "SPEED" {
                    ("GroundTravel.Speed".to_owned(), n.to_string())
                } else if ground {
                    let text = if obj.kind == "AircraftTypes" {
                        fraction(n, 256)
                    } else {
                        n.to_string()
                    };
                    ("GroundTravel.TurnRate".to_owned(), text)
                } else if key == "ROT" {
                    ("TurnSpeed".to_owned(), fraction(n, 256))
                } else {
                    ("SpeedPerTick".to_owned(), fraction(n, 64))
                };
                loco.set(&field, &text);
                format!("[{section}] {field}")
            }
            "COST" | "BUILDTIMEMULTIPLIER" if obj.production.is_some() => {
                let production = obj.production.as_ref().unwrap();
                let producer = format!("Ability:{}", production.action);
                let skill = self.rules.edit(&producer)?;
                if key == "COST" {
                    skill.set(&production.cost, value.parse::<std::num::NonZeroU32>()?);
                } else {
                    multipliers.insert(id.clone(), value.into());
                }
                let multiplier = multipliers
                    .get(id)
                    .map(String::as_str)
                    .or_else(|| index.lookup("BuildMultipliers", &obj.template))
                    .unwrap_or("1");
                let cost = skill.require(&production.cost)?.parse::<u32>()?;
                skill.set(&production.frames, frames(cost, multiplier)?);
                let mut result = format!("[{producer}] {}, {}", production.cost, production.frames);
                if building && key == "COST" {
                    let refund = building_value(
                        &mut self.rules,
                        id,
                        "Refund",
                        cost / 2,
                        "Structure_BuildingPrice",
                    )?;
                    result.push_str(&format!(", {refund}"));
                }
                result
            }
            "POWER" if building => {
                let signed = value.parse::<i32>()?;
                let (suffix, counter, total) = if signed > 0
                    || (signed == 0
                        && self
                            .rules
                            .section(&entity)?
                            .get("PowerGenerator.Supply")
                            .is_some())
                {
                    ("Supply", "Power_Output", "Power_Supply")
                } else {
                    ("Demand", "Power_Consumption", "Power_Demand")
                };
                let n = signed.unsigned_abs();

                let result = building_value(&mut self.rules, id, suffix, n, counter)?;
                raise(
                    &mut self.rules,
                    &format!("Counter:{total}"),
                    "Max",
                    n.checked_mul(u32::try_from(engine_sim::MAX_ENTITIES)?)
                        .ok_or("aggregate Power overflow")?,
                )?;
                result
            }
            "OWNER" | "REQUIREDHOUSES" | "FORBIDDENHOUSES" if obj.kind == "AircraftTypes" => {
                // Only accept declarations whose country set matches the host policy. Never
                // flatten an unsupported country restriction into a whole-side grant.
                let countries = |raw: &str| {
                    raw.split(',')
                        .map(|x| x.trim().to_ascii_uppercase())
                        .collect::<std::collections::BTreeSet<_>>()
                };
                if index
                    .lookup("AircraftRestrictions", &format!("{id}.{key}"))
                    .is_none_or(|expected| countries(expected) != countries(value))
                {
                    return Err("unsupported aircraft country restriction".into());
                }
                let producer = &obj
                    .production
                    .as_ref()
                    .ok_or("missing service producer")?
                    .action;
                format!(
                    "[Ability:{producer}] StartCondition and [UiButton:{producer}] VisibleCondition"
                )
            }
            "OWNER" if obj.cloneable => {
                index.owners(self, obj, value)?;
                format!(
                    "{} factories, UiButton:{}",
                    obj.kind,
                    obj.production.as_ref().unwrap().action
                )
            }
            "NAME" | "UINAME" if obj.production.is_some() => {
                let section = obj.button().unwrap();
                let field = if key == "NAME" { "Label" } else { "LabelKey" };
                self.sidebar.edit(&section)?.set(field, value);
                format!("[{section}] {field}")
            }
            "VOICESELECT" | "VOICEMOVE" if !building => {
                let sound = named(&self.audio, "Sound", value)
                    .ok_or("unknown Sound")?
                    .to_owned();
                let event = if key == "VOICESELECT" {
                    "Select"
                } else {
                    "Move"
                };
                for form in obj.forms() {
                    self.audio
                        .ensure(&format!("Event:{event}:{form}"))?
                        .set("Sound", &sound);
                }
                format!("[Event:{event}:{id}] Sound")
            }
            "IMAGE" => {
                if !value_matches_image(obj, value) {
                    self.image(obj, value)?;
                }
                format!("[Visual:{id}] Image")
            }
            _ => return Ok(None),
        };
        Ok(Some(target))
    }
}
