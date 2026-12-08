// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional bounded software mixer and native audio output.

use crate::presentation::audio::{AudioBatch, AudioChannel, AudioConfig, AudioControl};
#[cfg(feature = "window")]
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use engine_assets::{
    ArchiveSource, DirectorySource,
    audio::{AudioClip, decode_aud, decode_bag, decode_music_wav, decode_wav},
    mix_archive::MixArchive,
};
use std::{
    cell::OnceCell,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
        mpsc::{self, SyncSender},
    },
};

const CACHE_BYTES: usize = 32 * 1024 * 1024;
const BAG_BYTES: usize = 256 * 1024 * 1024;
const WAVE_BYTES: usize = 16 * 1024 * 1024;
const VOICES: usize = 256;

type ClipBank = Vec<Vec<Option<Arc<AudioClip>>>>;

#[derive(Clone, Copy)]
struct Request {
    sound: usize,
    variant: usize,
    all: bool,
    channel: AudioChannel,
}

struct Voice {
    request: Request,
    current: usize,
    position: u64,
}

struct Mixer {
    voices: Vec<Voice>,
    clips: Arc<ClipBank>,
    sample_rate: u64,
    levels: Arc<[AtomicU8; 3]>,
}

impl Mixer {
    fn with_levels(clips: Arc<ClipBank>, sample_rate: u32, levels: Arc<[AtomicU8; 3]>) -> Self {
        Self {
            voices: Vec::with_capacity(VOICES),
            clips,
            sample_rate: u64::from(sample_rate),
            levels,
        }
    }

    #[cfg(test)]
    fn new(clips: Arc<ClipBank>, sample_rate: u32) -> Self {
        Self::with_levels(
            clips,
            sample_rate,
            Arc::new([AtomicU8::new(100), AtomicU8::new(100), AtomicU8::new(100)]),
        )
    }

    fn start(&mut self, request: Request) {
        if self
            .clips
            .get(request.sound)
            .and_then(|clips| clips.get(request.variant))
            .is_some_and(Option::is_some)
            && self.voices.len() < VOICES
            && (request.channel != AudioChannel::Eva
                || !self
                    .voices
                    .iter()
                    .any(|voice| voice.request.channel == AudioChannel::Eva))
        {
            self.voices.push(Voice {
                request,
                current: request.variant,
                position: 0,
            });
        }
    }

    fn next_frame(&mut self) -> [i16; 2] {
        let mut output = [0i32; 2];
        for voice in &mut self.voices {
            let Some(variants) = self.clips.get(voice.request.sound) else {
                continue;
            };
            loop {
                let Some(clip) = variants.get(voice.current).and_then(Option::as_ref) else {
                    if voice.request.all && voice.current + 1 < variants.len() {
                        voice.current += 1;
                        voice.position = 0;
                        continue;
                    }
                    voice.current = variants.len();
                    break;
                };
                let channels = usize::from(clip.channels);
                let index = (voice.position / self.sample_rate) as usize;
                if index >= clip.samples.len() / channels {
                    if voice.request.all && voice.current + 1 < variants.len() {
                        voice.current += 1;
                        voice.position = 0;
                        continue;
                    }
                    voice.current = variants.len();
                    break;
                }
                let left = clip.samples[index * channels];
                let right = if channels == 2 {
                    clip.samples[index * channels + 1]
                } else {
                    left
                };
                let channel = channel_index(voice.request.channel);
                let level = i32::from(self.levels[channel].load(Ordering::Relaxed));
                output[0] += i32::from(left) * level / 100;
                output[1] += i32::from(right) * level / 100;
                voice.position += u64::from(clip.sample_rate);
                if voice.position / self.sample_rate >= (clip.samples.len() / channels) as u64
                    && (!voice.request.all
                        || !variants[voice.current + 1..]
                            .iter()
                            .any(|clip| clip.as_ref().is_some_and(|clip| !clip.samples.is_empty())))
                {
                    voice.current = variants.len();
                }
                break;
            }
        }
        self.voices
            .retain(|voice| voice.current < self.clips[voice.request.sound].len());
        output.map(|sample| sample.clamp(-32768, 32767) as i16)
    }
}

