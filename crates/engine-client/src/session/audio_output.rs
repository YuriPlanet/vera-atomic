// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional bounded software mixer and native audio output.

mod score;
mod sources;
#[cfg(test)]
use super::audio_bank::valid_asset_name;
use super::audio_bank::{ClipBank, preload};
use crate::presentation::audio::spatial::{self, Listener};
use crate::presentation::audio::{AudioBatch, AudioChannel, AudioConfig, AudioControl};
#[cfg(feature = "window")]
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use engine_assets::{ArchiveSource, audio::AudioClip};
use score::Score;
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc::{self, SyncSender},
    },
};

const VOICES: usize = 256;

// Movement, rotation and ambient sounds of a single handle have independent tails.
type FollowKey = (u64, crate::presentation::audio::AudioEvent);

#[derive(Clone)]
struct Request {
    spatial: crate::presentation::audio::Policy,
    grant: Option<Arc<AtomicBool>>,
    volume: u16,
    follow: Option<FollowKey>,
    sustain: Option<usize>,
    decay: Option<usize>,
    speaker: Option<u64>,
    sound: usize,
    variant: usize,
    all: bool,
    channel: AudioChannel,
    source: Option<[f32; 2]>,
}

impl Request {
    fn authorized(&self) -> bool {
        self.grant
            .as_ref()
            .is_none_or(|g| g.load(Ordering::Acquire))
    }
}

enum Message {
    Follow(Request),
    End(FollowKey),
    Clear,
    Start(Request),
    View(Listener),
}

struct Voice {
    request: Request,
    next: Option<Request>,
    gains: [f32; 2],
    current: usize,
    position: u64,
}

struct Mixer {
    gap: u64,
    voices: Vec<Voice>,
    clips: Arc<ClipBank>,
    sample_rate: u64,
    levels: Arc<[AtomicU8; 3]>,
    paused: Arc<AtomicBool>,
    eva: Arc<AtomicU8>,
    score: Score,
    listener: Option<Listener>,
}

impl Mixer {
    fn discard_revoked(&mut self) {
        self.voices.retain(|v| v.request.authorized());
    }

    fn receive(&mut self, receiver: &mpsc::Receiver<Message>) {
        self.discard_revoked();
        for _ in 0..VOICES {
            let Ok(message) = receiver.try_recv() else {
                break;
            };
            match message {
                Message::Follow(r) | Message::Start(r) if !r.authorized() => continue,
                Message::Follow(r) => self.follow(r),
                Message::End(id) => self.end(id),
                Message::Start(r) => self.start(r),
                Message::View(v) => self.update_listener(v),
                Message::Clear => {
                    self.voices.clear();
                    self.gap = 0;
                }
            }
        }
        self.discard_revoked();
    }

