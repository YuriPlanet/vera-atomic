// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Per-damage bindings inspect the committed value transition. At most one
//! clip is created per cell even if a single hit crosses several thresholds.
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct HitPattern {
    pub lethal_only: bool,
    pub thresholds: Vec<u8>,
    pub chance: u8,
    pub scatter: u8,
}
impl HitPattern {
    pub(super) fn read(
        trigger: Trigger,
        section: &mut ini::Section,
        source: &str,
    ) -> Result<Self, IniError> {
        if trigger != Trigger::DamageApplied {
            return Ok(Self {
                chance: 100,
                ..Self::default()
            });
        }
        let mut thresholds = Vec::new();
        if let Some((line, values)) = section.fields.remove("CrossBelow") {
            for value in values.split(',') {
                let Some(t) = value.trim().parse::<u8>().ok().filter(|&v| {
                    (1..=100).contains(&v) && thresholds.last().is_none_or(|&p| p > v)
                }) else {
                    return Err(error(
                        source,
                        &section.name,
                        line,
                        "CrossBelow expects strictly descending percentages 1..100",
                    ));
                };
                thresholds.push(t);
            }
        }
        let chance = super::super::effects::bounded(
            &mut section.fields,
            source,
            &section.name,
            "Chance",
            100,
            1..=100,
        )?;
        let scatter = super::super::effects::bounded(
            &mut section.fields,
            source,
            &section.name,
            "ScatterRadius",
            0,
            0..=127,
        )?;
        let lethal_only =
            super::super::effects::flag(&mut section.fields, source, &section.name, "LethalOnly")?;
        if lethal_only && !thresholds.is_empty() {
            return Err(error(
                source,
                &section.name,
                section.line,
                "LethalOnly conflicts with CrossBelow",
            ));
        }
        Ok(Self {
            lethal_only,
            thresholds,
            chance,
            scatter,
        })
    }

    #[cfg(feature = "window")]
    /// A zero threshold means no dependency on the health of the survivor.
    pub(crate) fn crossing(&self, hit: engine_render_proto::fx::Hit) -> Option<u8> {
        if self.lethal_only {
            return (hit.previous > 0 && hit.current <= 0).then_some(0);
        }
        if self.thresholds.is_empty() {
            return Some(0);
        }
        if hit.current <= 0 || hit.maximum <= 0 {
            return None;
        }
        self.thresholds.iter().rev().copied().find(|&limit| {
            let boundary = i128::from(hit.maximum) * i128::from(limit);
            i128::from(hit.previous) * 100 >= boundary && i128::from(hit.current) * 100 < boundary
        })
    }
}
