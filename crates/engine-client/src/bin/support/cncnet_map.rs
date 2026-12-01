// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
//! Extract the typed rule layer and starting cells from captured map bytes.
use engine_map::CellCoord;
use std::collections::BTreeMap;
use std::io;

pub fn extract(bytes: &[u8]) -> io::Result<(String, BTreeMap<usize, CellCoord>)> {
    let text = String::from_utf8_lossy(bytes);
    let mut layer = String::new();
    let mut waypoints = BTreeMap::new();
    let mut typed = false;
    let mut waypoint_section = false;
    for raw in text.trim_start_matches('\u{feff}').lines() {
        let line = raw.split(';').next().unwrap_or("").trim();
        if line.starts_with('[') && line.ends_with(']') {
            let section = &line[1..line.len() - 1];
            typed = section.contains(':');
            waypoint_section = section.eq_ignore_ascii_case("Waypoints");
        }
        if typed {
            if raw.contains(char::REPLACEMENT_CHARACTER) {
                return Err(io::Error::other("spawn map typed rule layer is not UTF-8"));
            }
            layer.push_str(raw);
            layer.push('\n');
        }
        if waypoint_section && !line.starts_with('[') && !line.is_empty() {
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| io::Error::other("spawn map [Waypoints]: expected key=value"))?;
            let Ok(index) = key.trim().parse::<usize>() else {
                continue;
            };
            if index >= 32 {
                continue;
            }
            let n = value.trim().parse::<i32>().map_err(|_| {
                io::Error::other(format!("spawn map [Waypoints] {index}: invalid coordinate"))
            })?;
            if n <= 0 {
                return Err(io::Error::other(format!(
                    "spawn map [Waypoints] {index}: empty coordinate"
                )));
            }
            let cell = CellCoord {
                x: n % 1000,
                y: n / 1000,
            };
            if cell.x >= 512 || cell.y >= 512 || waypoints.insert(index, cell).is_some() {
                return Err(io::Error::other(format!(
                    "spawn map [Waypoints] {index}: duplicate or out of bounds"
                )));
            }
        }
    }
    Ok((layer, waypoints))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extracts_only_typed_layer_and_start_cells() {
        let (layer, starts) = extract(
            b"[Map]\nTheater=SNOW\n[Waypoints]\n0=8009\n1=10010\n[Locomotor:Ground]\nSpeed=1\n",
        )
        .unwrap();
        assert_eq!(starts[&0], CellCoord { x: 9, y: 8 });
        assert!(!layer.contains("[Map]"));
        assert!(layer.contains("[Locomotor:Ground]"));
        assert!(extract(b"[Waypoints]\n0=8009\n0=9009\n").is_err());
    }
}
