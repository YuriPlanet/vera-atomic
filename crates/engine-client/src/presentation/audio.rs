// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Schedule presentation audio on logical frame boundaries.

use super::{AudioKey, mapped_audio_triggers};
use engine_render_proto::fx::{AudioTrigger, Cue, Point};
use std::{cmp::Reverse, collections::BTreeMap};

#[cfg(all(feature = "app", any(feature = "window", test)))]
pub(crate) mod movement;
#[cfg(feature = "window")]
pub(crate) mod spatial;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Playlist {
    pub tracks: Vec<u32>,
    pub repeat: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SideVoice {
    pub first: u32,
    pub last: u32,
    pub sound: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioChannel {
    Effect,
    Eva,
    Music,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum AudioPriority {
    Lowest,
    Low,
    Normal,
    High,
    Critical,
}

impl AudioPriority {
    const DESCENDING: [Self; 5] = [
        Self::Critical,
        Self::High,
        Self::Normal,
        Self::Low,
        Self::Lowest,
    ];
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioSound {
    pub asset: String,
    pub(crate) variants: Vec<String>,
    pub(crate) control: AudioControl,
    pub channel: AudioChannel,
    pub duration: u16,
    pub(crate) priority: AudioPriority,
    pub(crate) limit: u16,
    pub(crate) cooldown: u16,
    pub(crate) dedup: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AudioControl {
    Random,
    All,
}

/// Window-local semantic events, optionally mapped for a particular template.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AudioEvent {
    Select,
    Move,
    MoveStart,
    Attack,
    Building,
    Ready,
    Funds,
    LowPower,
    BaseUnderAttack,
    Cloak,
    Decloak,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioConfig {
    pub(crate) effect_limit: u16,
    pub(crate) eva_queue: u16,
    pub(crate) sounds: Vec<AudioSound>,
    pub(crate) rules: BTreeMap<AudioKey, u32>,
    pub(crate) events: BTreeMap<(AudioEvent, Option<u32>), u32>,
    pub(crate) tag_edges: BTreeMap<(u32, AudioEvent), u32>,
    pub(crate) power_counter: Option<u32>,
    pub(crate) power_demand_counter: Option<u32>,
    pub(crate) animation_sounds: BTreeMap<String, (Option<u32>, Option<u32>)>,
    pub(crate) playlist: Playlist,
    pub(crate) side_voices: BTreeMap<(AudioEvent, Option<u32>), Vec<SideVoice>>,
    pub(crate) spatial_range: u16,
    pub(crate) pan_limit: u16,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            effect_limit: 32,
            eva_queue: 16,
            sounds: Vec::new(),
            rules: BTreeMap::new(),
            events: BTreeMap::new(),
            tag_edges: BTreeMap::new(),
            power_counter: None,
            power_demand_counter: None,
            animation_sounds: BTreeMap::new(),
            playlist: Playlist::default(),
            side_voices: BTreeMap::new(),
            spatial_range: 10,
            pan_limit: 85,
        }
    }
}

impl AudioConfig {
    pub const MAX_BYTES: usize = 1024 * 1024;

    #[cfg(feature = "window")]
    pub(crate) fn trigger_animation(
        &self,
        name: &str,
        start: bool,
        frame: u64,
        sequence: u32,
        position: Point,
    ) -> Option<AudioTrigger> {
        let &(first, last) = self.animation_sounds.get(name)?;
        Some(AudioTrigger {
            frame,
            sequence,
            sound: if start { first? } else { last? },
            position,
        })
    }

    pub fn sound(&self, id: u32) -> Option<&AudioSound> {
        self.sounds.get(id as usize)
    }

    pub(crate) fn tag_edges(&self, template: u32) -> impl Iterator<Item = (AudioEvent, u32)> + '_ {
        self.tag_edges
            .range((template, AudioEvent::Select)..=(template, AudioEvent::Decloak))
            .map(|(&(_, event), &tag)| (event, tag))
    }

    pub(crate) fn has_tag_edges(&self) -> bool {
        !self.tag_edges.is_empty()
    }

    #[cfg(all(feature = "app", any(feature = "window", test)))]
    pub(crate) fn has_move_start(&self) -> bool {
        self.events
            .range((AudioEvent::MoveStart, None)..=(AudioEvent::MoveStart, Some(u32::MAX)))
            .next()
            .is_some()
    }

    #[cfg(all(feature = "app", any(feature = "window", test)))]
    pub(crate) fn has_move_start_for(&self, template: u32) -> bool {
        self.events
            .contains_key(&(AudioEvent::MoveStart, Some(template)))
    }

    pub fn power_counter(&self) -> Option<u32> {
        self.power_counter
    }

    pub fn power_demand_counter(&self) -> Option<u32> {
        self.power_demand_counter
    }

    /// Prefer a template-specific binding, then the generic event binding.
    pub fn trigger_ui(
        &self,
        event: AudioEvent,
        template: Option<u32>,
        frame: u64,
        sequence: u32,
        position: Point,
    ) -> Option<AudioTrigger> {
        self.trigger_for_side(event, template, None, frame, sequence, position)
    }

    pub fn trigger_for_side(
        &self,
        event: AudioEvent,
        template: Option<u32>,
        side: Option<u32>,
        frame: u64,
        sequence: u32,
        position: Point,
    ) -> Option<AudioTrigger> {
        let key = if self.events.contains_key(&(event, template)) {
            (event, template)
        } else {
            (event, None)
        };
        let sound = side
            .and_then(|side| {
                let voices = self.side_voices.get(&key)?;
                let entry = voices.get(voices.partition_point(|v| v.last < side))?;
                (entry.first <= side).then_some(entry.sound)
            })
            .or_else(|| self.events.get(&key).copied())?;
        Some(AudioTrigger {
            frame,
            sequence,
            sound,
            position,
        })
    }

    /// Resolve logical cues against the precompiled lookup table.
    pub fn triggers(&self, cues: &[Cue]) -> Vec<AudioTrigger> {
        if self.rules.is_empty() {
            return Vec::new();
        }
        mapped_audio_triggers(cues, |key| self.rules.get(&key).copied())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioStart {
    pub trigger: AudioTrigger,
    /// May be later than the cue frame when an EVA announcement was queued.
    pub start_frame: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AudioBatch {
    pub starts: Vec<AudioStart>,
    pub dropped: usize,
}

#[derive(Clone, Copy, Default)]
struct SoundState {
    last_start: Option<u64>,
    playing: u16,
    pending: u16,
}

impl SoundState {
    fn cooling(self, frame: u64, cooldown: u16) -> bool {
        self.last_start
            .is_some_and(|started| frame.saturating_sub(started) < u64::from(cooldown))
    }
}

#[derive(Clone, Copy)]
struct Voice {
    sound: u32,
    end: Option<u64>,
}

impl Voice {
    fn active(self, frame: u64) -> bool {
        self.end.is_none_or(|end| frame < end)
    }
}

pub struct AudioScheduler {
    config: AudioConfig,
    last_frame: Option<u64>,
    sounds: Vec<SoundState>,
    effects: Vec<Voice>,
    eva: Option<Voice>,
    pending: Vec<AudioTrigger>,
}

impl AudioScheduler {
    pub fn new(config: AudioConfig) -> Self {
        Self {
            sounds: vec![SoundState::default(); config.sounds.len()],
            config,
            last_frame: None,
            effects: Vec::new(),
            eva: None,
            pending: Vec::new(),
        }
    }

    pub fn config(&self) -> &AudioConfig {
        &self.config
    }

    /// Derive window-local audio after cue delivery so sound mappings do not
    /// consume the producer's shared cue capacity.
    pub fn advance_cues(&mut self, frame: u64, cues: &[Cue]) -> AudioBatch {
        let triggers = self.config.triggers(cues);
        self.advance(frame, &triggers)
    }

    /// Admit simulation cues and window-local triggers together.
    pub fn advance_combined(
        &mut self,
        frame: u64,
        cues: &[Cue],
        extra: &[AudioTrigger],
    ) -> AudioBatch {
        self.advance_filtered(frame, cues, extra, |_, _| true)
    }

    fn advance_filtered(
        &mut self,
        frame: u64,
        cues: &[Cue],
        extra: &[AudioTrigger],
        audible: impl Fn(&AudioConfig, &AudioTrigger) -> bool,
    ) -> AudioBatch {
        let mut triggers = self.config.triggers(cues);
        triggers.extend_from_slice(extra);
        let total = triggers.len();
        triggers.retain(|trigger| audible(&self.config, trigger));
        triggers.sort_by_key(|trigger| (trigger.frame, trigger.sequence));
        let mut batch = self.advance(frame, &triggers);
        batch.dropped += total - triggers.len();
        batch
    }

    /// Consume Handoff-ordered input through the given frame, including idle
    /// frames. Coalescing deliveries preserves the same logical start times.
    pub fn advance(&mut self, frame: u64, triggers: &[AudioTrigger]) -> AudioBatch {
        let mut output = AudioBatch::default();
        if self.last_frame.is_some_and(|last| last >= frame) {
            output.dropped = triggers.len();
            return output;
        }

        let valid = triggers.iter().all(|trigger| {
            trigger.frame <= frame && self.last_frame.is_none_or(|last| trigger.frame > last)
        }) && triggers
            .windows(2)
            .all(|pair| (pair[0].frame, pair[0].sequence) <= (pair[1].frame, pair[1].sequence));
        if valid {
            for group in triggers.chunk_by(|a, b| a.frame == b.frame) {
                self.accept_frame(group, &mut output);
            }
        } else {
            output.dropped = triggers.len();
        }
        self.start_eva_through(frame, &mut output);
        self.expire_effects(frame);
        self.last_frame = Some(frame);
        output
            .starts
            .sort_by_key(|start| (start.start_frame, self.order(start.trigger)));
        output
    }

    fn accept_frame(&mut self, group: &[AudioTrigger], output: &mut AudioBatch) {
        let frame = group[0].frame;
        if let Some(before) = frame.checked_sub(1) {
            self.start_eva_through(before, output);
        }
        self.expire_effects(frame);
        output.dropped += group
            .iter()
            .filter(|trigger| self.config.sound(trigger.sound).is_none())
            .count();
        for priority in AudioPriority::DESCENDING {
            for &trigger in group {
                if self.config.sound(trigger.sound).map(|sound| sound.priority) == Some(priority) {
                    self.accept(trigger, output);
                }
            }
        }
        self.start_eva_through(frame, output);
    }

    fn expire_effects(&mut self, frame: u64) {
        self.effects.retain(|voice| {
            if voice.active(frame) {
                true
            } else {
                self.sounds[voice.sound as usize].playing -= 1;
                false
            }
        });
    }

    fn accept(&mut self, trigger: AudioTrigger, output: &mut AudioBatch) {
        let index = trigger.sound as usize;
        let sound = &self.config.sounds[index];
        let state = self.sounds[index];
        let repeated = state.last_start == Some(trigger.frame)
            || (sound.channel == AudioChannel::Eva
                && (state.pending != 0
                    || self.eva.is_some_and(|voice| {
                        voice.sound == trigger.sound && voice.active(trigger.frame)
                    })));
        if state.cooling(trigger.frame, sound.cooldown) || (sound.dedup && repeated) {
            output.dropped += 1;
            return;
        }
        match sound.channel {
            AudioChannel::Effect | AudioChannel::Music
                if state.playing < sound.limit
                    && self.effects.len() < usize::from(self.config.effect_limit) =>
            {
                let voice = self.start(trigger, trigger.frame, output);
                self.sounds[index].playing += 1;
                self.effects.push(voice);
            }
            AudioChannel::Effect | AudioChannel::Music => output.dropped += 1,
            AudioChannel::Eva => self.enqueue_eva(trigger, output),
        }
    }

    fn order(&self, trigger: AudioTrigger) -> (Reverse<AudioPriority>, u64, u32, u32) {
        (
            Reverse(self.config.sounds[trigger.sound as usize].priority),
            trigger.frame,
            trigger.sequence,
            trigger.sound,
        )
    }

    fn enqueue_eva(&mut self, trigger: AudioTrigger, output: &mut AudioBatch) {
        let order = self.order(trigger);
        let index = self
            .pending
            .partition_point(|queued| self.order(*queued) <= order);
        let occupied = self.eva.is_some_and(|voice| voice.active(trigger.frame));
        // A free lane can choose one additional arrival to start this frame.
        let capacity = usize::from(self.config.eva_queue) + usize::from(!occupied);
        if self.pending.len() == capacity {
            output.dropped += 1;
            if index == self.pending.len() {
                return;
            }
            let evicted = self
                .pending
                .pop()
                .expect("replacement requires a queued cue");
            self.sounds[evicted.sound as usize].pending -= 1;
        }
        self.sounds[trigger.sound as usize].pending += 1;
        self.pending.insert(index, trigger);
    }

    fn start_eva_through(&mut self, frame: u64, output: &mut AudioBatch) {
        while let Some(trigger) = self.pending.first().copied() {
            let Some(available) = self.eva.map_or(Some(0), |voice| voice.end) else {
                return;
            };
            let start_frame = available.max(trigger.frame);
            if start_frame > frame {
                return;
            }
            self.pending.remove(0);
            let index = trigger.sound as usize;
            self.sounds[index].pending -= 1;
            if self.sounds[index].cooling(start_frame, self.config.sounds[index].cooldown) {
                output.dropped += 1;
            } else {
                self.eva = Some(self.start(trigger, start_frame, output));
            }
        }
    }

    fn start(&mut self, trigger: AudioTrigger, frame: u64, output: &mut AudioBatch) -> Voice {
        let index = trigger.sound as usize;
        self.sounds[index].last_start = Some(frame);
        output.starts.push(AudioStart {
            trigger,
            start_frame: frame,
        });
        Voice {
            sound: trigger.sound,
            end: frame.checked_add(u64::from(self.config.sounds[index].duration)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render_proto::fx::Point;

    fn effect(priority: AudioPriority) -> AudioSound {
        AudioSound {
            asset: "effect".into(),
            variants: Vec::new(),
            control: AudioControl::Random,
            channel: AudioChannel::Effect,
            duration: 2,
            priority,
            limit: 1,
            cooldown: 0,
            dedup: false,
        }
    }

    fn trigger(frame: u64, sequence: u32, sound: u32) -> AudioTrigger {
        AudioTrigger {
            frame,
            sequence,
            sound,
            position: Point { x: 1, y: 2, z: 3 },
        }
    }

    #[cfg(feature = "window")]
    #[test]
    fn far_sound_cannot_starve_near_sound_of_its_only_slot() {
        use super::spatial::Listener;
        use crate::Camera;
        let config = AudioConfig {
            effect_limit: 1,
            sounds: vec![AudioSound {
                duration: 50,
                cooldown: 50,
                ..effect(AudioPriority::Normal)
            }],
            ..AudioConfig::default()
        };
        let mut scheduler = AudioScheduler::new(config);
        let camera = Camera {
            center: [0., 0.],
            size: [800., 600.],
            zoom: 1.,
        };
        let listener = Listener::new(&camera, [0., 0., 800., 600.], scheduler.config());
        let trigger = |sequence, x| AudioTrigger {
            frame: 1,
            sequence,
            sound: 0,
            position: Point { x, y: 0, z: 0 },
        };
        let near = trigger(2, 0);
        let batch = scheduler.advance_in_view(1, &[], &[trigger(1, 100i64 << 32), near], listener);
        assert_eq!(batch.dropped, 1);
        assert_eq!(batch.starts[0].trigger, near);
    }

    #[test]
    fn effect_limits_cooldown_and_priority_have_exact_boundaries() {
        let mut scheduler = AudioScheduler::new(AudioConfig {
            effect_limit: 1,
            sounds: vec![
                effect(AudioPriority::Low),
                AudioSound {
                    cooldown: 5,
                    ..effect(AudioPriority::High)
                },
            ],
            ..Default::default()
        });
        let first = scheduler.advance(1, &[trigger(1, 0, 0), trigger(1, 1, 1)]);
        assert_eq!(first.starts[0].trigger.sound, 1);
        assert_eq!(first.dropped, 1);
        assert_eq!(scheduler.advance(2, &[trigger(2, 0, 0)]).dropped, 1);
        let third = scheduler.advance(3, &[trigger(3, 0, 0), trigger(3, 1, 1)]);
        assert_eq!(third.starts[0].trigger.sound, 0);
        assert_eq!(third.dropped, 1);
        assert_eq!(scheduler.advance(5, &[trigger(5, 0, 1)]).dropped, 1);
        assert_eq!(scheduler.advance(6, &[trigger(6, 0, 1)]).starts.len(), 1);
    }

    #[test]
    fn sound_limit_and_same_frame_dedup_do_not_share_other_sound_slots() {
        let mut scheduler = AudioScheduler::new(AudioConfig {
            effect_limit: 4,
            sounds: vec![
                effect(AudioPriority::Normal),
                AudioSound {
                    limit: 2,
                    dedup: true,
                    ..effect(AudioPriority::Normal)
                },
            ],
            ..Default::default()
        });
        let first = scheduler.advance(
            1,
            &[
                trigger(1, 0, 0),
                trigger(1, 1, 0),
                trigger(1, 2, 1),
                trigger(1, 3, 1),
            ],
        );
        assert_eq!(
            first
                .starts
                .iter()
                .map(|start| start.trigger.sequence)
                .collect::<Vec<_>>(),
            [0, 2]
        );
        assert_eq!(first.dropped, 2);
        let next = scheduler.advance(2, &[trigger(2, 0, 1)]);
        assert_eq!(next.starts.len(), 1);
        assert_eq!(next.dropped, 0);
    }

    #[test]
    fn eva_is_exclusive_and_coalescing_preserves_priority_and_start_times() {
        let eva = |priority| AudioSound {
            channel: AudioChannel::Eva,
            duration: 3,
            ..effect(priority)
        };
        let config = AudioConfig {
            eva_queue: 2,
            sounds: vec![
                eva(AudioPriority::Low),
                eva(AudioPriority::Normal),
                eva(AudioPriority::High),
            ],
            ..Default::default()
        };
        let triggers = [
            trigger(1, 0, 0),
            trigger(2, 0, 0),
            trigger(2, 1, 1),
            trigger(3, 0, 2),
        ];
        let mut scheduler = AudioScheduler::new(config.clone());
        let whole = scheduler.advance(12, &triggers);
        let mut scheduler = AudioScheduler::new(config);
        let mut stepped = AudioBatch::default();
        for (frame, slice) in [
            (1, &triggers[..1]),
            (2, &triggers[1..3]),
            (3, &triggers[3..]),
            (6, &[]),
            (12, &[]),
        ] {
            let next = scheduler.advance(frame, slice);
            stepped.starts.extend(next.starts);
            stepped.dropped += next.dropped;
        }
        assert_eq!(whole, stepped);
        assert_eq!(
            whole
                .starts
                .iter()
                .map(|start| (start.start_frame, start.trigger.sound))
                .collect::<Vec<_>>(),
            [(1, 0), (4, 2), (7, 1)]
        );
        assert_eq!(whole.dropped, 1);
    }

    #[test]
    fn eva_waiting_capacity_does_not_include_the_immediately_available_voice() {
        let eva = |priority| AudioSound {
            channel: AudioChannel::Eva,
            duration: 3,
            dedup: true,
            ..effect(priority)
        };
        let config = AudioConfig {
            eva_queue: 1,
            sounds: vec![eva(AudioPriority::Normal), eva(AudioPriority::High)],
            ..Default::default()
        };
        let mut scheduler = AudioScheduler::new(config);
        let first = scheduler.advance(1, &[trigger(1, 0, 0), trigger(1, 1, 1), trigger(1, 2, 0)]);
        assert_eq!(first.starts[0].trigger.sound, 1);
        assert_eq!(first.dropped, 1);
        let waiting = scheduler.advance(2, &[trigger(2, 0, 0), trigger(2, 1, 1)]);
        assert_eq!(
            waiting,
            AudioBatch {
                starts: vec![],
                dropped: 2
            }
        );
        let next = scheduler.advance(4, &[]);
        assert_eq!(next.starts[0].trigger.sound, 0);
        assert_eq!(next.starts[0].start_frame, 4);
    }

    #[test]
    fn frame_overflow_does_not_release_a_voice_at_the_wrong_boundary() {
        let sound = AudioSound {
            channel: AudioChannel::Eva,
            ..effect(AudioPriority::Normal)
        };
        let mut scheduler = AudioScheduler::new(AudioConfig {
            sounds: vec![sound],
            ..Default::default()
        });
        assert_eq!(
            scheduler
                .advance(u64::MAX - 1, &[trigger(u64::MAX - 1, 0, 0)])
                .starts
                .len(),
            1
        );
        assert!(
            scheduler
                .advance(u64::MAX, &[trigger(u64::MAX, 0, 0)])
                .starts
                .is_empty()
        );
        assert_eq!(
            scheduler
                .advance(u64::MAX, &[trigger(u64::MAX, 0, 0)])
                .dropped,
            1
        );
    }
    #[test]
    fn window_audio_maps_cues_after_the_handoff_capacity_check() {
        use crate::presentation::Handoff;
        use engine_render_proto::{
            Handle, Layer,
            fx::{CueFrame, CueKind, Point, Pose},
        };

        let cues: Vec<_> = (0..2)
            .map(|sequence| Cue {
                frame: 1,
                sequence,
                kind: CueKind::UnitProduced {
                    entity: Handle(u64::from(sequence)),
                    template: 2,
                    pose: Pose {
                        position: Point { x: 0, y: 0, z: 0 },
                        layer: Layer::Ground,
                        surface_id: 0,
                    },
                    factory: Handle(4),
                },
            })
            .collect();
        let mut handoff = Handoff::new(2);
        handoff
            .publish(&CueFrame {
                frame: 1,
                cues,
                ..Default::default()
            })
            .unwrap();
        let batch = handoff.take();
        let config = AudioConfig {
            sounds: vec![effect(AudioPriority::Normal)],
            rules: BTreeMap::from([(AudioKey::UnitProduced(2), 0)]),
            ..Default::default()
        };
        let played = AudioScheduler::new(config).advance_cues(1, &batch.cues);
        assert_eq!(batch.cues.len(), 2);
        assert_eq!(batch.dropped, 0);
        assert!(!played.starts.is_empty());
        assert_eq!(played.starts.len() + played.dropped, 2);
    }
}
