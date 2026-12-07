// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Explicit native record mappings for a scenario.
use super::{invalid, number, required};
use crate::ini::Fields;
use engine_map::retail::ProjectionOptions;
use std::{collections::BTreeMap, io};

#[derive(Clone, Debug)]
pub(crate) struct WallMapping {
    pub template: String,
    pub damage_levels: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CrateSurface {
    Land,
    Water,
}

#[derive(Clone, Debug)]
pub(crate) struct CrateMapping {
    pub template: String,
    pub surface: CrateSurface,
}

#[derive(Clone, Debug)]
pub(crate) struct RetailConfig {
    pub neutral_house: u32,
    pub neutral_template: String,
    pub ore_resource: String,
    pub gem_resource: String,
    pub ore_amount: i64,
    pub gem_amount: i64,
    pub ore_overlays: Vec<String>,
    pub gem_overlays: Vec<String>,
    pub walls: BTreeMap<String, WallMapping>,
    pub crates: BTreeMap<String, CrateMapping>,
    pub trees: BTreeMap<String, String>,
    pub structures: BTreeMap<String, String>,
    pub structure_metadata: Vec<String>,
    pub owners: BTreeMap<String, u32>,
}

fn identifier(value: String, source: &str, section: &str, line: usize) -> io::Result<String> {
    if value.is_empty()
        || !value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Err(invalid(
            source,
            section,
            line,
            "expected an ASCII rule or type name",
        ));
    }
    Ok(value)
}

impl RetailConfig {
    pub(crate) fn parse(source: &str, line: usize, fields: &mut Fields) -> io::Result<Self> {
        let get = |fields: &mut Fields, key| required(fields, source, "Retail", line, key);
        let ident = |value| identifier(value, source, "Retail", line);
        let list = |value: String| -> io::Result<Vec<String>> {
            value
                .split(',')
                .map(|item| ident(item.trim().to_ascii_lowercase()))
                .collect()
        };
        let amount =
            |value: String| -> io::Result<i64> {
                value.parse::<i64>().ok().filter(|&v| v > 0).ok_or_else(|| {
                    invalid(source, "Retail", line, "resource amount must be positive")
                })
            };
        Ok(Self {
            neutral_house: number(
                &get(fields, "NeutralHouse")?,
                source,
                "Retail",
                line,
                "NeutralHouse",
            )?,
            neutral_template: ident(get(fields, "NeutralTemplate")?)?,
            ore_resource: ident(get(fields, "OreResource")?)?,
            gem_resource: ident(get(fields, "GemResource")?)?,
            ore_amount: amount(get(fields, "OreAmount")?)?,
            gem_amount: amount(get(fields, "GemAmount")?)?,
            ore_overlays: list(get(fields, "OreOverlays")?)?,
            gem_overlays: list(get(fields, "GemOverlays")?)?,
            walls: BTreeMap::new(),
            crates: BTreeMap::new(),
            trees: BTreeMap::new(),
            structures: BTreeMap::new(),
            structure_metadata: Vec::new(),
            owners: BTreeMap::new(),
        })
    }
    pub(crate) fn mapping(
        &mut self,
        source: &str,
        section: &str,
        line: usize,
        fields: &mut Fields,
    ) -> io::Result<()> {
        let (kind, name) = section
            .split_once(':')
            .ok_or_else(|| invalid(source, section, line, "invalid mapping"))?;
        let key = identifier(name.to_ascii_lowercase(), source, section, line)?;
        if kind == "RetailOwner" {
            let house = number(
                &required(fields, source, section, line, "House")?,
                source,
                section,
                line,
                "House",
            )?;
            if self.owners.insert(key, house).is_some() {
                return Err(invalid(source, section, line, "duplicate owner mapping"));
            }
        } else {
            let template = identifier(
                required(fields, source, section, line, "Template")?,
                source,
                section,
                line,
            )?;
            match kind {
                "RetailWall" => {
                    let levels = number(
                        &required(fields, source, section, line, "DamageLevels")?,
                        source,
                        section,
                        line,
                        "DamageLevels",
                    )?;
                    if levels == 0
                        || self
                            .walls
                            .insert(
                                key,
                                WallMapping {
                                    template,
                                    damage_levels: levels,
                                },
                            )
                            .is_some()
                    {
                        return Err(invalid(
                            source,
                            section,
                            line,
                            "invalid or duplicate wall mapping",
                        ));
                    }
                }
                "RetailCrate" => {
                    let surface = match required(fields, source, section, line, "Surface")?.as_str()
                    {
                        "Land" => CrateSurface::Land,
                        "Water" => CrateSurface::Water,
                        _ => {
                            return Err(invalid(
                                source,
                                section,
                                line,
                                "Surface must be Land or Water",
                            ));
                        }
                    };
                    if self
                        .crates
                        .insert(key, CrateMapping { template, surface })
                        .is_some()
                    {
                        return Err(invalid(source, section, line, "duplicate crate mapping"));
                    }
                }
                "RetailTerrain" => {
                    if self.trees.insert(key, template).is_some() {
                        return Err(invalid(source, section, line, "duplicate terrain mapping"));
                    }
                }
                "RetailStructure" => {
                    let native_fields = match fields
                        .remove("NativeFields")
                        .map(|(_, value)| value)
                        .as_deref()
                    {
                        None | Some("no") => false,
                        Some("yes") => true,
                        _ => {
                            return Err(invalid(
                                source,
                                section,
                                line,
                                "NativeFields must be yes or no",
                            ));
                        }
                    };
                    if native_fields {
                        self.structure_metadata.push(key.clone());
                    }
                    if self.structures.insert(key, template).is_some() {
                        return Err(invalid(
                            source,
                            section,
                            line,
                            "duplicate structure mapping",
                        ));
                    }
                }
                _ => return Err(invalid(source, section, line, "unknown retail mapping")),
            }
        }
        Ok(())
    }
    pub(crate) fn projection(&self) -> ProjectionOptions {
        ProjectionOptions {
            dynamic_walls: self.walls.keys().cloned().collect(),
            dynamic_crates: self.crates.keys().cloned().collect(),
            dynamic_terrain: self.trees.keys().cloned().collect(),
            structure_metadata: self.structure_metadata.clone(),
            retain_outside_playable: false,
            outside_structure_cells: Vec::new(),
        }
    }
}
