// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Explicit fallback policy for diagnostic scenes and fully authored packs.
use super::effects;
use crate::ini::{Fields, IniError};
#[cfg(feature = "window")]
use engine_schema::{RuleKind, Symbols};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fallbacks {
    pub markers: bool,
    pub weapon: bool,
    pub arrival: bool,
    pub damage: bool,
    pub death: bool,
}

impl Default for Fallbacks {
    fn default() -> Self {
        Self {
            markers: true,
            weapon: true,
            arrival: true,
            damage: true,
            death: true,
        }
    }
}

impl Fallbacks {
    pub(super) fn read(&mut self, source: &str, fields: &mut Fields) -> Result<(), IniError> {
        for (key, enabled) in [
            ("BodyMarkers", &mut self.markers),
            ("WeaponFlash", &mut self.weapon),
            ("ArrivalFlash", &mut self.arrival),
            ("DamageFlash", &mut self.damage),
            ("DeathFlash", &mut self.death),
        ] {
            if fields.contains_key(key) {
                *enabled = effects::flag(fields, source, "EffectFallbacks", key)?;
            }
        }
        Ok(())
    }
}

#[cfg(feature = "window")]
impl super::VisualConfig {
    /// A theater-specific prop becomes mandatory only in regions that place it.
    pub(crate) fn require_map_bodies<'a>(
        &mut self,
        symbols: &Symbols,
        placements: impl Iterator<Item = (&'a str, engine_map::CellCoord)>,
    ) {
        if self.fallbacks.markers {
            return;
        }
        for (name, cell) in placements {
            let Some(id) = symbols.template(name) else {
                continue;
            };
            let config = match self.region_index.get(&cell) {
                None => &mut *self,
                Some(&index) => &mut self.regions[index],
            };
            if let Some(visual) = &mut config.defs[id.0 as usize] {
                visual.optional = false;
            }
        }
    }

    /// All compiled entities are eligible for spawn, including indirect production,
    /// replacements and projectiles with no sidebar button.
    pub(crate) fn validate_bodies(&self, symbols: &Symbols) -> Result<(), IniError> {
        if self.fallbacks.markers {
            return Ok(());
        }
        for symbol in symbols.iter() {
            let id = symbol.id as usize;
            let expected = match symbol.kind {
                RuleKind::Entity
                    if !self.hidden_body[id]
                        && self.defs[id].is_none()
                        && self.static_beams[id].is_none() =>
                {
                    "Visual, StaticBeam or HiddenBody"
                }
                RuleKind::TileResource if self.resources[id].is_none() => "ResourceVisual",
                _ => continue,
            };
            return Err(crate::ini::diagnostic(
                &symbol.location.source,
                &symbol.location.section,
                symbol.location.line,
                format!("BodyMarkers=no requires {expected} for {}", symbol.name),
            ));
        }
        Ok(())
    }
}
