// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared, device-independent preload for the client and offline checks.
use crate::presentation::audio::{AudioChannel, AudioConfig};
use engine_assets::{
    ArchiveSource, DirectorySource,
    audio::{AudioClip, decode_aud, decode_bag, decode_music_wav, decode_wav},
};
use std::{cell::OnceCell, path::Path, sync::Arc};
// Music cannot evict gameplay voices. Limit decoded stereo PCM independently.
const MUSIC_BYTES: usize = 96 * 1024 * 1024;
const BAG_BYTES: usize = 256 * 1024 * 1024;
const WAVE_BYTES: usize = 16 * 1024 * 1024;
pub(super) type ClipBank = Vec<Vec<Option<Arc<AudioClip>>>>;
pub(super) fn valid_asset_name(name: &str) -> bool {
    engine_assets::archive_source::validate_name(name).is_ok()
}

pub(super) fn preload(base: &Path, source: &impl ArchiveSource, config: &AudioConfig) -> ClipBank {
    let local = DirectorySource::open(base).ok();
    let locale = OnceCell::new();
    let themes = OnceCell::new();
    let open = |name: &str| source.open_mix(name, BAG_BYTES).ok().flatten();
    let theme_archives = || {
        themes.get_or_init(|| {
            ["thememd.mix", "theme.mix"]
                .into_iter()
                .filter_map(open)
                .collect::<Vec<_>>()
        })
    };
    let language_archives = || {
        locale.get_or_init(|| {
            ["langmd.mix", "language.mix"]
                .into_iter()
                .filter_map(open)
                .collect::<Vec<_>>()
        })
    };
    let audio_names = ["audiomd.mix", "audio.mix"];
    let mut mixes = audio_names.into_iter().filter_map(open).collect::<Vec<_>>();
    // Incomplete pairs cannot shadow a complete lower-priority bank.
    let pair_in = |layer: &dyn ArchiveSource| {
        layer
            .read_pair(("audio.idx", 4 * 1024 * 1024), ("audio.bag", BAG_BYTES))
            .ok()
            .flatten()
    };
    let mut pair = local
        .as_ref()
        .and_then(|dir| pair_in(dir))
        .or_else(|| pair_in(source))
        .or_else(|| mixes.iter().find_map(|mix| pair_in(mix.as_ref())));
    if pair.is_none() || mixes.is_empty() {
        'banks: for language in ["langmd.mix", "language.mix"] {
            for name in audio_names {
                if let Ok(Some(mix)) = source.open_child_mix(language, name, BAG_BYTES) {
                    pair = pair.or_else(|| pair_in(mix.as_ref()));
                    mixes.push(mix);
                    if pair.is_some() {
                        break 'banks;
                    }
                }
            }
        }
    }
    let sample_budget = usize::from(config.sample_cache_mib) * 1024 * 1024;
    let mut used = 0usize;
    let mut music_used = 0usize;
    let mut cache = std::collections::BTreeMap::<(String, bool), Option<Arc<AudioClip>>>::new();
    config
            .sounds
            .iter()
            .map(|sound| {
                sound
                    .variants
                    .iter()
                    .map(|name| {
                        let is_music = sound.channel == AudioChannel::Music;
                        if !valid_asset_name(name) {
                            if is_music {
                                eprintln!("Skipping music track with invalid asset name");
                            }
                            return None;
                        }
                        let key = name.to_ascii_lowercase();
                        let cache_key = (key.clone(), is_music);
                        if let Some(value) = cache.get(&cache_key) {
                            return value.clone();
                        }
                        let decode_wave = |data: &[u8]| {
                            if is_music {
                                decode_music_wav(data)
                            } else {
                                decode_wav(data)
                            }
                        };
                        // An author may override a named bank sample with a loose WAV.
                        let wave = if key.ends_with(".wav") {name.to_owned()} else {format!("{name}.wav")};
                        let sample = |layer:&dyn ArchiveSource| {
                            layer.read(name,WAVE_BYTES).ok().flatten().or_else(||
                                (wave!=*name).then(||layer.read(&wave,WAVE_BYTES).ok().flatten()).flatten())
                        };
                        let decoded = local.as_ref().and_then(|dir|sample(dir))
                            .or_else(|| sample(source))
                            .or_else(||mixes.iter().find_map(|mix|sample(mix.as_ref())))
                            .and_then(|data|decode_wave(&data).ok())
                            .or_else(|| {
                                if name.contains(['/', '\\', ':']) || name == "." || name == ".." {
                                    return None;
                                }
                                let (idx, bag) = pair.as_ref()?;
                                decode_bag(idx, bag, name).ok().flatten()
                            })
                            .or_else(|| {
                                language_archives().iter()
                                    .find_map(|archive| {
                                        archive.read(&wave, WAVE_BYTES).ok().flatten()
                                    })
                                    .and_then(|data| decode_wave(&data).ok())
                            })
                            .or_else(|| {
                                if !is_music {
                                    return None;
                                }
                                theme_archives()
                                    .iter()
                                    .find_map(|archive| {
                                        archive.read(&wave, WAVE_BYTES).ok().flatten()
                                    })
                                    .and_then(|data| decode_music_wav(&data).ok())
                            })
                            .or_else(|| {
                                let aud = if key.ends_with(".aud") {
                                    name.to_owned()
                                } else if key.ends_with(".wav") {
                                    format!("{}.aud", &name[..name.len() - 4])
                                } else {
                                    format!("{name}.aud")
                                };
                                let decode = |source: &dyn ArchiveSource| {
                                    source
                                        .read(&aud, WAVE_BYTES)
                                        .ok()
                                        .flatten()
                                        .and_then(|data| decode_aud(&data).ok())
                                };
                                local
                                    .as_ref()
                                    .and_then(|dir| decode(dir))
                                    .or_else(|| decode(source))
                                    .or_else(|| {
                                        mixes.iter()
                                            .chain(language_archives())
                                            .find_map(|m| decode(m.as_ref()))
                                    })
                            });
                        let value = decoded.and_then(|clip| {
                            if clip.samples.is_empty() {
                                return None;
                            }
                            let size = clip.samples.len().checked_mul(2)?;
                            let (budget, total) = if is_music {
                                (MUSIC_BYTES, &mut music_used)
                            } else {
                                (sample_budget, &mut used)
                            };
                            if size > budget.saturating_sub(*total) {
                                return None;
                            }
                            *total += size;
                            Some(Arc::new(clip))
                        });
                        if is_music && value.is_none() {
                            eprintln!("Music track {name} unavailable (missing, invalid or over budget), skipping");
                        }
                        cache.insert(cache_key, value.clone());
                        value
                    })
                    .collect()
            })
            .collect()
}
/// Return samples unavailable to the actual playback cache, without opening a device.
pub fn unavailable(base: &Path, source: &impl ArchiveSource, config: &AudioConfig) -> Vec<String> {
    let clips = preload(base, source, config);
    config
        .sounds
        .iter()
        .zip(clips)
        .flat_map(|(sound, clips)| {
            sound
                .variants
                .iter()
                .zip(clips)
                .filter(|(_, clip)| clip.is_none())
                .map(|(name, _)| name.clone())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::retail::{
        fixtures::{TempDir, empty_install, mix},
        open_visual_sources,
    };

    fn index() -> Vec<u8> {
        let mut bytes = b"GABA".to_vec();
        bytes.extend(1u32.to_le_bytes());
        bytes.extend(1u32.to_le_bytes());
        bytes.extend(b"tone");
        bytes.resize(28, 0);
        for field in [0u32, 2, 22050, 4] {
            bytes.extend(field.to_le_bytes());
        }
        bytes
    }

    fn wave(sample: i16) -> Vec<u8> {
        let mut bytes = b"RIFF".to_vec();
        bytes.extend(38u32.to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16u32.to_le_bytes());
        for v in [1u16, 1] {
            bytes.extend(v.to_le_bytes());
        }
        for v in [22050u32, 44100] {
            bytes.extend(v.to_le_bytes());
        }
        for v in [2u16, 16] {
            bytes.extend(v.to_le_bytes());
        }
        bytes.extend(b"data");
        bytes.extend(2u32.to_le_bytes());
        bytes.extend(sample.to_le_bytes());
        bytes
    }

    #[test]
    fn separate_mounts_never_form_one_bank_and_loose_wave_can_override_it() {
        let install = empty_install();
        let pack = TempDir::new();
        let empty = TempDir::new();
        std::fs::create_dir(pack.0.join("assets")).unwrap();
        let idx = index();
        pack.put("assets/header.mix", &mix(&[("audio.idx", &idx)]));
        pack.put(
            "assets/samples.mix",
            &mix(&[("audio.bag", &123i16.to_le_bytes())]),
        );
        pack.put(
            "assets/both.mix",
            &mix(&[("audio.idx", &idx), ("audio.bag", &456i16.to_le_bytes())]),
        );
        pack.put("assets/voice.mix", &mix(&[("tone.wav", &wave(789))]));
        let header = "[Mix:header]\nFile=header.mix\n[Mix:audio]\nFile=samples.mix\n";
        let both = format!("{header}[Mix:complete]\nFile=both.mix\n");
        let mut source = open_visual_sources(&install.0).unwrap();
        let symbols = engine_schema::compile_ini("rules.ini", "").unwrap().symbols;
        let config = AudioConfig::compile(
            "audio.ini",
            "[Sound:Ping]\nAsset=tone\nDuration=1\n",
            &symbols,
        )
        .unwrap();
        let sample = |source: &dyn ArchiveSource| {
            let pair = source
                .read_pair(("audio.idx", 1024), ("audio.bag", 1024))
                .unwrap();
            pair.map(|(index, data)| decode_bag(&index, &data, "tone").unwrap().unwrap().samples[0])
        };
        for (manifest, expected, actual) in [
            (header.to_owned(), None, None),
            (both.clone(), Some(456), Some(456)),
            (
                format!("[Mix:Voice]\nFile=voice.mix\n{both}"),
                Some(456),
                Some(789),
            ),
        ] {
            pack.put("assets.ini", manifest.as_bytes());
            source.mount_pack(&pack.0).unwrap();
            assert_eq!(sample(&source), expected);
            assert_eq!(sample(&source.cameo_source().unwrap()), expected);
            assert_eq!(
                preload(&empty.0, &source, &config)[0][0]
                    .as_ref()
                    .map(|clip| clip.samples[0]),
                actual
            );
        }
        empty.put("tone.wav", &wave(321));
        assert_eq!(
            preload(&empty.0, &source, &config)[0][0]
                .as_ref()
                .unwrap()
                .samples[0],
            321
        );
    }

    #[test]
    fn language_submix_and_base_banks_remain_single_physical_pairs() {
        let install = empty_install();
        install.put("audio.idx", &index());
        install.put("ra2md.mix", &mix(&[("audio.bag", &100i16.to_le_bytes())]));
        let bank = mix(&[
            ("audio.idx", &index()),
            ("audio.bag", &241i16.to_le_bytes()),
        ]);
        install.put("langmd.mix", &mix(&[("audiomd.mix", &bank)]));
        let source = open_visual_sources(&install.0).unwrap();
        assert!(
            source
                .read_pair(("audio.idx", 1024), ("audio.bag", 1024))
                .unwrap()
                .is_none()
        );
        let symbols = engine_schema::compile_ini("rules.ini", "").unwrap().symbols;
        let config = AudioConfig::compile(
            "audio.ini",
            "[Sound:Ping]\nAsset=tone\nDuration=1",
            &symbols,
        )
        .unwrap();
        let clips = preload(&TempDir::new().0, &source, &config);
        assert_eq!(clips[0][0].as_ref().unwrap().samples[0], 241);
    }
}
