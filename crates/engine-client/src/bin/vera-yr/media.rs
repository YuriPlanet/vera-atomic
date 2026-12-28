// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Pack, Result,
    ini::{Field, Report},
    templates::{Index, Object, identifier, named, stem},
};
use std::collections::{BTreeMap, BTreeSet};

fn boolean(s: &str) -> Result<bool> {
    match s.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Ok(true),
        "0" | "false" | "no" | "off" => Ok(false),
        _ => Err(format!("invalid boolean {s}").into()),
    }
}

impl Pack {
    pub fn sounds(&mut self, fields: &[Field], report: &mut Report) -> Result<()> {
        let mut registered = BTreeSet::new();
        let is_list = |f: &Field| f.section.eq_ignore_ascii_case("SoundList");
        for f in fields.iter().filter(|f| is_list(f)) {
            if f.key != "+" && f.key.parse::<u32>().is_err() {
                report.warn(f, "expected index or +");
                continue;
            }
            let id = &f.value;
            identifier(id)?;
            if !registered.insert(id.to_ascii_uppercase()) {
                return Err(format!("{}: duplicate sound", f.at()).into());
            }
            if named(&self.audio, "Sound", id).is_none() {
                if !fields.iter().any(|row| {
                    row.section.eq_ignore_ascii_case(id) && row.key.eq_ignore_ascii_case("Sounds")
                }) {
                    report.warn(f, "missing Sounds, skipped registration");
                    continue;
                }
                self.audio
                    .insert(&format!("Sound:{id}"), Default::default())?
                    .set("Duration", 60);
            }
            report.record(f, "mapped", format!("Sound:{id}"));
        }
        for f in fields.iter().filter(|f| !is_list(f)) {
            let Some(id) = named(&self.audio, "Sound", &f.section) else {
                report.warn(f, "unknown sound");
                continue;
            };
            let name = format!("Sound:{id}");
            let sound = self.audio.edit(&name)?;
            let value = &f.value;
            let (k, v) = match f.key.to_ascii_lowercase().as_str() {
                "sounds" => {
                    sound.fields.retain(|(k, _)| k != "Asset");
                    ("Sounds", value.clone())
                }
                "control" => ("Control", value.to_ascii_lowercase()),
                "priority" => (
                    "Priority",
                    ["Lowest", "Low", "Normal", "High", "Critical"]
                        .into_iter()
                        .find(|s| s.eq_ignore_ascii_case(value))
                        .ok_or_else(|| format!("{}: invalid Priority", f.at()))?
                        .to_owned(),
                ),
                "limit" => ("Limit", value.clone()),
                _ => {
                    report.warn(f, "unsupported sound field");
                    continue;
                }
            };
            sound.set(k, v);
            report.record(f, "mapped", format!("[{name}] {k}"));
        }
        Ok(())
    }
    fn visual(&self, id: &str) -> String {
        let name = format!("Visual:{id}");
        if self.visuals.find(&name).is_some() {
            name
        } else {
            format!("OptionalVisual:{id}")
        }
    }
    pub fn image(&mut self, obj: &Object, value: &str) -> Result<()> {
        let base = stem(value);
        identifier(base)?;
        for id in obj.forms() {
            let name = self.visual(id);
            let section = self.visuals.edit(&name)?;
            let ext = section
                .require("Image")?
                .rsplit_once('.')
                .ok_or("missing image extension")?
                .1
                .to_owned();
            if value.contains('.') && !value.eq_ignore_ascii_case(&format!("{base}.{ext}")) {
                return Err("incorrect image extension".into());
            }
            if section
                .require("Image")?
                .eq_ignore_ascii_case(&format!("{base}.{ext}"))
            {
                continue;
            }
            let prior = section.require("Image")?.to_owned();
            let image = format!("{base}.{ext}");
            section.set("Image", &image);
            if section.get("HVA").is_some() {
                section.set("HVA", format!("{base}.hva"))
            }
            for layer in &mut self.visuals.sections {
                if layer.name.starts_with(&format!("Layer:{id}:"))
                    && layer.get("Image") == Some(&prior)
                {
                    layer.set("Image", &image)
                }
            }
        }
        Ok(())
    }
    pub fn art(&mut self, index: &Index, fields: &[Field], report: &mut Report) -> Result<()> {
        let mut sequences = BTreeMap::new();
        for f in fields
            .iter()
            .filter(|f| f.key.eq_ignore_ascii_case("Sequence"))
        {
            let ids = self.art_objects(index, &f.section);
            for obj in ids.into_iter().filter(|o| o.kind == "InfantryTypes") {
                let alias = &f.value;
                let referenced = fields
                    .iter()
                    .any(|row| row.section.eq_ignore_ascii_case(alias));
                let existing = named(&self.visuals, "Sequence", alias)
                    .or_else(|| index.lookup("SequenceAliases", alias));
                let name = if referenced {
                    identifier(alias)?;
                    let name = format!("Motion_{alias}");
                    if let std::collections::btree_map::Entry::Vacant(entry) =
                        sequences.entry(alias.to_ascii_uppercase())
                    {
                        let visual = self.visuals.section(&self.visual(&obj.id))?;
                        let source = existing
                            .or_else(|| visual.get("Sequence"))
                            .unwrap_or("Motion_YRStandard");
                        let copy = self.visuals.section(&format!("Sequence:{source}"))?.clone();
                        self.visuals.insert(&format!("Sequence:{name}"), copy)?;
                        entry.insert(name);
                    }
                    sequences[&alias.to_ascii_uppercase()].clone()
                } else {
                    existing
                        .ok_or_else(|| format!("{}: unknown Sequence", f.at()))?
                        .into()
                };
                let section = self.visual(&obj.id);
                self.visuals.edit(&section)?.set("Sequence", &name);
                report.record(f, "mapped", format!("[{section}] Sequence={name}"));
            }
        }
        for f in fields {
            let sequence = sequences
                .get(&f.section.to_ascii_uppercase())
                .map(String::as_str)
                .or_else(|| named(&self.visuals, "Sequence", &f.section));
            if let Some(name) = sequence {
                let section = format!("Sequence:{name}");
                let action = self
                    .visuals
                    .sections
                    .iter()
                    .flat_map(|s| &s.fields)
                    .filter_map(|(k, _)| k.strip_prefix("Action.")?.strip_suffix(".Start"))
                    .find(|v| v.eq_ignore_ascii_case(&f.key))
                    .map(str::to_owned);
                let Some(action) = action else {
                    report.warn(f, "unsupported sequence action");
                    continue;
                };
                let nums = f
                    .value
                    .split(',')
                    .map(|s| s.trim().parse::<u32>())
                    .collect::<std::result::Result<Vec<_>, _>>()
                    .map_err(|e| format!("{}: {e}", f.at()))?;
                if nums.len() != 3 || nums[1] == 0 {
                    return Err(format!("{}: expected start,frames,stride", f.at()).into());
                }
                for (key, n) in ["Start", "Frames", "Stride"].into_iter().zip(nums) {
                    self.visuals
                        .edit(&section)?
                        .set(&format!("Action.{action}.{key}"), n);
                }
                report.record(f, "mapped", format!("[{section}] Action.{action}"));
                continue;
            }
            let objects = self.art_objects(index, &f.section);
            if objects.is_empty() {
                report.warn(f, "unknown or skipped art object");
                continue;
            }
            for obj in objects {
                if f.key.eq_ignore_ascii_case("Sequence") && obj.kind == "InfantryTypes" {
                    continue;
                }
                match self
                    .art_field(obj, f)
                    .map_err(|e| format!("{}: {e}", f.at()))?
                {
                    Some(target) => report.record(f, "mapped", target),
                    None => report.warn(f, "unsupported art field or type"),
                }
            }
        }
        Ok(())
    }
    fn art_objects<'a>(&self, index: &'a Index, name: &str) -> Vec<&'a Object> {
        if index.skipped.contains(&name.to_ascii_uppercase()) {
            return vec![];
        }
        if let Some(obj) = index.resolve(name) {
            return vec![obj];
        }
        index
            .objects
            .iter()
            .filter(|o| {
                self.visuals
                    .find(&self.visual(&o.id))
                    .and_then(|s| s.get("Image"))
                    .is_some_and(|v| stem(v).eq_ignore_ascii_case(name))
            })
            .collect()
    }
    fn art_field(&mut self, obj: &Object, f: &Field) -> Result<Option<String>> {
        let id = &obj.id;
        let value = &f.value;
        let key = f.key.to_ascii_lowercase();
        Ok(Some(match key.as_str() {
            "cameo" if obj.production.is_some() => {
                let button = obj.button().unwrap();
                let file = if value.to_ascii_lowercase().ends_with(".shp") {
                    value.clone()
                } else {
                    format!("{value}.shp")
                };
                self.sidebar.edit(&button)?.set("Cameo", file);
                format!("[{button}] Cameo")
            }
            "image" => {
                self.image(obj, value)?;
                format!("[Visual:{id}] Image")
            }
            "foundation" if obj.kind == "BuildingTypes" => {
                let (w, h) = value.split_once(['x', 'X']).ok_or("expected WxH")?;
                let w = w.trim().parse::<std::num::NonZeroU16>()?;
                let h = h.trim().parse::<std::num::NonZeroU16>()?;
                self.rules
                    .edit(&format!("Entity:{id}"))?
                    .set("Footprint", format!("Rect({w},{h})"));
                format!("[Entity:{id}] Footprint")
            }
            "shadow" | "noshadow" => {
                let enabled = boolean(value)? ^ (key == "noshadow");
                for form in obj.forms() {
                    let name = self.visual(form);
                    self.visuals
                        .edit(&name)?
                        .set("Shadow", if enabled { "yes" } else { "no" });
                }
                format!("[Visual:{id}] Shadow")
            }
            "voxel" => {
                if boolean(value)?
                    != self
                        .visuals
                        .section(&self.visual(id))?
                        .require("Image")?
                        .ends_with(".vxl")
                {
                    return Err("Voxel disagrees with template".into());
                }
                format!("[Visual:{id}] Kind")
            }
            _ => return Ok(None),
        }))
    }
}
