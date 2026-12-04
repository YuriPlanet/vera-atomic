// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Data-driven four-neighbor SHP layouts and scene compatibility checks.
use super::{FrameLayout, VisualConfig};
use crate::ini::{Fields, IniError, diagnostic as error, number};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Connectivity {
    pub group: String,
    /// Scene-local compiled group identity; equal names share one identity.
    pub group_id: u32,
    pub stages: u32,
    pub start: u32,
}

impl Connectivity {
    pub(crate) fn layout(&self) -> FrameLayout {
        FrameLayout {
            start: self.start,
            facings: 1,
            facing_stride: 1,
            frames: self.stages * 16,
            ticks_per_frame: 1,
            facing_offset: 0,
        }
    }
}

pub(super) fn compile(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    layer: bool,
    vxl: bool,
    footprint: &[(i32, i32)],
) -> Result<(bool, Option<Connectivity>), IniError> {
    let optional = match fields
        .remove("Optional")
        .as_ref()
        .map(|(_, v)| v.as_str())
        .unwrap_or("no")
    {
        "yes" if !layer && !vxl => true,
        "no" => false,
        _ => {
            return Err(error(
                source,
                section,
                line,
                "Optional=yes requires a primary SHP Visual",
            ));
        }
    };
    let group = fields.remove("Connectivity.Group");
    if group.is_none() {
        if fields.contains_key("Connectivity.DamageStages")
            || fields.contains_key("Connectivity.Start")
        {
            return Err(error(source, section, line, "Connectivity requires Group"));
        }
        return Ok((optional, None));
    }
    let (at, group) = group.unwrap();
    if group.is_empty() || layer || vxl || footprint.len() > 1 {
        return Err(error(
            source,
            section,
            at,
            "Connectivity requires a named group on a primary SHP Visual with a single-cell footprint",
        ));
    }
    let stages: u32 = number(fields, source, section, "Connectivity.DamageStages", 1)?;
    let start: u32 = number(fields, source, section, "Connectivity.Start", 0)?;
    if stages == 0
        || stages
            .checked_mul(16)
            .and_then(|n| start.checked_add(n - 1))
            .is_none()
    {
        return Err(error(
            source,
            section,
            line,
            "invalid connectivity frame range",
        ));
    }
    Ok((
        optional,
        Some(Connectivity {
            group,
            group_id: 0,
            stages,
            start,
        }),
    ))
}

impl VisualConfig {
    /// Validate authored visual stages against scene-assembly stage counts.
    pub fn validate_damage_stages(&self, stages: &[(u32, u32)]) -> Result<(), IniError> {
        for &(template, expected) in stages {
            if let Some(def) = self.definition(template) {
                match &def.connectivity {
                    Some(connectivity) if connectivity.stages == expected => {}
                    Some(connectivity) => {
                        return Err(error(
                            "visual",
                            &format!("Visual:{}", def.template_name),
                            0,
                            format!(
                                "Connectivity.DamageStages={} differs from scene DamageLevels={expected}",
                                connectivity.stages
                            ),
                        ));
                    }
                    None => {
                        return Err(error(
                            "visual",
                            &format!("Visual:{}", def.template_name),
                            0,
                            "scene wall visual requires Connectivity.Group and DamageStages",
                        ));
                    }
                }
            }
        }
        Ok(())
    }
}
