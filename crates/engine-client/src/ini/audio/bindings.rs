// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve playlist order and sparse side ranges after all sounds are known.
use super::*;
use crate::presentation::audio::{Playlist, SideVoice};

pub(super) fn playlist(
    source: &str,
    startup: Option<(usize, String)>,
    section: Option<Reader<'_>>,
    definitions: &BTreeMap<String, u32>,
    config: &AudioConfig,
) -> Result<Playlist, IniError> {
    let (section, line, names, repeat) = if let Some(mut reader) = section {
        if startup.is_some() {
            return Err(reader.error(
                reader.section.line,
                "MusicPlaylist conflicts with StartupMusic",
            ));
        }
        let (line, names) = reader.text("Tracks")?;
        let repeat = reader.choice("Loop", true, &[("yes", true), ("no", false)])?;
        reader.finish()?;
        ("MusicPlaylist", line, names, repeat)
    } else if let Some((line, name)) = startup {
        ("Audio", line, name, false)
    } else {
        return Ok(Playlist::default());
    };
    let error = |msg| diagnostic(source, section, line, msg);
    let mut tracks = Vec::new();
    for name in names.split(',').map(str::trim) {
        let id = *definitions
            .get(name)
            .ok_or_else(|| error(format!("unknown sound {name}")))?;
        let sound = &config.sounds[id as usize];
        if sound.channel != AudioChannel::Music || sound.variants.len() != 1 {
            return Err(error(format!(
                "{section} requires one asset per Channel=Music sound"
            )));
        }
        tracks.push(id);
        if tracks.len() > MAX_TRACKS || (section == "Audio" && tracks.len() > 1) {
            return Err(error("too many music tracks".into()));
        }
    }
    Ok(Playlist { tracks, repeat })
}

pub(super) fn side_voices(
    reader: &mut Reader<'_>,
    definitions: &BTreeMap<String, u32>,
    config: &AudioConfig,
    default: u32,
    event: AudioEvent,
) -> Result<Vec<SideVoice>, IniError> {
    let mut voices = Vec::new();
    let keys: Vec<_> = reader
        .section
        .fields
        .keys()
        .filter(|k| k.starts_with("Side."))
        .cloned()
        .collect();
    for key in keys {
        let (line, name) = reader.section.fields.remove(&key).unwrap();
        let sound = *definitions
            .get(&name)
            .ok_or_else(|| reader.error(line, format!("unknown sound {name}")))?;
        if !matches!(
            event,
            AudioEvent::Building
                | AudioEvent::Ready
                | AudioEvent::LowPower
                | AudioEvent::HarvesterUnderAttack
                | AudioEvent::UnitLost
                | AudioEvent::Detected
                | AudioEvent::Victory
                | AudioEvent::Defeat
                | AudioEvent::TagEntered(_)
                | AudioEvent::RemovedBy(_)
                | AudioEvent::BaseUnderAttack
                | AudioEvent::Funds
                | AudioEvent::Select
                | AudioEvent::Move
                | AudioEvent::Attack
        ) || [sound, default]
            .iter()
            .any(|&id| config.sounds[id as usize].channel != AudioChannel::Eva)
        {
            return Err(reader.error(line, "Side overrides require EVA prompt sounds"));
        }
        let number = |v: &str| {
            v.trim()
                .parse::<u32>()
                .map_err(|_| reader.error(line, "invalid Side number"))
        };
        for entry in key[5..].split(',') {
            let (a, b) = entry.split_once("..").unwrap_or((entry, entry));
            let first = number(a)?;
            let last = number(b)?;
            if first > last {
                return Err(reader.error(line, "reversed Side range"));
            }
            voices.push(SideVoice { first, last, sound });
        }
    }
    voices.sort_unstable_by_key(|v| v.first);
    if voices.windows(2).any(|p| p[0].last >= p[1].first) {
        return Err(reader.error(reader.section.line, "overlapping Side bindings"));
    }
    Ok(voices)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render_proto::fx::Point;

    fn compile(text: &str) -> Result<AudioConfig, IniError> {
        let symbols = engine_schema::compile_ini("rules.ini", "").unwrap().symbols;
        AudioConfig::compile("audio.ini", text, &symbols)
    }

    #[test]
    fn playlist_preserves_order_and_rejects_invalid_sources() {
        let sounds = "[Sound:A]\nAsset=a.wav\nDuration=1\nChannel=Music\n[Sound:B]\nChannel=Music\nAsset=b.wav\nDuration=1\n[Sound:C]\nAsset=c.wav\nDuration=1\n";
        let config = compile(&format!(
            "{sounds}[MusicPlaylist]\nTracks=B, A,B\nLoop=no\n"
        ))
        .unwrap();
        assert_eq!(config.playlist.tracks, [1, 0, 1]);
        assert!(!config.playlist.repeat);
        for bad in [
            "[MusicPlaylist]\nTracks=A,,B",
            "[MusicPlaylist]\nTracks=B,C",
            "[MusicPlaylist]\nTracks=X",
            "[Audio]\nStartupMusic=A\n[MusicPlaylist]\nTracks=A",
            "[Audio]\nSpatialRange=0",
            "[Audio]\nPanLimit=100",
            "[MusicPlaylist]\nTracks=B\nLoop=maybe",
        ] {
            assert!(compile(&format!("{sounds}{bad}")).is_err(), "{bad}");
        }
    }

    #[test]
    fn side_ranges_lists_and_errors() {
        let ini = "[Sound:A]\nAsset=a\nChannel=EVA\nDuration=1\n[Sound:B]\nAsset=b\nChannel=EVA\nDuration=1\n[Sound:C]\nAsset=c\nDuration=1\n[Event:Ready]\n";
        let config = compile(&format!("{ini}Sound=A\nSide.0,2..3,4294967295=B\n")).unwrap();
        for (side, expected) in [
            (None, 0),
            (Some(0), 1),
            (Some(1), 0),
            (Some(2), 1),
            (Some(3), 1),
            (Some(4), 0),
            (Some(u32::MAX), 1),
        ] {
            let t = config
                .trigger_for_side(
                    AudioEvent::Ready,
                    Some(7),
                    side,
                    1,
                    0,
                    Point { x: 0, y: 0, z: 0 },
                )
                .unwrap();
            assert_eq!(t.sound, expected);
        }
        for bad in [
            "Side.=",
            "Side.-1=B",
            "Side.1..=B",
            "Side.3..2=B",
            "Side.4294967296=B",
            "Side.1,1=B",
            "Side.1..4=A\nSide.4..5=B",
            "Side.1=A\nSide.1=B",
            "Side.1=C",
            "Side.1=X",
        ] {
            assert!(compile(&format!("{ini}Sound=A\n{bad}")).is_err(), "{bad}");
        }
        assert!(compile(&format!("{ini}Sound=C\nSide.1=A")).is_err());
    }
}
