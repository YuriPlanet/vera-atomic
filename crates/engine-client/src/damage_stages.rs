// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared integer conversion between live health and authored visual stages.

/// Return the stage for a living entity. Stage zero is the intact stage.
pub fn stage_from_health(current: i64, maximum: i64, stages: u32) -> Option<u32> {
    if maximum <= 0 || current <= 0 || current > maximum || stages == 0 {
        return None;
    }
    let stage = (i128::from(maximum - current) * i128::from(stages)) / i128::from(maximum);
    u32::try_from(stage).ok().filter(|stage| *stage < stages)
}

/// Return a living initial health that round-trips to the requested stage.
pub fn health_from_stage(maximum: i64, stages: u32, stage: u32) -> Option<i64> {
    if maximum <= 0 || stages == 0 || stage >= stages {
        return None;
    }
    let product = i128::from(stage) * i128::from(maximum);
    let lost = (product + i128::from(stages) - 1) / i128::from(stages);
    let current = i64::try_from(i128::from(maximum) - lost).ok()?;
    (stage_from_health(current, maximum, stages) == Some(stage)).then_some(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stages_round_trip_and_reject_unrepresentable_health() {
        for max in 1..=50 {
            for stages in 1..=60 {
                for stage in 0..stages {
                    if let Some(health) = health_from_stage(max, stages, stage) {
                        assert_eq!(stage_from_health(health, max, stages), Some(stage));
                    }
                }
            }
        }
        assert_eq!(health_from_stage(1, 3, 1), None);
        assert_eq!(health_from_stage(100, 3, 1), Some(66));
        assert_eq!(stage_from_health(67, 100, 3), Some(0));
        assert_eq!(stage_from_health(0, 100, 3), None);
        assert_eq!(
            health_from_stage(i64::MAX, u32::MAX, u32::MAX - 1).and_then(|hp| stage_from_health(
                hp,
                i64::MAX,
                u32::MAX
            )),
            Some(u32::MAX - 1)
        );
    }
}
