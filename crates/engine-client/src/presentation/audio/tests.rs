// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::fx::Point;

fn effect(priority: AudioPriority) -> AudioSound {
    AudioSound {
        asset: "effect".into(),
        variants: Vec::new(),
        volume: 100,
        spatial: Default::default(),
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
    let batch = scheduler.advance_in_view(
        &engine_render_proto::RenderFramePacket {
            frame: 1,
            ..Default::default()
        },
        &[],
        &[trigger(1, 100i64 << 32), near],
        listener,
    );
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
