// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared, device-independent preload for the client and offline checks.
use crate::presentation::audio::{AudioChannel, AudioConfig};
use engine_assets::{
    ArchiveSource, DirectorySource,
    audio::{AudioClip, decode_aud, decode_bag, decode_music_wav, decode_wav},
    mix_archive::MixArchive,
};
use std::{cell::OnceCell, path::Path, sync::Arc};
// Music cannot evict gameplay voices. Limit decoded stereo PCM independently.
const MUSIC_BYTES: usize = 96 * 1024 * 1024;
const BAG_BYTES: usize = 256 * 1024 * 1024;
const WAVE_BYTES: usize = 16 * 1024 * 1024;
pub(super) type ClipBank = Vec<Vec<Option<Arc<AudioClip>>>>;
pub(super) fn valid_asset_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(['\\', ':', '\0'])
        && name
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

pub(super) fn preload(base: &Path, source: &impl ArchiveSource, config: &AudioConfig) -> ClipBank {
    let local = DirectorySource::open(base).ok();
    let locale = OnceCell::new();
    let themes = OnceCell::new();
    let theme_archives = || {
        themes.get_or_init(|| {
            ["thememd.mix", "theme.mix"]
                .into_iter()
                .filter_map(|name| {
                    MixArchive::from_shared(source.read(name, BAG_BYTES).ok().flatten()?).ok()
                })
                .collect::<Vec<_>>()
        })
    };
    let language_archives = || {
        locale.get_or_init(|| {
            ["langmd.mix", "language.mix"]
                .into_iter()
                .filter_map(|name| {
                    MixArchive::from_shared(source.read(name, BAG_BYTES).ok().flatten()?).ok()
                })
                .collect::<Vec<_>>()
        })
    };
    let mix = ["audiomd.mix", "audio.mix"]
        .into_iter()
        .find_map(|name| {
            source
                .read(name, BAG_BYTES)
                .ok()
                .flatten()
                .and_then(|data| MixArchive::from_shared(data).ok())
        })
        .or_else(|| {
            language_archives().iter().find_map(|archive| {
                ["audiomd.mix", "audio.mix"].into_iter().find_map(|name| {
                    MixArchive::from_shared(archive.read(name, BAG_BYTES).ok().flatten()?).ok()
                })
            })
        });
    // The index and payload must come from the same source.
    let pair = |archive: &dyn ArchiveSource| {
        Some((
            archive.read("audio.idx", 4 * 1024 * 1024).ok().flatten()?,
            archive.read("audio.bag", BAG_BYTES).ok().flatten()?,
        ))
    };
    let pair = pair(source).or_else(|| mix.as_ref().and_then(|archive| pair(archive)));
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
                        // DirectorySource validates logical names and rejects traversal and links.
                        let decoded = local
                            .as_ref()
                            .and_then(|dir| dir.read(name, WAVE_BYTES).ok().flatten())
                            .or_else(|| source.read(name, WAVE_BYTES).ok().flatten())
                            .or_else(|| {
                                mix.as_ref()
                                    .and_then(|m| m.read(name, WAVE_BYTES).ok().flatten())
                            })
                            .and_then(|data| decode_wave(&data).ok())
                            .or_else(|| {
                                if name.contains(['/', '\\', ':']) || name == "." || name == ".." {
                                    return None;
                                }
                                let (idx, bag) = pair.as_ref()?;
                                decode_bag(idx, bag, name).ok().flatten()
                            })
                            .or_else(|| {
                                let wave = if key.ends_with(".wav") {
                                    name.to_owned()
                                } else {
                                    format!("{name}.wav")
                                };
                                mix.iter()
                                    .chain(language_archives())
                                    .find_map(|archive| {
                                        archive.read(&wave, WAVE_BYTES).ok().flatten()
                                    })
                                    .and_then(|data| decode_wave(&data).ok())
                            })
                            .or_else(|| {
                                if !is_music {
                                    return None;
                                }
                                let wave = if key.ends_with(".wav") {
                                    name.to_owned()
                                } else {
                                    format!("{name}.wav")
                                };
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
                                        mix.iter()
                                            .chain(language_archives())
                                            .find_map(|m| decode(m))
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