fn valid_asset_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(['\\', ':', '\0'])
        && name
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Owns decoded samples and at most one optional output stream.
pub struct AudioPlayer {
    clips: Arc<ClipBank>,
    controls: Vec<AudioControl>,
    channels: Vec<AudioChannel>,
    sender: Option<SyncSender<Request>>,
    stream: Option<cpal::Stream>,
    attempted: bool,
    levels: Arc<[AtomicU8; 3]>,
}

fn channel_index(channel: AudioChannel) -> usize {
    match channel {
        AudioChannel::Effect => 0,
        AudioChannel::Eva => 1,
        AudioChannel::Music => 2,
    }
}

impl AudioPlayer {
    /// Preload assets. Missing, malformed or oversized files are silent.
    pub fn new(base: &Path, source: &impl ArchiveSource, config: &AudioConfig) -> Self {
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
        let mut used = 0usize;
        let mut cache = std::collections::BTreeMap::<(String, bool), Option<Arc<AudioClip>>>::new();
        let clips = config
            .sounds
            .iter()
            .map(|sound| {
                sound
                    .variants
                    .iter()
                    .map(|name| {
                        if !valid_asset_name(name) {
                            return None;
                        }
                        let key = name.to_ascii_lowercase();
                        let is_music = sound.channel == AudioChannel::Music;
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
                            let size = clip.samples.len().checked_mul(2)?;
                            if size > CACHE_BYTES.saturating_sub(used) {
                                return None;
                            }
                            used += size;
                            Some(Arc::new(clip))
                        });
                        cache.insert(cache_key, value.clone());
                        value
                    })
                    .collect()
            })
            .collect();
        Self {
            clips: Arc::new(clips),
            channels: config.sounds.iter().map(|sound| sound.channel).collect(),
            controls: config.sounds.iter().map(|sound| sound.control).collect(),
            sender: None,
            stream: None,
            attempted: false,
            levels: Arc::new([AtomicU8::new(100), AtomicU8::new(100), AtomicU8::new(100)]),
        }
    }

    /// Set a channel's output level, including currently playing voices.
    pub fn set_volume(&mut self, channel: AudioChannel, percent: u8) {
        let index = channel_index(channel);
        self.levels[index].store(percent.min(100), Ordering::Relaxed);
    }

    /// Start the optional configured music track once when opening a session.
    pub fn start_music(&mut self, config: &AudioConfig) {
        if let Some(sound) = config.startup_music {
            self.submit(&AudioBatch {
                starts: vec![crate::presentation::audio::AudioStart {
                    trigger: engine_render_proto::fx::AudioTrigger {
                        frame: 0,
                        sequence: 0,
                        sound,
                        position: engine_render_proto::fx::Point { x: 0, y: 0, z: 0 },
                    },
                    start_frame: 0,
                }],
                dropped: 0,
            });
        }
    }

    /// Number of configured sounds with a decoded sample.
    pub fn decoded_count(&self) -> usize {
        self.clips
            .iter()
            .flatten()
            .filter(|clip| clip.is_some())
            .count()
    }

    /// Queue admitted starts without blocking the presentation thread.
    pub fn submit(&mut self, batch: &AudioBatch) {
        if !self.attempted
            && batch.starts.iter().any(|start| {
                self.clips
                    .get(start.trigger.sound as usize)
                    .is_some_and(|clips| clips.iter().any(Option::is_some))
            })
        {
            self.open();
        }
        if let Some(sender) = &self.sender {
            for start in &batch.starts {
                let index = start.trigger.sound as usize;
                if let (Some(clips), Some(channel), Some(control)) = (
                    self.clips.get(index),
                    self.channels.get(index),
                    self.controls.get(index),
                ) {
                    let variant = match control {
                        AudioControl::All => clips.iter().position(Option::is_some),
                        AudioControl::Random if !clips.is_empty() => {
                            let key = start.trigger.frame.wrapping_mul(0x9e3779b97f4a7c15)
                                ^ u64::from(start.trigger.sequence)
                                    .wrapping_mul(0xbf58476d1ce4e5b9)
                                ^ u64::from(start.trigger.sound);
                            let index = (key ^ (key >> 30)) as usize % clips.len();
                            clips[index].as_ref().map(|_| index)
                        }
                        AudioControl::Random => None,
                    };
                    if let Some(variant) = variant {
                        let _ = sender.try_send(Request {
                            sound: index,
                            variant,
                            all: *control == AudioControl::All,
                            channel: *channel,
                        });
                    }
                }
            }
        }
    }

    fn open(&mut self) {
        let levels = self.levels.clone();
        self.open_with(|clips| open_default(clips, levels));
    }

    fn open_with(
        &mut self,
        open: impl FnOnce(Arc<ClipBank>) -> Option<(SyncSender<Request>, cpal::Stream)>,
    ) {
        self.attempted = true;
        if let Some((sender, stream)) = open(self.clips.clone()) {
            self.sender = Some(sender);
            self.stream = Some(stream);
        }
    }
}

