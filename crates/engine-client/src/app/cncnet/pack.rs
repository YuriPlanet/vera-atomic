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

mod forces;
pub(crate) use forces::{Forces, Recruit};

#[derive(Clone, Default)]
pub(crate) struct Side {
    pub base: Vec<String>,
    pub base_spacing: u32,
    pub forces: Vec<String>,
    pub max_radius: Option<u32>,
}

#[derive(Clone)]
pub(crate) struct Pack {
    pub money: String,
    pub crate_seed: Option<String>,
    pub crates_enabled: Option<bool>,
    pub room_fog: bool,
    pub room_counters: BTreeMap<String, String>,
    pub seed_counter: Option<String>,
    aliases: BTreeMap<u32, u32>,
    pub sides: BTreeMap<String, Side>,
    pub forces: Forces,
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
        self.check_start(template)?;
        Ok(template)
    }
    fn check_start(&self, template: engine_schema::TemplateId) -> io::Result<()> {
        let definition = &self.compiled.rules.templates()[template.0 as usize];
        if definition.blueprint
            || definition.occupancy != engine_schema::CellOccupancy::Exclusive
            || definition
                .locomotor
                .and_then(|id| self.compiled.rules.locomotors[id.0 as usize].mode)
                .is_some_and(|mode| {
                    matches!(
                        mode,
                        engine_schema::LocomotorMode::Flight
                            | engine_schema::LocomotorMode::Ballistic
                    )
                })
            || (!definition.footprint.is_empty() && definition.footprint.as_slice() != [(0, 0)])
        {
            return Err(io::Error::other(
                "starting unit must be a single-cell ground occupant",
            ));
        }
        Ok(())
    }

    pub(crate) fn read(dir: &Path, map_layer: &str, neutral: u32) -> io::Result<Self> {
        let Manifest {
            forces,
            crate_seed,
            crates_enabled,
            room_fog,
            room_counters,
            seed_counter,
            money,
            aliases,
            sides,
            retail,
        } = Manifest::read(dir, neutral)?;
        let runtime = dir.join("runtime.vrules");
        let compiled = if runtime.is_file() {
            if !map_layer.trim().is_empty() {
                return Err(io::Error::other(
                    "runtime.vrules is final; compile the Atomic map layer with source rules",
                ));
            }
            let bytes =
                super::bounded_read(&runtime, engine_schema::vrules::MAX_VRULES_BYTES as u64)?;
            engine_schema::vrules::read_runtime_rules(&bytes)
                .map_err(|e| io::Error::other(e.to_string()))?
        } else {
            let preset = dir.join("presets.vrules");
            let paths: Vec<_> = preset.is_file().then_some(preset).into_iter().collect();
            let presets = crate::app::session::RuleLayerFile::read_presets(&paths)?;
            let host = dir.join("rules");
            let base = if !presets.is_empty() && host.join("rules.ini").is_file() {
                &host
            } else {
                dir
            };
            compile_rules(base, map_layer, &presets)?
        };
        let pack = Self {
            forces,
            crate_seed,
            crates_enabled,
            room_fog,
            room_counters,
            seed_counter,
            money,
            aliases,
            sides,
            retail,
            compiled,
        };
        pack.validate_forces()?;
        Ok(pack)
    }
    /// Resolve once, before start assets, simulation and presentation read the house.
    pub(crate) fn assign_sides(&self, config: &mut super::MatchConfig) {
        for player in &mut config.players {
            if let Some(&side) = self.aliases.get(&player.side) {
                player.side = side;
            }
        }
    }
    pub(crate) fn side(&self, side: u32) -> io::Result<&Side> {
        self.sides
            .get(&side.to_string())
            .or_else(|| self.sides.get("Default"))
            .ok_or_else(|| io::Error::other(format!("missing Side:{side} and Side:Default")))
    }
}

