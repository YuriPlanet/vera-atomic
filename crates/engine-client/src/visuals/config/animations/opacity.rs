// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Finite alpha changes use the sampled clip frame, including reverse and loops.
use super::{IniError, error};
use crate::ini::Fields;

pub(super) type Stops = Box<[(u32, u8)]>;

pub(super) fn parse(
    fields: &mut Fields,
    src: &str,
    section: &str,
    frames: u32,
) -> Result<Stops, IniError> {
    let Some((at, list)) = fields.remove("OpacityAt") else {
        return Ok(Box::default());
    };
    let invalid = || {
        error(
            src,
            section,
            at,
            "OpacityAt requires 1..16 increasing frame:percent pairs within the clip (frame > 0, percent 0..100)",
        )
    };
    let mut stops = Vec::new();
    let mut previous = 0;
    for pair in list.split(',') {
        let (index, value) = pair.trim().split_once(':').ok_or_else(invalid)?;
        let frame = index.trim().parse::<u32>().map_err(|_| invalid())?;
        let alpha = value.trim().parse::<u8>().map_err(|_| invalid())?;
        if frame <= previous || frame >= frames || alpha > 100 || stops.len() == 16 {
            return Err(invalid());
        }
        stops.push((frame, alpha));
        previous = frame;
    }
    Ok(stops.into_boxed_slice())
}

#[cfg(any(feature = "window", test))]
impl super::Clip {
    pub(crate) fn opacity_at(&self, stage: u64) -> f32 {
        sample(self.opacity, &self.opacity_at, stage)
    }
}

#[cfg(any(feature = "window", test))]
fn sample(base: u8, stops: &[(u32, u8)], stage: u64) -> f32 {
    let alpha = stops
        .iter()
        .rev()
        .find(|(at, _)| stage >= u64::from(*at))
        .map_or(base, |&(_, level)| level);
    f32::from(alpha) / 100.
}

#[test]
fn stepped_fade_boundaries_and_constant_alpha() {
    let stops = [(3, 75), (6, 50), (8, 25)];
    assert_eq!(
        [0, 3, 6, 8].map(|age| sample(100, &stops, age)),
        [1., 0.75, 0.5, 0.25]
    );
    assert_eq!(sample(75, &[], 8), 0.75);
    assert_eq!(sample(100, &[(5, 75), (9, 50), (12, 25)], 11), 0.50);
    assert_eq!(sample(100, &[(5, 75), (9, 50), (12, 25)], 12), 0.25);
    assert_eq!(sample(100, &[(1, 0), (3, 64)], 3), 0.64);
}
