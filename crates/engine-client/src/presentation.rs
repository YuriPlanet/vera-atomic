// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded, one-consumer delivery of logical cues between simulation frames and presentation.

use engine_render_proto::{
    Entity,
    fx::{AudioTrigger, Cue, CueFrame, CueKind},
};

pub mod audio;
mod removals;
pub(crate) use removals::RemovalFilter;
pub mod tag_edges;
pub mod timing;

/// Interpolation requires a stable full identity and known unchanged sequence.
/// Both entities must come from the same active observation stream; discard
/// previous frames when starting a session or reenabling observation.
pub fn can_interpolate(previous: &Entity, current: &Entity) -> bool {
    previous.observed_key() == current.observed_key()
        && previous.teleport_seq.is_some()
        && previous.teleport_seq == current.teleport_seq
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublishError {
    /// A frame was submitted twice or in reverse order.
    FrameOrder,
    /// One or more producer frames were not submitted.
    FrameGap,
    /// Cue frame numbers or sequence numbers do not match their enclosing frame.
    InvalidCues,
    /// The whole incoming frame's cues were dropped; older queued cues remain.
    Capacity,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct CueBatch {
    pub cues: Vec<Cue>,
    pub audio_triggers: Vec<AudioTrigger>,
    /// Number of whole producer frames skipped during explicit resynchronization.
    pub missed_frames: u64,
    /// Total capture and handoff record losses since the previous take.
    pub dropped: usize,
}

/// State snapshots may coalesce, but cues remain ordered until explicitly taken.
pub struct Handoff {
    capacity: usize,
    last_frame: Option<u64>,
    cues: Vec<Cue>,
    audio_triggers: Vec<AudioTrigger>,
    missed_frames: u64,
    dropped: usize,
}

impl Handoff {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            last_frame: None,
            cues: Vec::new(),
            audio_triggers: Vec::new(),
            missed_frames: 0,
            dropped: 0,
        }
    }

    /// An overflow discards the incoming frame's entire cue list and records the
    /// loss without changing already queued cues or the simulation's progress.
    pub fn publish(&mut self, frame: &CueFrame) -> Result<(), PublishError> {
        if self.last_frame.is_some_and(|last| frame.frame <= last) {
            return Err(PublishError::FrameOrder);
        }
        if self
            .last_frame
            .is_some_and(|last| last.checked_add(1) != Some(frame.frame))
        {
            return Err(PublishError::FrameGap);
        }
        if frame.cues.iter().enumerate().any(|(i, cue)| {
            cue.frame != frame.frame || usize::try_from(cue.sequence).ok() != Some(i)
        }) {
            return Err(PublishError::InvalidCues);
        }
        if frame
            .audio_triggers
            .iter()
            .any(|audio| audio.frame != frame.frame || audio.sequence as usize >= frame.cues.len())
            || frame
                .audio_triggers
                .windows(2)
                .any(|pair| pair[0].sequence > pair[1].sequence)
        {
            return Err(PublishError::InvalidCues);
        }
        self.last_frame = Some(frame.frame);
        self.dropped = self.dropped.saturating_add(frame.dropped);
        let incoming = frame.cues.len().saturating_add(frame.audio_triggers.len());
        let queued = self.cues.len().saturating_add(self.audio_triggers.len());
        if incoming > self.capacity.saturating_sub(queued) {
            self.dropped = self.dropped.saturating_add(incoming);
            return Err(PublishError::Capacity);
        }
        self.cues.extend_from_slice(&frame.cues);
        self.audio_triggers.extend_from_slice(&frame.audio_triggers);
        Ok(())
    }

    #[cfg(feature = "window")]
    pub(crate) fn remaining_capacity(&self) -> usize {
        self.capacity
            .saturating_sub(self.cues.len() + self.audio_triggers.len())
    }

    /// Report missing producer frames and permit retrying the indicated frame.
    pub fn skip_gap(&mut self, next_frame: u64) -> Result<(), PublishError> {
        let last = self.last_frame.ok_or(PublishError::FrameOrder)?;
        let missing = next_frame
            .checked_sub(last)
            .and_then(|delta| delta.checked_sub(1))
            .filter(|&count| count > 0)
            .ok_or(PublishError::FrameOrder)?;
        self.missed_frames = self.missed_frames.saturating_add(missing);
        self.last_frame = Some(next_frame - 1);
        Ok(())
    }

    /// Move each queued cue and loss report to the caller exactly once.
    pub fn take(&mut self) -> CueBatch {
        CueBatch {
            cues: std::mem::take(&mut self.cues),
            audio_triggers: std::mem::take(&mut self.audio_triggers),
            missed_frames: std::mem::take(&mut self.missed_frames),
            dropped: std::mem::take(&mut self.dropped),
        }
    }
}

