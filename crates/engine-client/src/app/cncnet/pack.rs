// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
//! Atomic skirmish pack discovery and application-owned start configuration.
use crate::app::scenario::scene::retail::RetailConfig;
use engine_schema::{Compilation, IniLayer, RuleSources};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(crate) struct Side {
    pub base: Option<String>,
    pub units: Vec<String>,
}

pub(crate) struct Pack {
    pub money: String,
    pub sides: BTreeMap<String, Side>,
    pub retail: Option<RetailConfig>,
    pub compiled: Compilation,
}

pub(crate) fn compile_rules(
    dir: &Path,
    map_layer: &str,
    presets: &[engine_schema::vrules::PresetPack],
) -> io::Result<Compilation> {
    let sources = RuleSources::read(&dir.join("rules.ini"))
        .map_err(|e| io::Error::other(format!("pack rules: {e:?}")))?;
    let layers = sources
        .layers()
        .chain(std::iter::once(IniLayer {
            name: "spawnmap.ini",
            text: map_layer,
        }))
        .collect::<Vec<_>>();
    if presets.is_empty() {
        engine_schema::compile_layers(&layers)
    } else {
        engine_schema::vrules::compile_with_preset_packs(presets, &layers)
    }
    .map_err(|e| io::Error::other(format!("pack rules: {e:?}")))
}

pub fn discover_pack(explicit: Option<&Path>) -> io::Result<Option<PathBuf>> {
    let selected = explicit
        .map(Path::to_path_buf)
        .or_else(|| std::env::var_os("VERA_PACK").map(PathBuf::from));
    if let Some(path) = selected {
        if !path.is_dir() {
            return Err(io::Error::other(format!(
                "pack directory {} does not exist",
                path.display()
            )));
        }
        return Ok(Some(path));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
    {
        let path = parent.join("atomic-pack");
        if path.is_dir() {
            return Ok(Some(path));
        }
    }
    let path = std::env::current_dir()?.join("atomic-pack");
    Ok(path.is_dir().then_some(path))
}

impl Pack {
    pub(crate) fn money_counter(&self) -> io::Result<engine_schema::CounterId> {
        let id = self
            .compiled
            .symbols
            .counter(&self.money)
            .ok_or_else(|| io::Error::other("unknown MoneyCounter"))?;
        if self.compiled.rules.counters()[id.0 as usize].scope != engine_schema::Scope::House {
            return Err(io::Error::other(
                "MoneyCounter must be House scoped and accept Credits",
            ));
        }
        Ok(id)
    }

    pub(crate) fn starting_template(&self, name: &str) -> io::Result<engine_schema::TemplateId> {
        let template = self
            .compiled
            .symbols
            .template(name)
            .ok_or_else(|| io::Error::other(format!("unknown starting template {name}")))?;
        let definition = &self.compiled.rules.templates()[template.0 as usize];
        if !definition.footprint.is_empty() && definition.footprint.as_slice() != [(0, 0)] {
            return Err(io::Error::other(
                "starting unit must occupy at most one cell",
            ));
        }
        Ok(template)
    }

    pub(crate) fn read(dir: &Path, map_layer: &str, neutral: u32) -> io::Result<Self> {
        let path = dir.join("skirmish.ini");
        let text = crate::ini::read(&path, 4 * 1024 * 1024)?;
        let source = path.to_string_lossy();
        let sections = crate::ini::sections(&source, &text, 4096).map_err(io::Error::from)?;
        let mut money = None;
        let mut sides = BTreeMap::new();
        let mut retail = None;
        let mut mappings = Vec::new();
        for mut section in sections {
            let name = &section.name;
            if name == "Skirmish" {
                money = Some(
                    crate::ini::required(
                        &mut section.fields,
                        &source,
                        name,
                        section.line,
                        "MoneyCounter",
                    )
                    .map_err(io::Error::from)?,
                );
            } else if let Some(side) = name.strip_prefix("Side:") {
                if side != "Default"
                    && side
                        .parse::<u32>()
                        .ok()
                        .is_none_or(|n| n.to_string() != side)
                {
                    return Err(io::Error::other(format!("invalid {name}")));
                }
                let base = section
                    .fields
                    .remove("Base")
                    .map(|(_, v)| v)
                    .filter(|v| !v.is_empty());
                let units = section
                    .fields
                    .remove("Units")
                    .map(|(_, v)| v.split(',').map(|s| s.trim().to_owned()).collect())
                    .unwrap_or_default();
                sides.insert(side.to_owned(), Side { base, units });
            } else if name == "Retail" {
                // The match owns the neutral house; a scene's static id is not authoritative here.
                section
                    .fields
                    .insert("NeutralHouse".into(), (section.line, neutral.to_string()));
                retail = Some(RetailConfig::parse(
                    &source,
                    section.line,
                    &mut section.fields,
                )?);
            } else if [
                "RetailWall:",
                "RetailCrate:",
                "RetailTerrain:",
                "RetailStructure:",
                "RetailOwner:",
            ]
            .iter()
            .any(|p| name.starts_with(p))
            {
                mappings.push(section);
                continue;
            } else {
                return Err(io::Error::other(format!(
                    "unknown skirmish section [{name}]"
                )));
            }
            if let Some((field, _)) = section.fields.into_iter().next() {
                return Err(io::Error::other(format!("unknown [{name}] field {field}")));
            }
        }
        for mut section in mappings {
            retail
                .as_mut()
                .ok_or_else(|| io::Error::other("retail mappings require [Retail]"))?
                .mapping(&source, &section.name, section.line, &mut section.fields)?;
            if let Some((field, _)) = section.fields.into_iter().next() {
                return Err(io::Error::other(format!(
                    "unknown [{}] field {field}",
                    section.name
                )));
            }
        }
        let runtime = dir.join("runtime.vrules");
        let compiled = if runtime.is_file() {
            let bytes =
                super::bounded_read(&runtime, engine_schema::vrules::MAX_VRULES_BYTES as u64)?;
            engine_schema::vrules::read_runtime_rules(&bytes)
                .map_err(|e| io::Error::other(e.to_string()))?
        } else {
            compile_rules(dir, map_layer, &[])?
        };
        Ok(Self {
            money: money.ok_or_else(|| io::Error::other("missing [Skirmish] MoneyCounter"))?,
            sides,
            retail,
            compiled,
        })
    }
    pub(crate) fn side(&self, side: u32) -> io::Result<&Side> {
        self.sides
            .get(&side.to_string())
            .or_else(|| self.sides.get("Default"))
            .ok_or_else(|| io::Error::other(format!("missing Side:{side} and Side:Default")))
    }
}
