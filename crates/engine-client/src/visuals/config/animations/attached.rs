// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional grouped animation sheets. Each bank stores a clockwise row
//! per direction. An optional first bank plays once before the loop banks.
use super::{Clip, IniError, error, ini, number};

/// A timed burst emits ordinary finite clips from live, authorized anchors.
/// A center and the occupied ports may coexist. Empty seats never emit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pulse {
    pub interval: u16,
    pub center: bool,
    pub ports: bool,
    pub port_lift: i16,
}

impl Pulse {
    pub(super) fn read(
        section: &mut ini::Section,
        source: &str,
        rows: bool,
    ) -> Result<Option<Self>, IniError> {
        let Some((line, value)) = section.fields.remove("Interval") else {
            return Ok(None);
        };
        let err = |message| error(source, &section.name, line, message);
        let interval = value
            .parse::<u16>()
            .ok()
            .filter(|n| (1..=3600).contains(n))
            .ok_or_else(|| err("Attached Interval must be 1..=3600"))?;
        if rows {
            return Err(err(
                "Attached Interval requires a finite clip, not direction banks",
            ));
        }
        let mut result = Self {
            interval,
            center: false,
            ports: false,
            port_lift: 0,
        };
        let anchors = section.fields.remove("Anchors").map(|(_, s)| s);
        for key in anchors
            .as_deref()
            .unwrap_or("Center")
            .split(',')
            .map(str::trim)
        {
            match key {
                "Center" if !result.center => result.center = true,
                "OccupiedPorts" if !result.ports => result.ports = true,
                _ => return Err(err("Anchors accepts Center and OccupiedPorts once each")),
            }
        }
        if result.ports {
            result.port_lift = number(
                &mut section.fields,
                source,
                &section.name,
                "PortDepthOffset",
                0i16,
            )?;
            if result.port_lift.unsigned_abs() > 8192 {
                return Err(err("PortDepthOffset out of range"));
            }
        }
        Ok(Some(result))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Rows {
    directions: u32,
    frames: u32,
    banks: u32,
    intro: u16,
    ticks: u16,
}

impl Rows {
    pub(super) fn read(
        section: &mut ini::Section,
        source: &str,
        clips: &[usize],
        library: &[Clip],
    ) -> Result<Option<Self>, IniError> {
        let Some((at, _)) = section.fields.get("FramesPerFacing").cloned() else {
            return Ok(None);
        };
        let bad = || {
            error(
                source,
                &section.name,
                at,
                "FramesPerFacing requires a single plain clip with whole direction banks and at least one loop bank",
            )
        };
        let [index] = clips else {
            return Err(bad());
        };
        let clip = &library[*index];
        let frames = number(
            &mut section.fields,
            source,
            &section.name,
            "FramesPerFacing",
            0u32,
        )?;
        let directions = number(&mut section.fields, source, &section.name, "Facings", 1u32)?;
        let intro = number(
            &mut section.fields,
            source,
            &section.name,
            "IntroTicks",
            0u16,
        )?;
        let bank = frames.checked_mul(directions).ok_or_else(bad)?;
        let total = clip.visual.idle.frames;
        if !(1..=256).contains(&directions)
            || bank == 0
            || !total.is_multiple_of(bank)
            || (intro != 0 && total == bank)
            || intro > 600
            || clip.reverse
            || clip.run.is_some()
            || clip.smudge.is_some()
            || clip.repeats != 1
            || clip.ticks_by_rate.is_some()
            || clip.loop_start != 0
            || clip.loop_end != total
        {
            return Err(bad());
        }
        Ok(Some(Self {
            directions,
            frames,
            banks: total / bank,
            intro,
            ticks: clip.ticks,
        }))
    }

    #[cfg(feature = "window")]
    pub(crate) fn stage(&self, age: u64, facing: u16, seed: u64) -> u64 {
        let frames = u64::from(self.frames);
        let intro = u64::from(self.intro) * frames;
        let (bank, index) = if age < intro {
            (0, age / u64::from(self.intro))
        } else {
            let t = (age - intro) / u64::from(self.ticks);
            let first = u64::from(intro != 0);
            let variants = u64::from(self.banks) - first;
            let n = seed.wrapping_add((t / frames).wrapping_mul(0x9e3779b97f4a7c15));
            let random = n.wrapping_mul(n.rotate_left(27) ^ 0x94d049bb133111eb);
            (first + (random >> 32) % variants, t % frames)
        };
        let count = u64::from(self.directions);
        // World +X points south-east. Sheets start at screen north.
        let heading = u64::from(facing.wrapping_add(3 * 8192));
        let row = ((heading * count + 32768) >> 16) % count;
        (bank * count + row) * frames + index
    }
}