/// A presentation-owned lookup key, independent of simulation behavior.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AudioKey {
    Assist(u32),
    Charge(u32),
    Weapon(u32),
    ProjectileLaunch(u32),
    ProjectileArrival(u32),
    EntityDestroyed(u32),
    ContactDestroyed(u32),
    DamageApplied(u32),
    Emitted(u32),
    UnitProduced(u32),
    BlueprintPlaced(u32),
    Transformed(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioRule {
    pub key: AudioKey,
    pub sound: u32,
}

/// Resolve at most one authored sound per cue; the first matching rule wins.
pub fn audio_triggers(cues: &[Cue], rules: &[AudioRule]) -> Vec<AudioTrigger> {
    if rules.is_empty() {
        return Vec::new();
    }
    let mut by_key = std::collections::BTreeMap::new();
    for rule in rules {
        by_key.entry(rule.key).or_insert(rule.sound);
    }
    mapped_audio_triggers(cues.iter(), |key| by_key.get(&key).copied())
}

fn mapped_audio_triggers<'a>(
    cues: impl Iterator<Item = &'a Cue>,
    lookup: impl Fn(AudioKey) -> Option<u32>,
) -> Vec<AudioTrigger> {
    let mut result = Vec::new();
    for cue in cues {
        let mut contact_sound = None;
        let (key, position) = match cue.kind {
            CueKind::Assisted {
                ability,
                source_pose,
                ..
            } => (AudioKey::Assist(ability), source_pose.position),
            CueKind::Charge {
                ability,
                source_pose,
                phase: engine_render_proto::fx::ChargePhase::Started,
                ..
            } => (AudioKey::Charge(ability), source_pose.position),
            CueKind::Distributed { .. } | CueKind::Charge { .. } => continue,
            CueKind::EntityTransformed {
                new_template,
                new_pose,
                ..
            } => (AudioKey::Transformed(new_template), new_pose.position),
            CueKind::WeaponFired {
                ability,
                source_pose,
                ..
            } => (AudioKey::Weapon(ability), source_pose.position),
            CueKind::ProjectileLaunched { template, pose, .. } => {
                (AudioKey::ProjectileLaunch(template), pose.position)
            }
            CueKind::ProjectileArrived { template, pose, .. } => {
                (AudioKey::ProjectileArrival(template), pose.position)
            }
            CueKind::EntityDestroyed {
                template,
                pose,
                contact_source,
                ..
            } => {
                let Some(pose) = pose else { continue };
                if contact_source.is_some() {
                    contact_sound = lookup(AudioKey::ContactDestroyed(template));
                }
                (AudioKey::EntityDestroyed(template), pose.position)
            }
            CueKind::DamageApplied { template, pose, .. } => {
                let Some(pose) = pose else { continue };
                (AudioKey::DamageApplied(template), pose.position)
            }
            CueKind::Emitted { template, pose, .. } => (AudioKey::Emitted(template), pose.position),
            CueKind::UnitProduced { template, pose, .. } => {
                (AudioKey::UnitProduced(template), pose.position)
            }
            CueKind::BlueprintPlaced { template, pose, .. } => {
                (AudioKey::BlueprintPlaced(template), pose.position)
            }
        };
        if let Some(sound) = contact_sound.or_else(|| lookup(key)) {
            result.push(AudioTrigger {
                frame: cue.frame,
                sequence: cue.sequence,
                sound,
                position,
            });
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render_proto::{
        Handle, Layer,
        fx::{Point, Pose},
    };

    #[test]
    fn interpolation_rejects_teleport_unknown_epoch_and_reused_handle() {
        let a = Entity {
            handle: Handle((1_u64 << 32) | 3),
            x: 0,
            y: 0,
            z: 0,
            layer: Layer::Ground,
            surface_id: 0,
            facing: 0,
            identity: engine_render_proto::Identity::trusted(0),
            template_id: 0,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: Some(0),
        };
        let mut b = a;
        b.x = 1_i64 << 32;
        assert!(can_interpolate(&a, &b));
        b.teleport_seq = Some(1);
        assert!(!can_interpolate(&a, &b));
        b.teleport_seq = Some(0);
        b.handle = Handle((2_u64 << 32) | 3);
        assert!(!can_interpolate(&a, &b));
        b.handle = a.handle;
        b.teleport_seq = None;
        assert!(!can_interpolate(&a, &b));
    }

    fn cue(frame: u64, sequence: u32) -> Cue {
        let pose = Pose {
            position: Point { x: 1, y: 2, z: 3 },
            layer: Layer::Air,
            surface_id: 0,
        };
        Cue {
            frame,
            sequence,
            kind: CueKind::ProjectileArrived {
                contact_land: None,
                projectile: Handle(9),
                template: 5,
                pose,
                target: None,
            },
        }
    }

    #[test]
    fn coalesced_frames_deliver_once_in_order_with_audio() {
        let mut handoff = Handoff::new(8);
        let rules = [AudioRule {
            key: AudioKey::ProjectileArrival(5),
            sound: 7,
        }];
        let mut first = CueFrame {
            frame: 4,
            cues: vec![cue(4, 0), cue(4, 1)],
            audio_triggers: Vec::new(),
            dropped: 0,
        };
        first.audio_triggers = audio_triggers(&first.cues, &rules);
        let mut second = CueFrame {
            frame: 5,
            cues: vec![cue(5, 0)],
            audio_triggers: Vec::new(),
            dropped: 0,
        };
        second.audio_triggers = audio_triggers(&second.cues, &rules);
        handoff.publish(&first).unwrap();
        handoff.publish(&second).unwrap();
        assert_eq!(
            handoff.publish(&CueFrame {
                frame: 5,
                cues: vec![cue(5, 0)],
                audio_triggers: Vec::new(),
                dropped: 0
            }),
            Err(PublishError::FrameOrder)
        );
        let batch = handoff.take();
        assert_eq!(batch.cues, [cue(4, 0), cue(4, 1), cue(5, 0)]);
        let sounds = batch.audio_triggers;
        assert_eq!(
            sounds
                .iter()
                .map(|s| (s.frame, s.sequence, s.sound))
                .collect::<Vec<_>>(),
            [(4, 0, 7), (4, 1, 7), (5, 0, 7)]
        );
        assert_eq!(sounds[0].position, Point { x: 1, y: 2, z: 3 });
        assert_eq!(handoff.take(), CueBatch::default());
    }

    #[test]
    fn overflow_reports_capture_and_whole_frame_loss_without_corrupting_queue() {
        let mut handoff = Handoff::new(2);
        handoff
            .publish(&CueFrame {
                frame: 1,
                cues: vec![cue(1, 0)],
                audio_triggers: Vec::new(),
                dropped: 1,
            })
            .unwrap();
        assert_eq!(
            handoff.publish(&CueFrame {
                frame: 2,
                cues: vec![cue(2, 0), cue(2, 1)],
                audio_triggers: Vec::new(),
                dropped: 2
            }),
            Err(PublishError::Capacity)
        );
        assert_eq!(
            handoff.take(),
            CueBatch {
                cues: vec![cue(1, 0)],
                audio_triggers: Vec::new(),
                missed_frames: 0,
                dropped: 5
            }
        );
        handoff
            .publish(&CueFrame {
                frame: 3,
                cues: vec![cue(3, 0)],
                audio_triggers: Vec::new(),
                dropped: 0,
            })
            .unwrap();
        assert_eq!(handoff.take().cues, [cue(3, 0)]);
    }

    #[test]
    fn gap_is_explicit_and_recovery_reports_missing_frames() {
        let mut handoff = Handoff::new(4);
        handoff
            .publish(&CueFrame {
                frame: 1,
                cues: vec![cue(1, 0)],
                audio_triggers: Vec::new(),
                dropped: 0,
            })
            .unwrap();
        let next = CueFrame {
            frame: 4,
            cues: vec![cue(4, 0)],
            audio_triggers: Vec::new(),
            dropped: 0,
        };
        assert_eq!(handoff.publish(&next), Err(PublishError::FrameGap));
        handoff.skip_gap(4).unwrap();
        handoff.publish(&next).unwrap();
        let batch = handoff.take();
        assert_eq!(batch.cues, [cue(1, 0), cue(4, 0)]);
        assert_eq!(batch.missed_frames, 2);
        assert_eq!(handoff.take(), CueBatch::default());
    }

    #[test]
    fn malformed_cues_do_not_advance_or_mutate_delivery() {
        let mut handoff = Handoff::new(2);
        assert_eq!(
            handoff.publish(&CueFrame {
                frame: 2,
                cues: vec![cue(2, 1)],
                audio_triggers: Vec::new(),
                dropped: 4
            }),
            Err(PublishError::InvalidCues)
        );
        handoff
            .publish(&CueFrame {
                frame: 2,
                cues: vec![cue(2, 0)],
                audio_triggers: Vec::new(),
                dropped: 0,
            })
            .unwrap();
        assert_eq!(
            handoff.take(),
            CueBatch {
                cues: vec![cue(2, 0)],
                audio_triggers: Vec::new(),
                missed_frames: 0,
                dropped: 0
            }
        );
    }
}