fn open_default(
    clips: Arc<ClipBank>,
    levels: Arc<[AtomicU8; 3]>,
) -> Option<(SyncSender<Request>, cpal::Stream)> {
    let device = cpal::default_host().default_output_device()?;
    let supported = device.default_output_config().ok()?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    if config.channels == 0 || config.sample_rate == 0 {
        return None;
    }
    let (sender, receiver) = mpsc::sync_channel::<Request>(VOICES);
    let mixer = Mixer::with_levels(clips, config.sample_rate, levels);
    let stream = match format {
        cpal::SampleFormat::I8 => output_stream::<i8>(&device, &config, mixer, receiver),
        cpal::SampleFormat::I16 => output_stream::<i16>(&device, &config, mixer, receiver),
        cpal::SampleFormat::I24 => output_stream::<cpal::I24>(&device, &config, mixer, receiver),
        cpal::SampleFormat::I32 => output_stream::<i32>(&device, &config, mixer, receiver),
        cpal::SampleFormat::I64 => output_stream::<i64>(&device, &config, mixer, receiver),
        cpal::SampleFormat::U8 => output_stream::<u8>(&device, &config, mixer, receiver),
        cpal::SampleFormat::U16 => output_stream::<u16>(&device, &config, mixer, receiver),
        cpal::SampleFormat::U24 => output_stream::<cpal::U24>(&device, &config, mixer, receiver),
        cpal::SampleFormat::U32 => output_stream::<u32>(&device, &config, mixer, receiver),
        cpal::SampleFormat::U64 => output_stream::<u64>(&device, &config, mixer, receiver),
        cpal::SampleFormat::F32 => output_stream::<f32>(&device, &config, mixer, receiver),
        cpal::SampleFormat::F64 => output_stream::<f64>(&device, &config, mixer, receiver),
        _ => None,
    };
    let stream = stream?;
    stream.play().ok()?;
    Some((sender, stream))
}

fn output_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut mixer: Mixer,
    receiver: mpsc::Receiver<Request>,
) -> Option<cpal::Stream>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    let channels = usize::from(config.channels);
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                for _ in 0..VOICES {
                    let Ok(request) = receiver.try_recv() else {
                        break;
                    };
                    mixer.start(request);
                }
                write_output(data, channels, &mut mixer);
            },
            |_| {},
            None,
        )
        .ok()
}