    fn with_levels(clips: Arc<ClipBank>, sample_rate: u32, levels: Arc<[AtomicU8; 3]>) -> Self {
        Self {
            voices: Vec::with_capacity(VOICES),
            gap: 0,
            clips,
            sample_rate: u64::from(sample_rate),
            levels,
            paused: Arc::default(),
            eva: Arc::default(),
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
            let Some(gains) = listener.mix(voice.request.source, voice.request.spatial) else {
                return false;
            };
            voice.gains = gains;
            true
        });
    }

    fn follow(&mut self, r: Request) {
        let Some(id) = r.follow else {
            return;
        };
        if let Some(v) = self
            .voices
            .iter_mut()
            .find(|v| v.request.follow == Some(id))
        {
            if v.request.sound != r.sound {
                // A changed loop binding starts a new attack, never the old decay.
                self.voices.retain(|v| v.request.follow != Some(id));
                return self.start(r);
            }
            v.request.source = r.source;
            v.gains = self
                .listener
                .map_or([1.; 2], |l| l.mix(r.source, r.spatial).unwrap_or([0.; 2]));
        } else {
            self.start(r)
        }
    }
    fn end(&mut self, id: FollowKey) {
        self.voices.retain_mut(|v| {
            if v.request.follow != Some(id) {
                return true;
            }

            let Some(exit) = v.request.decay.take() else {
                return false;
            };
            v.request.follow = None;
            v.request.sustain = None;
            v.current = exit;
            v.position = 0;
            true
        })
    }
    fn start(&mut self, request: Request) {
        if request.channel == AudioChannel::Eva {
            self.gap = 0;
            self.voices
                .retain(|v| v.request.channel != AudioChannel::Eva);
        }
        if request.speaker.is_some()
            && let Some(active) = self
                .voices
                .iter_mut()
                .find(|v| v.request.speaker == request.speaker)
        {
            if active.request.sound != request.sound {
                active.next = Some(request);
            }
            return;
        }
        let Some(gains) = self
            .listener
            .map_or(Some([1.; 2]), |l| l.mix(request.source, request.spatial))
        else {
            return;
        };
        if self
            .clips
            .get(request.sound)
            .and_then(|clips| clips.get(request.variant))
            .is_some_and(Option::is_some)
            && self.voices.len() < VOICES
        {
            if request.channel == AudioChannel::Eva {
                self.eva.store(2, Ordering::Release);
            }
            self.voices.push(Voice {
                next: None,
                current: request.variant,
                request,
                gains,
                position: 0,
            });
        } else if request.channel == AudioChannel::Eva {
            self.eva.store(0, Ordering::Release);
        }
    }

    fn next_frame(&mut self) -> [i16; 2] {
        let mut output = [0i32; 2];
        let paused = self.paused.load(Ordering::Relaxed);
        if !paused && self.gap != 0 {
            self.gap -= 1;
            if self.gap == 0 {
                self.eva.store(0, Ordering::Release);
            }
        }
        if self.score.playable() && !paused {
            let level =
                i32::from(self.levels[channel_index(AudioChannel::Music)].load(Ordering::Relaxed));
            output = self
                .score
                .next(self.sample_rate)
                .map(|s| i32::from(s) * level / 100);
        }
        for voice in &mut self.voices {
            // Pause the world clock without freezing non-positional menu feedback.
            let r = &voice.request;
            if paused
                && (r.channel == AudioChannel::Eva
                    || r.follow.is_some()
                    || r.source.is_some()
                    || r.speaker.is_some())
            {
                continue;
            }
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
                let level = i32::from(self.levels[channel].load(Ordering::Relaxed))
                    * i32::from(voice.request.volume)
                    / 100;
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
        self.voices.retain_mut(|v| {
            if v.current < self.clips[v.request.sound].len() {
                return true;
            }
            if v.request.channel == AudioChannel::Eva {
                self.gap = (self.sample_rate / 2).max(1);
                self.eva.store(3, Ordering::Release);
            }
            if let Some(stage) = v.request.sustain {
                if v.request.follow.is_none() {
                    v.request.sustain = None;
                }
                v.current = stage;
                v.position = 0;
                return true;
            }
            if let Some(stage) = v.request.decay.take() {
                v.current = stage;
                v.position = 0;
                return true;
            }
            if let Some(next) = v.next.take() {
                v.current = next.variant;
                v.request = next;
                v.position = 0;
                return true;
            }
            false
        });
        output.map(|sample| sample.clamp(-32768, 32767) as i16)
    }
}

