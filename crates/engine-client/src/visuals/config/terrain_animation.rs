// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-only water palette rotation and shoreline motion, on a shared clock.
use crate::ini::{Fields, IniError, diagnostic};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TerrainAnimation {
    pub water: Option<WaterCycle>,
    pub shore: Option<ShoreWave>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WaterCycle {
    pub start: u8,
    pub end: u8,
    pub ticks: u32,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShoreWave {
    pub period_ms: u16,
    pub reach: u8,
    pub gain: u8,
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
    let water = if fields.keys().any(|s| s.starts_with("WaterCycle")) {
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
        Some(WaterCycle { start, end, ticks })
    } else {
        None
    };
    let shore = if fields.keys().any(|s| s.starts_with("Shore.")) {
        let period_ms = read(fields, source, section, line, "Shore.PeriodMs")?;
        let reach = read(fields, source, section, line, "Shore.Reach")?;
        let gain = read(fields, source, section, line, "Shore.Gain")?;
        if period_ms == 0 || reach == 0 || !(1..=100).contains(&gain) {
            return Err(diagnostic(
                source,
                section,
                line,
                "shore requires a positive period and reach, gain 1..100",
            ));
        }
        Some(ShoreWave {
            period_ms,
            reach,
            gain,
        })
    } else {
        None
    };
    if water.is_none() && shore.is_none() {
        return Err(diagnostic(
            source,
            section,
            line,
            "terrain animation needs a cycle or shore settings",
        ));
    }
    Ok(TerrainAnimation { water, shore })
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
        let cycle = compile(valid)
            .unwrap()
            .terrain_animation()
            .unwrap()
            .water
            .unwrap();
        assert_eq!((cycle.start, cycle.end, cycle.ticks), (240, 246, 3));
        for invalid in [
            valid.replace("Ticks=3", "Ticks=0"),
            valid.replace("Start=240", "Start=247"),
            valid.replace("End=246", "End=256"),
            valid.replace("WaterCycleTicks=3\n", ""),
        ] {
            assert!(compile(&invalid).is_err(), "{invalid}");
        }
        let bank = "Shore.PeriodMs=2100\nShore.Reach=8\nShore.Gain=16\n";
        let shore = format!("[TerrainAnimation]\n{bank}");
        let cfg = compile(&shore).unwrap().terrain_animation().unwrap();
        assert!(cfg.water.is_none());
        assert_eq!(cfg.shore.unwrap().reach, 8);
        let both = compile(&format!("{valid}{bank}"))
            .unwrap()
            .terrain_animation()
            .unwrap();
        assert_eq!(both.shore, cfg.shore);
        assert_eq!(both.water, Some(cycle));
        for bad in [
            shore.replace("=16", "=101"),
            shore.replace("=8", "=0"),
            shore.replace("=2100", "=0"),
            shore.replace("Shore.Gain=16", ""),
            shore.replace("=8", "=256"),
            "[TerrainAnimation]".into(),
        ] {
            assert!(compile(&bad).is_err(), "{bad}");
        }
    }
}
