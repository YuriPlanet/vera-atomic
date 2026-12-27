// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Display-only observations. Fractions use the same integer inputs as the
//! sidebar, not the presentation tween. No estimate from credits or cargo art.

use super::*;
use crate::ui_canvas::{CounterText, RatioTest, TextBands};

fn color(bands: &TextBands, first: i64, second: i64) -> Option<[u8; 4]> {
    if first == 0 && second == 0 {
        return bands.zero_color;
    }
    let scaled = i128::from(first) * 100;
    let crosses = |threshold| {
        let bound = i128::from(second) * i128::from(threshold);
        match bands.test {
            RatioTest::AtMost => scaled <= bound,
            RatioTest::Above => scaled > bound,
        }
    };
    if crosses(bands.critical) {
        Some(bands.critical_color)
    } else if crosses(bands.warning) {
        Some(bands.warning_color)
    } else {
        None
    }
}

pub(super) fn resolve(
    spec: &CounterText,
    id: NodeId,
    host: &SessionHost,
    frame: u64,
    motion: &mut super::super::motion::Motion,
) -> (String, Option<[u8; 4]>) {
    if let Some(offline) = &spec.offline
        && counter(host, offline.flag.id).is_some_and(|n| n > 0)
    {
        return (offline.text.clone(), Some(offline.color));
    }
    let (value, other) = match &spec.value {
        TextValue::RouteActivity(tags) => motion
            .route_counts(id, || host.sim().observe_route_activity(LOCAL_HOUSE, tags))
            .map_or((None, None), |(active, total)| {
                (Some(i64::from(active)), Some(i64::from(total)))
            }),
        TextValue::Counter(reference) => (
            counter(host, reference.id),
            spec.compare.as_ref().and_then(|r| counter(host, r.id)),
        ),
        TextValue::MatchTime => (
            None,
            spec.compare.as_ref().and_then(|r| counter(host, r.id)),
        ),
    };
    let text = match spec.value {
        TextValue::MatchTime => {
            let seconds = frame / 15;
            format!("{:02}:{:02}", seconds / 60, seconds % 60)
        }
        _ => value.map_or_else(
            || "?".into(),
            |n| if spec.ticker { motion.ticker(id, n) } else { n }.to_string(),
        ),
    };
    let mut display = spec.format.replace("{value}", &text);
    if display.contains("{other}") {
        display = display.replace(
            "{other}",
            &other.map_or_else(|| "?".into(), |n| n.to_string()),
        );
    }
    if display.contains("{other-value}") {
        display = display.replace(
            "{other-value}",
            &value.zip(other).map_or_else(
                || "?".into(),
                |(a, b)| format!("{:+}", i128::from(b) - i128::from(a)),
            ),
        );
    }
    let tint = value
        .zip(other)
        .and_then(|(a, b)| {
            if let Some(bands) = &spec.bands {
                color(bands, a, b)
            } else if a < b {
                spec.below_color
            } else {
                None
            }
        })
        .or(spec.color);
    (display, tint)
}

#[test]
fn readout_band_comparisons_retain_subpercent_resolution() {
    let mut bands = TextBands {
        test: RatioTest::AtMost,
        warning: 99,
        critical: 50,
        warning_color: [1; 4],
        critical_color: [2; 4],
        zero_color: None,
    };
    assert_eq!(color(&bands, 0, 0), None);
    assert_eq!(color(&bands, 0, 1), Some([2; 4]));
    assert_eq!(color(&bands, 100, 200), Some([2; 4]));
    assert_eq!(color(&bands, 101, 200), Some([1; 4]));
    assert_eq!(color(&bands, 198, 200), Some([1; 4]));
    assert_eq!(color(&bands, 199, 200), None);
    assert_eq!(color(&bands, i64::MAX, i64::MAX), None);
    bands.test = RatioTest::Above;
    bands.warning = 75;
    bands.critical = 100;
    assert_eq!(color(&bands, 150, 200), None);
    assert_eq!(color(&bands, 151, 200), Some([1; 4]));
    assert_eq!(color(&bands, 200, 200), Some([1; 4]));
    assert_eq!(color(&bands, 201, 200), Some([2; 4]));
    assert_eq!(color(&bands, 1, 0), Some([2; 4]));
}