/// Owns decoded samples and at most one optional output stream.
pub struct AudioPlayer {
    clips: Arc<ClipBank>,
    controls: Vec<AudioControl>,
    mix: Vec<(u16, crate::presentation::audio::Policy)>,
    sources: sources::Sources,
    reset_pending: bool,
    channels: Vec<AudioChannel>,
    sender: Option<SyncSender<Message>>,
    stream: Option<cpal::Stream>,
    attempted: bool,
    levels: Arc<[AtomicU8; 3]>,
    paused: Arc<AtomicBool>,
    eva: Arc<AtomicU8>,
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
        let clips = preload(base, source, config);
        Self {
            clips: Arc::new(clips),
            channels: config.sounds.iter().map(|sound| sound.channel).collect(),
            mix: config
                .sounds
                .iter()
                .map(|s| (s.volume, s.spatial))
                .collect(),
            sources: Default::default(),
            reset_pending: false,
            controls: config.sounds.iter().map(|sound| sound.control).collect(),
            sender: None,
            stream: None,
            attempted: false,
            paused: Arc::default(),
            eva: Arc::default(),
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

    pub(crate) fn set_paused(&self, paused: bool) {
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

    #[cfg(test)]
    pub(crate) fn decoded_variant(&self, sound: usize, variant: usize) -> Option<&AudioClip> {
        self.clips.get(sound)?.get(variant)?.as_deref()
    }

    #[cfg(test)]
    pub(crate) fn decoded_usage(&self, config: &AudioConfig) -> (usize, Vec<String>) {
        let mut seen = std::collections::HashSet::new();
        let mut used = 0;
        let mut missing = Vec::new();
        for (sound, clips) in config.sounds.iter().zip(self.clips.iter()) {
            for (name, clip) in sound.variants.iter().zip(clips) {
                match clip {
                    Some(clip)
                        if sound.channel != AudioChannel::Music
                            && seen.insert(Arc::as_ptr(clip)) =>
                    {
                        used += std::mem::size_of_val(clip.samples.as_slice());
                    }
                    Some(_) => {}
                    None => missing.push(name.clone()),
                }
            }
        }
        (used, missing)
    }

    /// Queue admitted starts without blocking the presentation thread.
    pub(crate) fn eva_busy(&self) -> bool {
        self.eva.load(Ordering::Acquire) != 0
    }
    pub fn submit(&mut self, batch: &AudioBatch) {
        // A standalone player has no per-frame follow_motion pass.
        if !batch.starts.is_empty() {
            self.sources.reclaim_finished();
        }
        self.submit_voice(batch, None)
    }
    pub(crate) fn submit_voice(&mut self, batch: &AudioBatch, speaker: Option<(u32, u64)>) {
        if self.reset_pending || self.levels.iter().all(|v| v.load(Ordering::Relaxed) == 0) {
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
                    let mut stages = (None, None);
                    let variant = match control {
                        AudioControl::Loop(..) => None,
                        AudioControl::Radio(a, d) => {
                            let seed = start.trigger.frame as usize;
                            let (a, d) = (usize::from(*a), usize::from(*d));
                            stages = (
                                Some(a + seed % (clips.len() - a - d)),
                                Some(clips.len() - d + seed % d),
                            );
                            Some(seed % a)
                        }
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
                        let speaker = speaker
                            .filter(|(seq, _)| *seq == start.trigger.sequence)
                            .map(|(_, id)| id);
                        let source = if speaker.is_some() {
                            None
                        } else {
                            spatial::source(start.trigger, *channel)
                        };
                        let grant = if source.is_some() {
                            let Some(g) = self.sources.bind(
                                None,
                                spatial::cell(start.trigger.position),
                                self.mix[index].1.visibility,
                                None,
                            ) else {
                                continue;
                            };
                            Some(g)
                        } else {
                            None
                        };
                        let previous = (*channel == AudioChannel::Eva)
                            .then(|| self.eva.swap(1, Ordering::AcqRel));
                        if sender
                            .try_send(Message::Start(Request {
                                spatial: self.mix[index].1,
                                speaker,
                                volume: self.mix[index].0,
                                follow: None,
                                sustain: stages.0,
                                decay: stages.1,
                                sound: index,
                                variant,
                                all: *control == AudioControl::All,
                                channel: *channel,
                                source,
                                grant,
                            }))
                            .is_err()
                            && let Some(value) = previous
                        {
                            self.eva.store(value, Ordering::Release);
                        }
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
        let eva = self.eva.clone();
        self.open_with(|clips| open_default(clips, levels, paused, eva, score, listener));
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
    eva: Arc<AtomicU8>,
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
    mixer.eva = eva;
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
                mixer.receive(&receiver);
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