fn write_output<T: cpal::Sample + cpal::FromSample<f32>>(
    data: &mut [T],
    channels: usize,
    mixer: &mut Mixer,
) {
    for frame in data.chunks_mut(channels) {
        let [left, right] = mixer.next_frame();
        for (channel, sample) in frame.iter_mut().enumerate() {
            let value = if channels == 1 {
                (i32::from(left) + i32::from(right)) as f32 / 65536.0
            } else if channel == 0 {
                f32::from(left) / 32768.0
            } else if channel == 1 {
                f32::from(right) / 32768.0
            } else {
                0.0
            };
            *sample = T::from_sample(value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct AudioSource;

    impl ArchiveSource for AudioSource {
        fn read(
            &self,
            name: &str,
            _max_bytes: usize,
        ) -> Result<Option<engine_assets::SharedBytes>, engine_assets::AssetError> {
            let bytes = match name {
                "tone.aud" | "named.aud" | "priority.aud" => {
                    let mut aud = Vec::new();
                    aud.extend(22050_u16.to_le_bytes());
                    aud.extend(9_u32.to_le_bytes());
                    aud.extend(4_u32.to_le_bytes());
                    aud.extend([2, 99]);
                    aud.extend(1_u16.to_le_bytes());
                    aud.extend(4_u16.to_le_bytes());
                    aud.extend(0x0000_deaf_u32.to_le_bytes());
                    aud.push(0x11);
                    aud
                }
                "priority" => {
                    let mut wav = Vec::new();
                    wav.extend(b"RIFF");
                    wav.extend(38_u32.to_le_bytes());
                    wav.extend(b"WAVEfmt ");
                    wav.extend(16_u32.to_le_bytes());
                    wav.extend(1_u16.to_le_bytes());
                    wav.extend(1_u16.to_le_bytes());
                    wav.extend(22050_u32.to_le_bytes());
                    wav.extend(44100_u32.to_le_bytes());
                    wav.extend(2_u16.to_le_bytes());
                    wav.extend(16_u16.to_le_bytes());
                    wav.extend(b"data");
                    wav.extend(2_u32.to_le_bytes());
                    wav.extend(123_i16.to_le_bytes());
                    wav
                }
                _ => return Ok(None),
            };
            Ok(Some(engine_assets::SharedBytes::from(Arc::<[u8]>::from(
                bytes,
            ))))
        }
    }

    #[test]
    fn aud_assets_are_preloaded_without_a_device_and_wav_keeps_precedence() {
        let symbols = engine_schema::compile_ini("rules.ini", "").unwrap().symbols;
        let ini = "[Sound:Tone]\nAsset=tone\nDuration=1\n\
                   [Sound:Named]\nAsset=named.aud\nDuration=1\n\
                   [Sound:Priority]\nAsset=priority\nDuration=1\n";
        let config = AudioConfig::compile("audio.ini", ini, &symbols).unwrap();
        let player = AudioPlayer::new(Path::new(""), &AudioSource, &config);
        assert_eq!(player.decoded_count(), 3);
        assert!(!player.attempted);
        for (index, sound) in config.sounds.iter().enumerate() {
            let sample = player.clips[index][0].as_ref().unwrap().samples[0];
            if sound.asset == "priority" {
                assert_eq!(sample, 123);
            } else {
                assert_eq!(sample, 1);
            }
        }
    }

    #[test]
    fn retail_music_archive_is_decoded_when_assets_are_available() {
        let Some(root) = std::env::var_os("VERA_ASSET_ROOT") else {
            return;
        };
        let source = DirectorySource::open(&root).unwrap();
        let symbols = engine_schema::compile_ini("rules.ini", "").unwrap().symbols;
        let config = AudioConfig::compile("audio.ini", "[Audio]\nStartupMusic=Track\n[Sound:Track]\nAsset=grinder.wav\nChannel=Music\nDuration=1\n", &symbols).unwrap();
        let player = AudioPlayer::new(Path::new(""), &source, &config);
        assert_eq!(player.decoded_count(), 1);
        assert!(player.clips[0][0].as_ref().unwrap().samples.len() > 4 * 1024 * 1024);
    }

    fn clip(rate: u32, channels: u16, samples: &[i16]) -> Arc<AudioClip> {
        Arc::new(AudioClip {
            sample_rate: rate,
            channels,
            samples: samples.to_vec(),
        })
    }
    fn request(sound: usize, variant: usize, all: bool, eva: bool) -> Request {
        Request {
            sound,
            variant,
            all,
            channel: if eva {
                AudioChannel::Eva
            } else {
                AudioChannel::Effect
            },
        }
    }
    #[test]
    fn mixer_overlaps_clamps_and_releases() {
        let bank = Arc::new(vec![vec![Some(clip(48000, 1, &[20000]))]]);
        let mut mixer = Mixer::new(bank, 48000);
        mixer.start(request(0, 0, false, false));
        mixer.start(request(0, 0, false, false));
        assert_eq!(mixer.next_frame(), [i16::MAX; 2]);
        assert!(mixer.voices.is_empty());
        mixer.start(request(0, 0, false, true));
        mixer.start(request(0, 0, false, true));
        assert_eq!(mixer.voices.len(), 1);
    }

    #[test]
    fn channel_levels_change_active_voices_independently() {
        let bank = Arc::new(vec![vec![Some(clip(48000, 1, &[1000, 1000, 1000]))]]);
        let mut mixer = Mixer::new(bank, 48000);
        mixer.start(request(0, 0, false, false));
        mixer.start(request(0, 0, false, true));
        assert_eq!(mixer.next_frame(), [2000, 2000]);
        mixer.levels[0].store(50, Ordering::Relaxed);
        mixer.levels[1].store(0, Ordering::Relaxed);
        assert_eq!(mixer.next_frame(), [500, 500]);
        mixer.levels[1].store(100, Ordering::Relaxed);
        assert_eq!(mixer.next_frame(), [1500, 1500]);
    }

    #[test]
    fn music_volume_is_independent_of_effect_and_eva() {
        let bank = Arc::new(vec![vec![Some(clip(48000, 1, &[1000, 1000]))]]);
        let mut mixer = Mixer::new(bank, 48000);
        mixer.start(request(0, 0, false, false));
        mixer.start(request(0, 0, false, true));
        mixer.start(Request {
            sound: 0,
            variant: 0,
            all: false,
            channel: AudioChannel::Music,
        });
        mixer.levels[0].store(20, Ordering::Relaxed);
        mixer.levels[1].store(30, Ordering::Relaxed);
        mixer.levels[2].store(40, Ordering::Relaxed);
        assert_eq!(mixer.next_frame(), [900, 900]);
        mixer.levels[2].store(0, Ordering::Relaxed);
        assert_eq!(mixer.next_frame(), [500, 500]);
    }

    #[test]
    fn all_variants_play_in_order_on_one_eva_voice() {
        let bank = Arc::new(vec![vec![
            Some(clip(48000, 1, &[100])),
            None,
            Some(clip(48000, 1, &[200])),
        ]]);
        let mut mixer = Mixer::new(bank, 48000);
        mixer.start(request(0, 0, true, true));
        assert_eq!(mixer.next_frame(), [100, 100]);
        assert_eq!(mixer.next_frame(), [200, 200]);
        assert!(mixer.voices.is_empty());
    }

    #[test]
    fn device_rate_channels_and_sample_formats_are_converted() {
        let bank = Arc::new(vec![vec![Some(clip(
            24000,
            2,
            &[16384, -16384, 8192, -8192],
        ))]]);
        let mut mixer = Mixer::new(bank.clone(), 48000);
        mixer.start(request(0, 0, false, false));
        let mut stereo = [0.0f32; 8];
        write_output(&mut stereo, 2, &mut mixer);
        assert_eq!(stereo, [0.5, -0.5, 0.5, -0.5, 0.25, -0.25, 0.25, -0.25]);
        let mut mono_mixer = Mixer::new(bank.clone(), 48000);
        mono_mixer.start(request(0, 0, false, false));
        let mut mono = [0u16; 1];
        write_output(&mut mono, 1, &mut mono_mixer);
        assert_eq!(mono, [32768]);
        let mut surround_mixer = Mixer::new(bank, 48000);
        surround_mixer.start(request(0, 0, false, false));
        let mut surround = [0i16; 4];
        write_output(&mut surround, 4, &mut surround_mixer);
        assert_eq!(surround, [16384, -16384, 0, 0]);
    }

    #[test]
    fn unavailable_device_is_silent_and_not_retried() {
        let mut player = AudioPlayer {
            clips: Arc::new(vec![]),
            controls: vec![],
            channels: vec![],
            sender: None,
            stream: None,
            attempted: false,
            levels: Arc::new([AtomicU8::new(100), AtomicU8::new(100), AtomicU8::new(100)]),
        };
        player.open_with(|_| None);
        assert!(player.attempted);
        assert!(player.sender.is_none());
        assert!(player.stream.is_none());
        player.submit(&AudioBatch::default());
    }

    #[test]
    fn logical_asset_names_cannot_escape_the_root() {
        for bad in ["", "/x", "../x", "a/../x", "a//x", "C:x", "a\\x"] {
            assert!(!valid_asset_name(bad));
        }
        assert!(valid_asset_name("audio/voice.wav"));
    }
}
