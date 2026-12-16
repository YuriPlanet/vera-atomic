// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Explicit native record mappings for a scenario.
use super::{invalid, number, required};
use crate::{app::map_package::PortalMapping, ini::Fields};
use engine_map::retail::ProjectionOptions;
use std::{collections::BTreeMap, io};

#[derive(Clone, Debug)]
pub(crate) struct WallMapping {
    pub template: String,
    pub damage_levels: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CrateSurface {
    Tile,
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
    pub section_template: Option<String>,
    pub ore_resource: String,
    pub gem_resource: String,
    pub density_levels: Option<i64>,
    pub ore_amount: i64,
    pub gem_amount: i64,
    pub ore_overlays: Vec<String>,
    pub gem_overlays: Vec<String>,
    pub walls: BTreeMap<String, WallMapping>,
    pub crates: BTreeMap<String, CrateMapping>,
    pub trees: BTreeMap<String, String>,
    pub portals: BTreeMap<String, PortalMapping>,
    pub structures: BTreeMap<String, String>,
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
            section_template: fields
                .remove("SectionTemplate")
                .map(|(_, v)| ident(v))
                .transpose()?,
            neutral_template: ident(get(fields, "NeutralTemplate")?)?,
            ore_resource: ident(get(fields, "OreResource")?)?,
            gem_resource: ident(get(fields, "GemResource")?)?,
            density_levels: fields
                .remove("DensityLevels")
                .map(|(_, v)| amount(v))
                .transpose()?,
            ore_amount: amount(get(fields, "OreAmount")?)?,
            gem_amount: amount(get(fields, "GemAmount")?)?,
            ore_overlays: list(get(fields, "OreOverlays")?)?,
            gem_overlays: list(get(fields, "GemOverlays")?)?,
            walls: BTreeMap::new(),
            crates: BTreeMap::new(),
            trees: BTreeMap::new(),
            portals: BTreeMap::new(),
            structures: BTreeMap::new(),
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
        if kind == "RetailPortal" {
            let cover = identifier(
                required(fields, source, section, line, "Cover")?,
                source,
                section,
                line,
            )?;
            let inward = match required(fields, source, section, line, "Inward")?.as_str() {
                "+X" => [1, 0],
                "-X" => [-1, 0],
                "+Y" => [0, 1],
                "-Y" => [0, -1],
                _ => {
                    return Err(invalid(
                        source,
                        section,
                        line,
                        "expected Inward=+X, -X, +Y or -Y",
                    ));
                }
            };
            let mut index = |key| {
                required(fields, source, section, line, key)?
                    .parse::<u8>()
                    .map_err(|_| invalid(source, section, line, "invalid portal index"))
            };
            let subtile = index("Subtile")?;
            let max_approach = index("MaxApproach")?;
            let mapping = PortalMapping {
                cover,
                inward,
                subtile,
                max_approach,
            };
            if self.portals.insert(key, mapping).is_some() {
                return Err(invalid(source, section, line, "duplicate portal mapping"));
            }
        } else if kind == "RetailOwner" {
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
                        "Tile" => CrateSurface::Tile,
                        _ => {
                            return Err(invalid(
                                source,
                                section,
                                line,
                                "Surface must be Land, Water or Tile",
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
            retain_outside_playable: false,
            outside_structure_cells: Vec::new(),
        }
    }
}

#[test]
fn portal_mapping_is_pack_owned_and_checked() {
    let text = "[Retail]
NeutralHouse=1
NeutralTemplate=Marker
OreResource=Ore
GemResource=Gems
OreAmount=1
GemAmount=1
OreOverlays=Ore
GemOverlays=Gem
[House:0]
Side=0
Alliance=0
[House:1]
Side=0
Alliance=1
[RetailPortal:Vault]
Cover=Rim
Subtile=3
Inward=-Y
MaxApproach=2
";
    let parse = |ini: &str| super::SceneFile::parse("scene.ini", ini);
    let scene = parse(text).unwrap();
    let mapping = &scene.retail().unwrap().portals["vault"];
    assert_eq!(mapping.cover, "Rim");
    assert_eq!(mapping.inward, [0, -1]);
    assert_eq!((mapping.subtile, mapping.max_approach), (3, 2));
    for (key, bad) in [
        ("-Y", "Z"),
        ("=3", "=256"),
        ("=2", "=-1"),
        ("Cover", "Typo"),
    ] {
        assert!(parse(&text.replace(key, bad)).is_err());
    }
}
