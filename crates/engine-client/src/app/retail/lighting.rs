// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Extract presentation lighting from the original map INI at assembly.
use crate::lighting::Lighting;
use std::io;

/// Extract the six map fields, ignoring unrelated map sections and fields.
pub(super) fn from_map(bytes: &[u8]) -> io::Result<Lighting> {
    let text = String::from_utf8_lossy(bytes);
    let mut in_section = false;
    let mut present = false;
    let mut seen = [false; 6];
    let mut values = [1.0, 1.0, 1.0, 1.0, 0.05, 0.008];
    for entry in engine_schema::ini_text::lines(text.trim_start_matches('\u{feff}')) {
        if let Some(section) = entry.section() {
            in_section = section.trim().eq_ignore_ascii_case("Lighting");
            if in_section {
                if present {
                    return Err(io::Error::other("duplicate [Lighting] section"));
                }
                present = true;
            }
            continue;
        }
        if !in_section {
            continue;
        }
        let Some((key, value)) = entry.pair() else {
            continue;
        };
        let Some(index) = ["Ambient", "Red", "Green", "Blue", "Ground", "Level"]
            .iter()
            .position(|name| key.trim().eq_ignore_ascii_case(name))
        else {
            continue;
        };
        if seen[index] {
            return Err(io::Error::other(format!("duplicate [Lighting] {key}")));
        }
        seen[index] = true;
        let value = value
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|value| value.is_finite() && (-2.0..=2.0).contains(value))
            .ok_or_else(|| io::Error::other(format!("invalid [Lighting] {key}")))?;
        values[index] = value;
    }
    if !present {
        return Ok(Lighting::default());
    }
    Ok(Lighting {
        ambient: values[0],
        rgb: [values[1], values[2], values[3]],
        ground: values[4],
        level: values[5],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lighting::LightSample;

    #[test]
    fn absent_map_lighting_is_identity_and_fields_are_case_insensitive() {
        assert_eq!(
            from_map(b"[Map]\nTheater=SNOW\n").unwrap(),
            Lighting::default()
        );
        let light = from_map(
            b"[lighting]\nAmbient=.5 ; night\nRed=.8\nGreen=.7\nBlue=.6\nGround=.1\nLevel=.02\n",
        )
        .unwrap();
        assert_eq!(
            light.sample([0.0, 0.0], 2, &[]),
            LightSample {
                intensity: 0.44,
                tint: [0.8, 0.7, 0.6]
            }
        );
        assert!(from_map(b"[Lighting]\nAmbient=NaN\n").is_err());
        assert_eq!(
            from_map(b"[ Lighting ]\nAmbient=.5\n").unwrap().ambient,
            0.5
        );
        assert!(from_map(b"[Lighting]\nAmbient=1\nambient=.5\n").is_err());
    }
}
