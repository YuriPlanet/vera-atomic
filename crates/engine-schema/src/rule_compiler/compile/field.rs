// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[derive(PartialEq)]
struct FieldFalloff(bool);
impl super::super::parse::Parse for FieldFalloff {
    fn parse(s: &str, _: &mut Index) -> Result<Self, String> {
        match s.trim() {
            "Linear" => Ok(Self(true)),
            "Uniform" => Ok(Self(false)),
            _ => Err("expected Linear or Uniform".into()),
        }
    }
}

pub(super) fn compile(r: &mut Reader<'_>) -> CellFieldDef {
    let linear = r.optional::<FieldFalloff>("Falloff").is_none_or(|f| f.0);
    CellFieldDef {
        max_level: r.required("MaxLevel").unwrap_or(0),
        lifetime_per_level: r.required("LifetimePerLevel").unwrap_or(0),
        decay_interval: r.required("DecayInterval").unwrap_or(0),
        pulse_interval: r.required("PulseInterval").unwrap_or(0),
        pulse_signal: r.required("PulseSignal").unwrap_or(EventId(0)),
        linear,
        radius_padding: r.optional::<Fixed>("RadiusPadding").map_or(0, |v| v.0),
    }
}
