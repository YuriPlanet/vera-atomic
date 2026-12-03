// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Opt-in mapping from named retail records to scenario-owned rules and spawns.
use super::{invalid, number, required};
use engine_client::ini::Fields;
use engine_map::retail::ProjectionOptions;
use std::io;

#[derive(Clone, Debug)]
pub(crate) struct RetailConfig {
    pub neutral_house: u32,
    pub neutral_template: String,
    pub ore_resource: String,
    pub gem_resource: String,
    pub wall_template: String,
    pub tree_template: String,
    pub ore_amount: i64,
    pub ore_spread: Option<i64>,
    pub ore_land_types: Option<String>,
    pub gem_amount: i64,
    pub ore_overlays: Vec<String>,
    pub gem_overlays: Vec<String>,
    pub walls: Vec<String>,
    pub trees: Vec<String>,
}

impl RetailConfig {
    pub(crate) fn parse(source: &str, line: usize, fields: &mut Fields) -> io::Result<Self> {
        let get = |fields: &mut Fields, key| required(fields, source, "Retail", line, key);
        let ident = |value: String| -> io::Result<String> {
            if value.is_empty()
                || !value
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_')
            {
                return Err(invalid(
                    source,
                    "Retail",
                    line,
                    "expected an ASCII rule or type name",
                ));
            }
            Ok(value)
        };
        let list = |value: String| -> io::Result<Vec<String>> {
            value
                .split(',')
                .map(|item| ident(item.trim().to_ascii_lowercase()))
                .collect()
        };
        let amount = |value: String| -> io::Result<i64> {
            value
                .parse::<i64>()
                .ok()
                .filter(|&amount| amount > 0)
                .ok_or_else(|| invalid(source, "Retail", line, "resource amount must be positive"))
        };
        let ore_spread = fields
            .remove("OreSpread")
            .map(|(at, value)| {
                value
                    .parse::<i64>()
                    .ok()
                    .filter(|&spread| spread >= 0)
                    .ok_or_else(|| {
                        invalid(
                            source,
                            "Retail",
                            at,
                            "OreSpread must be a nonnegative integer",
                        )
                    })
            })
            .transpose()?;
        let ore_land_types = fields
            .remove("OreLandTypes")
            .map(|(_, value)| {
                value
                    .split(',')
                    .map(|name| ident(name.trim().to_owned()))
                    .collect::<io::Result<Vec<_>>>()
                    .map(|names| names.join(","))
            })
            .transpose()?;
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
            wall_template: ident(get(fields, "WallTemplate")?)?,
            tree_template: ident(get(fields, "TreeTemplate")?)?,
            ore_amount: amount(get(fields, "OreAmount")?)?,
            ore_spread,
            ore_land_types,
            gem_amount: amount(get(fields, "GemAmount")?)?,
            ore_overlays: list(get(fields, "OreOverlays")?)?,
            gem_overlays: list(get(fields, "GemOverlays")?)?,
            walls: list(get(fields, "WallOverlays")?)?,
            trees: list(get(fields, "TreeTypes")?)?,
        })
    }
    pub(crate) fn projection(&self) -> ProjectionOptions {
        ProjectionOptions {
            dynamic_walls: self.walls.clone(),
            dynamic_terrain: self.trees.clone(),
        }
    }
}
