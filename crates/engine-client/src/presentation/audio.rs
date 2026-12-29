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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SourceMode {
    #[default]
    Screen,
    Local,
    Global,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum SourceVisibility {
    /// Only while inside the listener's current field of view.
    #[default]
    Visible,
    /// An already authorized source may finish over explored terrain.
    Explored,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Policy {
    pub mode: SourceMode,
    pub visibility: SourceVisibility,
    pub range: u16,
    pub min_volume: u16,
    pub pan: Option<u16>,
}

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
    pub(crate) volume: u16,
    pub(crate) spatial: Policy,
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
    Radio(u8, u8),
    Loop(u8, u8),
    Random,
    All,
}

/// Window-local semantic events, optionally mapped for a particular template.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AudioEvent {
    Select,
    /// An attempted selection of a locally owned, order-blocked object.
    SelectDisabled,
    /// Control transitions on a continuously observed object with the same owner.
    ControlLost,
    ControlRestored,
    Move,
    MoveStart,
    /// Changes in actual passenger count on a continuously observed local carrier.
    PassengerEntered,
    PassengerExited,
    /// An actual airborne release with both endpoints publicly identified.
    PassengerReleased,
    /// A continuously identified object changed to local ownership.
    OwnershipGained,
    /// One-frame, explicitly authorized notice. Optional binding by anchor template.
    Notice(u32),
    /// A local house counter moved from exactly zero to a positive value.
    CounterPositive(u32),
    MoveLoop,
    /// Determined from consecutive authorized weapon-axis samples.
    TurretLoop,
    SustainLoop,
    Ambient,
    Attack,
    /// Local voice for an accepted skill or the weapon selected by the order.
    Order(u32),
    /// Local announcement on the first effective commit of a player request.
    Activated(u32),
    /// Effective commit deliberately declared public by the ability.
    Broadcast(u32),
    /// Hostile public site's placement, without revealing a caster or order.
    Discovered,
    /// Transitions of a public condition evaluated for the local observer only.
    ConditionEntered(u32),
    ConditionExited(u32),
    Gather,
    Deliver,
    Building,
    Training,
    OnHold,
    Canceled,
    UnableToComply,
    Ready,
    Funds,
    RallyPoint,
    LowPower,
    BaseUnderAttack,
    AlliedBaseUnderAttack,
    BaseAlarm,
    Cheer,
    CreditUp,
    CreditDown,
    HarvesterUnderAttack,
    CombatAlert,
    UnitLost,
    Cloak,
    Decloak,
    /// First authorized sighting while hidden from unaided observers.
    Detected,
    /// A local entity gained an authored tag after its initial observation.
    TagEntered(u32),
    /// Committed entity removal by the selected ability.
    RemovedBy(u32),
    Victory,
    Defeat,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioConfig {
    pub(crate) removals: super::RemovalFilter,
    pub(crate) effect_limit: u16,
    pub(crate) sample_cache_mib: u16,
    pub(crate) move_hold_frames: u16,
    pub(crate) alert_use_attack: bool,
    pub(crate) eva_queue: u16,
    pub(crate) sounds: Vec<AudioSound>,
    pub(crate) rules: BTreeMap<AudioKey, u32>,
    pub(crate) events: BTreeMap<(AudioEvent, Option<u32>), u32>,
    pub(crate) tag_edges: BTreeMap<(u32, AudioEvent), u32>,
    pub(crate) watched_tags: Vec<u32>,
    /// Condition ID to repeat interval for the active edge. Zero is edge-only.
    pub(crate) watches: BTreeMap<u32, u16>,
    pub(crate) power_counter: Option<u32>,
    pub(crate) power_demand_counter: Option<u32>,
    pub(crate) power_offline_counter: Option<u32>,
    pub(crate) power_alert_condition: Option<u32>,
    pub(crate) training_tag: Option<u32>,
    pub(crate) ignore_unit_loss_tag: Option<u32>,
    pub(crate) manual_power_notices: [Option<u32>; 2],
    pub(crate) animation_sounds: BTreeMap<String, (Option<u32>, Option<u32>)>,
    pub(crate) playlist: Playlist,
    pub(crate) side_voices: BTreeMap<(AudioEvent, Option<u32>), Vec<SideVoice>>,
    pub(crate) spatial_range: u16,
    pub(crate) pan_limit: u16,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            removals: Default::default(),
            effect_limit: 32,
            sample_cache_mib: 32,
            move_hold_frames: 0,
            alert_use_attack: false,
            eva_queue: 16,
            sounds: Vec::new(),
            rules: BTreeMap::new(),
            events: BTreeMap::new(),
            tag_edges: BTreeMap::new(),
            watched_tags: Vec::new(),
            watches: BTreeMap::new(),
            power_counter: None,
            power_demand_counter: None,
            power_offline_counter: None,
            power_alert_condition: None,
            training_tag: None,
            ignore_unit_loss_tag: None,
            manual_power_notices: [None; 2],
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

    pub(crate) fn has_audio_event(&self, event: AudioEvent) -> bool {
        self.events
            .range((event, None)..=(event, Some(u32::MAX)))
            .next()
            .is_some()
    }

    #[cfg(all(feature = "app", any(feature = "window", test)))]
    /// The last tick still in the same motion episode, even if the unit
    /// came to a short stop. Losing observer authority always ends it earlier.
    pub(crate) fn movement_until(&self, frame: u64) -> u64 {
        frame.saturating_add(u64::from(self.move_hold_frames))
    }

    #[cfg(all(feature = "app", any(feature = "window", test)))]
    pub(crate) fn has_move_start(&self) -> bool {
        self.has_audio_event(AudioEvent::MoveStart)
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

    pub fn power_offline_counter(&self) -> Option<u32> {
        self.power_offline_counter
    }

    /// Prefer a template-specific binding, then the generic event binding.
    pub(crate) fn event_binding(
        &self,
        event: AudioEvent,
        template: Option<u32>,
    ) -> Option<(AudioEvent, Option<u32>)> {
        [(event, template), (event, None)]
            .into_iter()
            .find(|key| self.events.contains_key(key))
    }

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
        let key = self.event_binding(event, template)?;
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
        mapped_audio_triggers(
            cues.iter().filter(|cue| self.removals.accepts(&cue.kind)),
            |key| self.rules.get(&key).copied(),
        )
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
    live: bool,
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
            live: false,
            pending: Vec::new(),
        }
    }

    #[cfg(feature = "window")]
    pub(crate) fn reset_observer(&mut self) {
        self.last_frame = None;
        self.effects.clear();
        self.sounds.fill(SoundState::default());
        self.pending.clear();
        self.eva = None;
    }

    #[cfg(feature = "window")]
    pub(crate) fn playback(&mut self, busy: bool) {
        self.live = true;
        if !busy {
            self.eva = None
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
            AudioChannel::Eva => {
                if self.live
                    && sound.priority == AudioPriority::Critical
                    && self.eva.is_some_and(|v| {
                        self.config.sounds[v.sound as usize].priority < sound.priority
                    })
                {
                    self.eva = None;
                    output.starts.retain(|s| {
                        self.config.sounds[s.trigger.sound as usize].channel != AudioChannel::Eva
                    });
                }
                self.enqueue_eva(trigger, output)
            }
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
                let mut voice = self.start(trigger, start_frame, output);
                if self.live {
                    voice.end = None
                }
                self.eva = Some(voice);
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
mod tests;
