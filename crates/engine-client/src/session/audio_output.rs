// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional bounded software mixer and native audio output.

mod score;
use crate::presentation::audio::spatial::{self, Listener};
use crate::presentation::audio::{AudioBatch, AudioChannel, AudioConfig, AudioControl};
#[cfg(feature = "window")]
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use engine_assets::{
    ArchiveSource, DirectorySource,
    audio::{AudioClip, decode_aud, decode_bag, decode_music_wav, decode_wav},
    mix_archive::MixArchive,
};
use score::Score;
use std::{
    cell::OnceCell,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc::{self, SyncSender},
    },
};

// Music cannot evict gameplay voices. Limit decoded stereo PCM independently.
const MUSIC_BYTES: usize = 96 * 1024 * 1024;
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
    source: Option<[f32; 2]>,
}

enum Message {
    Start(Request),
    View(Listener),
}

struct Voice {
    request: Request,
    gains: [f32; 2],
    current: usize,
    position: u64,
}

struct Mixer {
    voices: Vec<Voice>,
    clips: Arc<ClipBank>,
    sample_rate: u64,
    levels: Arc<[AtomicU8; 3]>,
    paused: Arc<AtomicBool>,
    score: Score,
    listener: Option<Listener>,
}

impl Mixer {
    fn with_levels(clips: Arc<ClipBank>, sample_rate: u32, levels: Arc<[AtomicU8; 3]>) -> Self {
        Self {
            voices: Vec::with_capacity(VOICES),
            clips,
            sample_rate: u64::from(sample_rate),
            levels,
            paused: Arc::default(),
            score: Score::default(),
            listener: None,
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

    fn update_listener(&mut self, listener: Listener) {
        self.listener = Some(listener);
        self.voices.retain_mut(|voice| {
            let Some(gains) = listener.gains(voice.request.source) else {
                return false;
            };
            voice.gains = gains;
            true
        });
    }

    fn start(&mut self, request: Request) {
        let Some(gains) = self
            .listener
            .map_or(Some([1.; 2]), |l| l.gains(request.source))
        else {
            return;
        };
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
                gains,
                current: request.variant,
                position: 0,
            });
        }
    }

    fn next_frame(&mut self) -> [i16; 2] {
        let mut output = [0i32; 2];
        if self.score.playable() && !self.paused.load(Ordering::Relaxed) {
            let level =
                i32::from(self.levels[channel_index(AudioChannel::Music)].load(Ordering::Relaxed));
            output = self
                .score
                .next(self.sample_rate)
                .map(|s| i32::from(s) * level / 100);
        }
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
                output[0] += (f32::from(left) * voice.gains[0]) as i32 * level / 100;
                output[1] += (f32::from(right) * voice.gains[1]) as i32 * level / 100;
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
    sender: Option<SyncSender<Message>>,
    stream: Option<cpal::Stream>,
    attempted: bool,
    levels: Arc<[AtomicU8; 3]>,
    paused: Arc<AtomicBool>,
    score: Score,
    listener: Option<Listener>,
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
        let mut music_used = 0usize;
        let mut cache = std::collections::BTreeMap::<(String, bool), Option<Arc<AudioClip>>>::new();
        let clips = config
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
                                (CACHE_BYTES, &mut used)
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
            .collect();
        Self {
            clips: Arc::new(clips),
            channels: config.sounds.iter().map(|sound| sound.channel).collect(),
            controls: config.sounds.iter().map(|sound| sound.control).collect(),
            sender: None,
            stream: None,
            attempted: false,
            paused: Arc::default(),
            score: Score::default(),
            listener: None,
            levels: Arc::new([AtomicU8::new(100), AtomicU8::new(100), AtomicU8::new(100)]),
        }
    }

    /// Set a channel's output level, including currently playing voices.
    pub fn set_volume(&mut self, channel: AudioChannel, percent: u8) {
        let index = channel_index(channel);
        self.levels[index].store(percent.min(100), Ordering::Relaxed);
        if !self.attempted && self.score.playable() && channel == AudioChannel::Music && percent > 0
        {
            self.open();
        }
    }

    pub fn start_music(&mut self, config: &AudioConfig) {
        if self.attempted {
            return;
        }
        self.score = Score::prepare(&config.playlist, &self.clips);
        if self.score.playable()
            && self.levels[channel_index(AudioChannel::Music)].load(Ordering::Relaxed) > 0
        {
            self.open();
        }
    }

    pub(crate) fn set_music_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    pub(crate) fn set_listener(&mut self, view: Listener) {
        if self.listener == Some(view) {
            return;
        }
        if let Some(sender) = &self.sender
            && sender.try_send(Message::View(view)).is_err()
        {
            return;
        }
        self.listener = Some(view);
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
        if self.levels.iter().all(|v| v.load(Ordering::Relaxed) == 0) {
            return;
        }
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
                        let _ = sender.try_send(Message::Start(Request {
                            sound: index,
                            variant,
                            all: *control == AudioControl::All,
                            channel: *channel,
                            source: spatial::source(start.trigger, *channel),
                        }));
                    }
                }
            }
        }
    }

    fn open(&mut self) {
        let levels = self.levels.clone();
        let paused = self.paused.clone();
        let score = std::mem::take(&mut self.score);
        let listener = self.listener;
        self.open_with(|clips| open_default(clips, levels, paused, score, listener));
    }

    fn open_with(
        &mut self,
        open: impl FnOnce(Arc<ClipBank>) -> Option<(SyncSender<Message>, cpal::Stream)>,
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
    paused: Arc<AtomicBool>,
    score: Score,
    listener: Option<Listener>,
) -> Option<(SyncSender<Message>, cpal::Stream)> {
    let device = cpal::default_host().default_output_device()?;
    let supported = device.default_output_config().ok()?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    if config.channels == 0 || config.sample_rate == 0 {
        return None;
    }
    let (sender, receiver) = mpsc::sync_channel::<Message>(VOICES);
    let mut mixer = Mixer::with_levels(clips, config.sample_rate, levels);
    mixer.paused = paused;
    mixer.score = score;
    mixer.listener = listener;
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
    receiver: mpsc::Receiver<Message>,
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
                    match request {
                        Message::Start(request) => mixer.start(request),
                        Message::View(view) => mixer.update_listener(view),
                    }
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
mod tests;
