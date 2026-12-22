// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
//! Extract the typed rule layer and playable starting cells from captured map bytes.
use engine_map::CellCoord;
use std::collections::BTreeMap;
use std::io;

/// In maps without a declared capacity, use the traditional eight start indices.
const LEGACY_START_LIMIT: usize = 8;
const MAX_PLAYERS: usize = engine_sim::MAX_PLAYERS as usize;

pub struct MapParts {
    pub typed_layer: String,
    pub starts: BTreeMap<usize, CellCoord>,
    pub player_limit: usize,
}

pub fn extract(bytes: &[u8]) -> io::Result<MapParts> {
    let text = String::from_utf8_lossy(bytes);
    let mut layer = String::new();
    let mut waypoint_rows = Vec::new();
    let mut capacity = None;
    let mut singular_seen = false;
    let mut plural_seen = false;
    let mut typed = false;
    let mut waypoint_section = false;
    let mut basic_section = false;
    for entry in engine_schema::ini_text::lines(text.trim_start_matches('\u{feff}')) {
        let raw = entry.raw;
        let line = entry.content;
        if let Some(section) = entry.section() {
            typed = section
                .split_once(':')
                .is_some_and(|(kind, _)| engine_schema::is_rule_section_kind(kind.trim()));
            waypoint_section = section.eq_ignore_ascii_case("Waypoints");
            basic_section = section.eq_ignore_ascii_case("Basic");
        }
        if typed {
            if raw.contains(char::REPLACEMENT_CHARACTER) {
                return Err(io::Error::other("spawn map typed rule layer is not UTF-8"));
            }
            layer.push_str(raw);
            layer.push('\n');
        }
        if basic_section
            && !line.starts_with('[')
            && let Some((key, value)) = entry.pair()
        {
            let key = key.trim();
            let seen = if key.eq_ignore_ascii_case("MaxPlayer") {
                Some(&mut singular_seen)
            } else if key.eq_ignore_ascii_case("MaxPlayers") {
                Some(&mut plural_seen)
            } else {
                None
            };
            if let Some(seen) = seen {
                if *seen {
                    return Err(io::Error::other(format!(
                        "spawn map [Basic] duplicate {key}"
                    )));
                }
                *seen = true;
                let value = value
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .filter(|v| (1..=MAX_PLAYERS).contains(v))
                    .ok_or_else(|| {
                        io::Error::other(format!(
                            "spawn map [Basic] {key}: expected 1..={MAX_PLAYERS}"
                        ))
                    })?;
                if capacity.is_some_and(|existing| existing != value) {
                    return Err(io::Error::other(
                        "spawn map [Basic] MaxPlayer and MaxPlayers disagree",
                    ));
                }
                capacity = Some(value);
            }
        }
        if waypoint_section && !line.starts_with('[') && !line.is_empty() {
            let (key, value) = entry
                .pair()
                .ok_or_else(|| io::Error::other("spawn map [Waypoints]: expected key=value"))?;
            if let Ok(index) = key.trim().parse::<usize>() {
                waypoint_rows.push((index, value.trim()));
            }
        }
    }
    let player_limit = capacity.unwrap_or(LEGACY_START_LIMIT);
    let mut starts = BTreeMap::new();
    for (index, value) in waypoint_rows {
        if index >= player_limit {
            continue;
        }
        let n = value.parse::<i32>().map_err(|_| {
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
        if cell.x >= 512 || cell.y >= 512 || starts.insert(index, cell).is_some() {
            return Err(io::Error::other(format!(
                "spawn map [Waypoints] {index}: duplicate or out of bounds"
            )));
        }
    }
    Ok(MapParts {
        typed_layer: layer,
        starts,
        player_limit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn extracts_only_typed_layer_and_playable_starts() {
        let parts=extract(b"[Map]\nTheater=SNOW\n[Basic]\nMaxPlayer=2\n[Waypoints]\n0=8009\n1=10010\n20=not-a-start\n33=99999999\n[Comment:legacy]\nNotAtomic=yes\n[Locomotor:Ground]\nSpeedPerTick=1.5625\n").unwrap();
        assert_eq!(parts.player_limit, 2);
        assert_eq!(parts.starts.len(), 2);
        assert_eq!(parts.starts[&0], CellCoord { x: 9, y: 8 });
        assert!(!parts.typed_layer.contains("[Map]"));
        assert!(!parts.typed_layer.contains("[Comment:legacy]"));
        assert!(parts.typed_layer.contains("[Locomotor:Ground]"));
        assert!(extract(b"[Waypoints]\n0=8009\n0=9009\n").is_err());
    }

    #[test]
    fn legacy_metadata_and_typed_rules_keep_distinct_policies() {
        let parts = extract(
            "\u{feff}[Basic] ; comment\nMaxPlayer=1 ; comment\n[Waypoints]\n0=8009 ; comment\n[Entity:Scout]\nName=MixedCase ; retained for the rules compiler\n".as_bytes(),
        )
        .unwrap();
        assert_eq!(parts.player_limit, 1);
        assert_eq!(parts.starts[&0], CellCoord { x: 9, y: 8 });
        assert!(
            parts
                .typed_layer
                .contains("Name=MixedCase ; retained for the rules compiler")
        );
        assert_eq!(
            crate::app::cncnet::parse("[Settings]\nScenario=map.ini\nscenario=other.ini\n", "")
                .unwrap()
                .scenario,
            std::path::PathBuf::from("other.ini")
        );
    }
    #[test]
    fn legacy_fallback_and_explicit_32_player_bounds() {
        let legacy = extract(b"[Waypoints]\n0=1001\n7=2002\n8=3003\n20=4004\n").unwrap();
        assert_eq!(legacy.player_limit, 8);
        assert_eq!(legacy.starts.keys().copied().collect::<Vec<_>>(), [0, 7]);
        let extended =
            extract(b"[Waypoints]\n31=2002\n32=3003\n[Basic]\nMaxPlayers=32\nMaxPlayer=32\n")
                .unwrap();
        assert_eq!(extended.player_limit, 32);
        assert_eq!(extended.starts.keys().copied().collect::<Vec<_>>(), [31]);
        for input in [
            "[Basic]\nMaxPlayer=0\n",
            "[Basic]\nMaxPlayer=33\n",
            "[Basic]\nMaxPlayer=bad\n",
            "[Basic]\nMaxPlayer=2\nMaxPlayers=3\n",
            "[Basic]\nMaxPlayer=2\nmaxplayer=2\n",
        ] {
            assert!(extract(input.as_bytes()).is_err(), "accepted {input}");
        }
    }
}
