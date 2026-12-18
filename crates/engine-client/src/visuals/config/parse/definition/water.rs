// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::visuals::config::Wake;

pub(super) fn parse(
    result: &VisualConfig,
    fields: &mut Fields,
    source: &str,
    section: &str,
    line: usize,
    layer: bool,
) -> Result<(u32, Option<Wake>), IniError> {
    let sink_frames = number(fields, source, section, "SinkFrames", 0u32)?;
    if sink_frames > 32768 || (sink_frames > 0 && layer) {
        return Err(error(
            source,
            section,
            line,
            "SinkFrames must be 0..=32768 on the primary Visual",
        ));
    }
    let resolve = |at, name: String| {
        result
            .animations
            .clips
            .iter()
            .position(|clip| clip.name == name)
            .ok_or_else(|| {
                error(
                    source,
                    section,
                    at,
                    format!("unknown wake animation {name}"),
                )
            })
    };
    let wake = if let Some((at, name)) = fields.remove("Wake") {
        let interval = number(fields, source, section, "Wake.Interval", 1u16)?;
        if interval == 0 || layer {
            return Err(error(
                source,
                section,
                at,
                "Wake requires a primary Visual and a positive Wake.Interval",
            ));
        }
        Some(Wake {
            clip: resolve(at, name)?,
            behind: crate::visuals::config::effects::bounded(
                fields,
                source,
                section,
                "Wake.Behind",
                0,
                0..=2048,
            )?,
            interval,
            entry: fields
                .remove("Wake.Entry")
                .map(|(line, key)| resolve(line, key))
                .transpose()?,
        })
    } else {
        None
    };
    Ok((sink_frames, wake))
}
