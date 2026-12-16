// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Configurable water and resource glints for the visible map.
use super::{animations::Clip, effects::rgb_hex};
use crate::ini::{self, IniError, diagnostic, number, required};
use engine_schema::{RuleKind, Symbols};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Twinkle {
    pub clip: usize,
    pub chance: u32,
    pub delay: [u16; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Glint {
    pub base: [u8; 3],
    pub peak: [u8; 3],
    pub noise: u8,
    pub rate: [u16; 2],
    pub wait_ms: u16,
    pub twinkle: Option<Twinkle>,
}

#[derive(Clone, Default, Debug, PartialEq)]
pub(crate) struct Styles {
    pub water: Option<Glint>,
    pub resources: BTreeMap<u32, Glint>,
}

impl Styles {
    pub(super) fn parse(
        &mut self,
        source: &str,
        entry: ini::Section,
        symbols: &Symbols,
        clips: &[Clip],
    ) -> Result<(), IniError> {
        let ini::Section {
            name,
            line,
            mut fields,
        } = entry;
        let err = |reason: &str| diagnostic(source, &name, line, reason);
        let field = |args: &mut ini::Fields, key| required(args, source, &name, line, key);

        let range = |args: &mut ini::Fields, key| -> Result<[u16; 2], IniError> {
            let bad = || err(&format!("{key} requires minimum,maximum"));
            let s = field(args, key)?;
            let (a, b) = s.split_once(',').ok_or_else(bad)?;
            let v = [
                a.trim().parse().map_err(|_| bad())?,
                b.trim().parse().map_err(|_| bad())?,
            ];
            if v[0] > v[1] {
                return Err(bad());
            }
            Ok(v)
        };
        let rgb = |args: &mut ini::Fields, key| {
            rgb_hex(&field(args, key)?)
                .ok_or_else(|| err(&format!("{key} requires an RGB hex color")))
        };
        let mut glint = Glint {
            base: rgb(&mut fields, "BaseColor")?,
            peak: rgb(&mut fields, "PeakColor")?,
            rate: range(&mut fields, "Rate")?,
            noise: number(&mut fields, source, &name, "Noise", 0)?,
            wait_ms: number(&mut fields, source, &name, "WaitMs", 0)?,
            twinkle: None,
        };
        if glint.rate[0] == 0 || glint.rate[1] > 4096 || glint.peak.iter().any(|&x| x < glint.noise)
        {
            return Err(err("invalid glint rate or color noise"));
        }
        if let Some(resources) = name.strip_prefix("ResourceGlint:") {
            if let Some((at, anim)) = fields.remove("InitialAnimation") {
                let clip = clips
                    .iter()
                    .position(|c| c.name == anim)
                    .ok_or_else(|| diagnostic(source, &name, at, "unknown initial animation"))?;
                let chance = number(&mut fields, source, &name, "Chance", 0)?;
                if chance == 0 {
                    return Err(err("Chance must be a positive denominator"));
                }
                glint.twinkle = Some(Twinkle {
                    clip,
                    chance,
                    delay: range(&mut fields, "Delay")?,
                });
            }
            for resource in resources.split(',').map(str::trim) {
                let id = symbols
                    .iter()
                    .find(|s| s.kind == RuleKind::TileResource && s.name == resource)
                    .ok_or_else(|| err(&format!("unknown tile resource {resource}")))?
                    .id;
                if self.resources.insert(id, glint).is_some() {
                    return Err(err("duplicate resource glint"));
                }
            }
        } else if self.water.replace(glint).is_some() {
            return Err(err("duplicate water glint"));
        }

        if let Some((key, (at, _))) = fields.into_iter().next() {
            return Err(diagnostic(
                source,
                &name,
                at,
                format!("unknown field {key}"),
            ));
        }
        Ok(())
    }
}
