// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
//! Extract the typed rule layer and playable starting cells from captured map bytes.
use engine_map::CellCoord;
use std::collections::{BTreeMap, BTreeSet};
use std::io;

/// In maps without a declared capacity, use the traditional eight start indices.
const LEGACY_START_LIMIT: usize = 8;
const MAX_PLAYERS: usize = engine_sim::MAX_PLAYERS as usize;

pub struct MapParts {
    pub typed_layer: String,
    pub starts: BTreeMap<usize, CellCoord>,
    pub player_limit: usize,
    /// Map filter metadata only. Never interpret mode-specific legacy rules.
    pub supports_standard: bool,
}

impl MapParts {
    pub(crate) fn validate_room(&self, config: &super::MatchConfig) -> io::Result<()> {
        if !self.supports_standard {
            return Err(io::Error::other(
                "map does not allow the standard map category",
            ));
        }
        if config.players.len() > self.player_limit {
            return Err(io::Error::other(format!(
                "map allows {} players, launch has {}",
                self.player_limit,
                config.players.len()
            )));
        }
        config.mode.validate(&config.players)
    }

    /// Reserve all explicitly occupied waypoints before choosing automatic
    /// starts. The first automatic choice is seeded unless a point is fixed.
    /// Later choices maximize the sum of integral distances to occupied cells.
    pub(crate) fn starting_cells(
        &self,
        config: &super::MatchConfig,
        eligible: impl Fn(CellCoord) -> bool,
    ) -> io::Result<Vec<CellCoord>> {
        let mut used = BTreeSet::new();
        for start in config.players.iter().filter_map(|p| p.start) {
            if start >= self.player_limit {
                return Err(io::Error::other(format!(
                    "starting waypoint {start} exceeds map player range 0..{}",
                    self.player_limit
                )));
            }
            let cell = *self
                .starts
                .get(&start)
                .ok_or_else(|| io::Error::other(format!("missing starting waypoint {start}")))?;
            if !eligible(cell) || !used.insert(cell) {
                return Err(io::Error::other(format!(
                    "starting waypoint {start} is blocked, outside the map, or duplicated"
                )));
            }
        }
        let mut available = Vec::with_capacity(self.starts.len());
        for (&index, &cell) in &self.starts {
            if index < self.player_limit
                && !used.contains(&cell)
                && !available.contains(&cell)
                && eligible(cell)
            {
                available.push(cell);
            }
        }
        let mut starts = Vec::with_capacity(config.players.len());
        for player in &config.players {
            if let Some(start) = player.start {
                starts.push(self.starts[&start]);
                continue;
            }
            if available.is_empty() {
                return Err(io::Error::other("not enough playable starting waypoints"));
            }
            let index = if used.is_empty() {
                (engine_math::mix_u64(u64::from(config.seed)) % available.len() as u64) as usize
            } else {
                let distance = |a: CellCoord, b: CellCoord| {
                    let dx = u64::from(a.x.abs_diff(b.x));
                    let dy = u64::from(a.y.abs_diff(b.y));
                    (dx * dx + dy * dy).isqrt()
                };
                // Both actual map axes are at most 512 cells. In ties, the
                // earliest remaining waypoint wins, regardless of player id.
                (0..available.len())
                    .rev()
                    .max_by_key(|&index| {
                        used.iter()
                            .map(|&other| distance(available[index], other))
                            .sum::<u64>()
                    })
                    .expect("nonempty candidate list")
            };
            let cell = available.remove(index);
            used.insert(cell);
            starts.push(cell);
        }
        Ok(starts)
    }
}

pub fn extract(bytes: &[u8]) -> io::Result<MapParts> {
    let text = String::from_utf8_lossy(bytes);
    let mut layer = String::new();
    let mut waypoint_rows = Vec::new();
    let mut capacity = None;
    let mut standard = None;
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
            if key.eq_ignore_ascii_case("GameMode") {
                if standard.is_some() {
                    return Err(io::Error::other("spawn map [Basic] duplicate GameMode"));
                }
                standard = Some(
                    value.trim().is_empty()
                        || value
                            .split(',')
                            .any(|mode| mode.trim().eq_ignore_ascii_case("standard")),
                );
            }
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
        supports_standard: standard.unwrap_or(true),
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
