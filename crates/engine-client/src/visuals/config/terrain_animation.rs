// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-only palette rotation; ticks use the nominal 15 Hz client clock.
use crate::ini::{Fields, IniError, diagnostic};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TerrainAnimation {
    pub start: u8,
    pub end: u8,
    pub ticks: u32,
}

pub(super) fn compile(
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
) -> Result<TerrainAnimation, IniError> {
    fn read<T: std::str::FromStr>(
        fields: &mut Fields,
        source: &str,
        section: &str,
        line: usize,
        key: &str,
    ) -> Result<T, IniError> {
        let (at, value) = fields
            .remove(key)
            .ok_or_else(|| diagnostic(source, section, line, format!("missing {key}")))?;
        value
            .parse()
            .map_err(|_| diagnostic(source, section, at, format!("invalid {key}")))
    }
    let start = read(fields, source, section, line, "WaterCycleStart")?;
    let end = read(fields, source, section, line, "WaterCycleEnd")?;
    let ticks = read(fields, source, section, line, "WaterCycleTicks")?;
    if start > end || ticks == 0 {
        return Err(diagnostic(
            source,
            section,
            line,
            "water cycle requires start <= end and positive ticks",
        ));
    }
    Ok(TerrainAnimation { start, end, ticks })
}

#[cfg(test)]
mod tests {
    use crate::visuals::VisualConfig;

    #[test]
    fn native_ini_water_cycle_is_optional_and_validated() {
        let rules = engine_schema::compile_ini("rules.ini", "[Entity:Unit]\n").unwrap();
        let compile =
            |text: &str| VisualConfig::compile("visuals.ini", text, &rules.rules, &rules.symbols);
        assert_eq!(compile("").unwrap().terrain_animation(), None);
        let valid =
            "[TerrainAnimation]\nWaterCycleStart=240\nWaterCycleEnd=246\nWaterCycleTicks=3\n";
        let cycle = compile(valid).unwrap().terrain_animation().unwrap();
        assert_eq!((cycle.start, cycle.end, cycle.ticks), (240, 246, 3));
        for invalid in [
            valid.replace("Ticks=3", "Ticks=0"),
            valid.replace("Start=240", "Start=247"),
            valid.replace("End=246", "End=256"),
            valid.replace("WaterCycleTicks=3\n", ""),
        ] {
            assert!(compile(&invalid).is_err(), "{invalid}");
        }
    }
}