pub(crate) struct Manifest {
    forces: Forces,
    crate_seed: Option<String>,
    crates_enabled: Option<bool>,
    room_fog: bool,
    room_counters: BTreeMap<String, String>,
    seed_counter: Option<String>,
    money: String,
    aliases: BTreeMap<u32, u32>,
    sides: BTreeMap<String, Side>,
    pub(crate) retail: Option<RetailConfig>,
}
impl Manifest {
    pub(crate) fn read(dir: &Path, neutral: u32) -> io::Result<Self> {
        let path = dir.join("skirmish.ini");
        let text = crate::ini::read(&path, 4 * 1024 * 1024)?;
        let source = path.to_string_lossy();
        let sections = crate::ini::sections(&source, &text, 4096).map_err(io::Error::from)?;
        let mut money = None;
        let mut crate_seed = None;
        let mut crates_enabled = None;
        let mut room_fog = false;
        let mut seed_counter = None;
        let mut room_counters = BTreeMap::new();
        let mut sides = BTreeMap::new();
        let mut forces = Forces::default();
        let mut aliases = BTreeMap::new();
        let mut retail = None;
        let mut mappings = Vec::new();
        for mut section in sections {
            let name = &section.name;
            if name == "Skirmish" {
                crate_seed = section.fields.remove("CrateSeedTemplate").map(|(_, x)| x);
                if let Some((_, value)) = section.fields.remove("RoomFogOfWar") {
                    room_fog = super::optional_flag(Some(&value), name, "RoomFogOfWar", false)?;
                }
                if let Some((_, value)) = section.fields.remove("Crates") {
                    crates_enabled =
                        Some(super::optional_flag(Some(&value), name, "Crates", false)?);
                }
                seed_counter = section.fields.remove("SeedCounter").map(|(_, x)| x);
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
            } else if name == "StartingForces" {
                forces.settings(&mut section.fields)?;
            } else if let Some(id) = name.strip_prefix("StartGroup:") {
                forces.group(id, &mut section.fields)?;
            } else if name == "RoomSwitches" {
                for (field, (_, counter)) in std::mem::take(&mut section.fields) {
                    let key = field.to_ascii_lowercase();
                    if (key != "techlevel" && !super::ROOM_SWITCHES.contains(&key.as_str()))
                        || counter.is_empty()
                        || room_counters
                            .values()
                            .any(|other: &String| other.eq_ignore_ascii_case(&counter))
                        || room_counters.insert(key, counter).is_some()
                    {
                        return Err(io::Error::other(format!(
                            "invalid or duplicate room switch {field}"
                        )));
                    }
                }
            } else if name == "SideAliases" {
                for (from, (_, to)) in std::mem::take(&mut section.fields) {
                    let parse = |s: &str| {
                        s.parse::<u32>()
                            .ok()
                            .filter(|v| v.to_string() == s)
                            .ok_or_else(|| io::Error::other(format!("invalid side alias {s}")))
                    };
                    aliases.insert(parse(&from)?, parse(&to)?);
                }
            } else if let Some(side) = name.strip_prefix("Side:") {
                if side != "Default"
                    && side
                        .parse::<u32>()
                        .ok()
                        .is_none_or(|n| n.to_string() != side)
                {
                    return Err(io::Error::other(format!("invalid {name}")));
                }
                let base: Vec<_> = section
                    .fields
                    .remove("Base")
                    .filter(|(_, v)| !v.is_empty())
                    .map(|(_, v)| v.split(',').map(|s| s.trim().to_string()).collect())
                    .unwrap_or_default();
                if base.len() > 32 || base.iter().any(String::is_empty) {
                    return Err(io::Error::other(format!("invalid Base list in {name}")));
                }
                let base_spacing = match section.fields.remove("BaseSpacing") {
                    None => 1,
                    Some((_, v)) => v
                        .parse::<u32>()
                        .ok()
                        .filter(|n| (1..=32).contains(n) && !base.is_empty())
                        .ok_or_else(|| {
                            io::Error::other(format!("invalid BaseSpacing in {name}"))
                        })?,
                };
                let max_radius = forces::max_radius(&mut section.fields)?;
                let forces = section
                    .fields
                    .remove("Forces")
                    .map(|(_, v)| v.split(',').map(|s| s.trim().to_owned()).collect())
                    .unwrap_or_default();
                sides.insert(
                    side.to_owned(),
                    Side {
                        base,
                        base_spacing,
                        forces,
                        max_radius,
                    },
                );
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
                "RetailPortal:",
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
        if room_fog && room_counters.contains_key("fogofwar") {
            return Err(io::Error::other(
                "[Skirmish] RoomFogOfWar conflicts with [RoomSwitches] FogOfWar",
            ));
        }
        if crates_enabled.is_some() && room_counters.contains_key("crates") {
            return Err(io::Error::other(
                "[Skirmish] Crates conflicts with [RoomSwitches] Crates",
            ));
        }
        if crates_enabled == Some(true) && (crate_seed.is_none() || retail.is_none()) {
            return Err(io::Error::other(
                "Crates=yes requires CrateSeedTemplate and [Retail]",
            ));
        }
        for (&from, &to) in &aliases {
            if !sides.contains_key(&from.to_string())
                || !sides.contains_key(&to.to_string())
                || aliases.contains_key(&to)
            {
                return Err(io::Error::other(format!(
                    "side alias {from} -> {to} must refer to explicit, non-chained sides"
                )));
            }
        }
        Ok(Self {
            forces,
            crate_seed,
            crates_enabled,
            room_fog,
            room_counters,
            seed_counter,
            money: money.ok_or_else(|| io::Error::other("missing [Skirmish] MoneyCounter"))?,
            sides,
            aliases,
            retail,
        })
    }
}
