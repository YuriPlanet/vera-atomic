// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::Layer;

fn fixture() -> (AudioConfig, u32, u32) {
    use crate::presentation::audio::{AudioChannel, AudioControl, AudioPriority, AudioSound};
    let mut config = AudioConfig::default();
    for (template, asset) in [(0, "mcv"), (1, "tank")] {
        config.sounds.push(AudioSound {
            asset: asset.into(),
            variants: vec![asset.into()],
            volume: 100,
            spatial: Default::default(),
            control: AudioControl::Random,
            channel: AudioChannel::Effect,
            duration: 15,
            priority: AudioPriority::Normal,
            limit: 4,
            cooldown: 0,
            dedup: false,
        });
        config
            .events
            .insert((AudioEvent::MoveStart, Some(template)), template);
    }
    (config, 0, 1)
}

fn unit(handle: u64, template_id: u32, x: i64) -> Entity {
    Entity {
        handle: Handle(handle),
        x,
        y: 0,
        z: 0,
        layer: Layer::Ground,
        surface_id: 0,
        facing: 0,
        identity: engine_render_proto::Identity::trusted(0),
        template_id,
        blueprint_pending: false,
        health: None,
        turret_facing: None,
        teleport_seq: Some(0),
    }
}

fn frame(number: u64, observer: u32, entities: Vec<Entity>) -> RenderFramePacket {
    RenderFramePacket {
        frame: number,
        observer: Some(observer),
        entities,
        ..Default::default()
    }
}

#[test]
fn start_continue_stop_and_restart_for_simultaneous_units() {
    let (config, mcv, tank) = fixture();
    let mut audio = MovementAudio::default();
    let f0 = frame(0, 0, vec![unit(1, mcv, 0), unit(2, tank, 0)]);
    let mut f1 = frame(1, 0, f0.entities.clone());
    f1.entities[0].facing = 100;
    assert!(audio.observe(&config, &f0, &f1).is_empty());
    let f2 = frame(2, 0, vec![unit(1, mcv, 10), unit(2, tank, 20)]);
    let start = audio.observe(&config, &f1, &f2);
    assert_eq!(start.len(), 2);
    assert_ne!(start[0].sequence, start[1].sequence);
    assert_eq!((start[0].position.x, start[1].position.x), (10, 20));
    let admitted =
        crate::presentation::audio::AudioScheduler::new(config.clone()).advance(2, &start);
    assert_eq!(admitted.starts.len(), 2);
    assert_eq!(admitted.starts[0].trigger.position.x, 10);
    assert_eq!(admitted.starts[1].trigger.position.x, 20);
    assert!(audio.observe(&config, &f1, &f2).is_empty());
    let f3 = frame(3, 0, vec![unit(1, mcv, 20), unit(2, tank, 40)]);
    assert!(audio.observe(&config, &f2, &f3).is_empty());
    let f4 = frame(4, 0, f3.entities.clone());
    assert!(audio.observe(&config, &f3, &f4).is_empty());
    let f5 = frame(5, 0, vec![unit(1, mcv, 25), unit(2, tank, 45)]);
    assert_eq!(audio.observe(&config, &f4, &f5).len(), 2);
}

#[test]
fn trusted_initial_frame_allows_immediate_horizontal_start_only() {
    let (config, mcv, _) = fixture();
    let mut audio = MovementAudio::default();
    let initial = frame(1, 0, vec![unit(1, mcv, 0)]);
    audio.prime(&config, &initial);
    let mut lifted = frame(2, 0, initial.entities.clone());
    lifted.entities[0].z = 10;
    assert!(audio.observe(&config, &initial, &lifted).is_empty());
    let moving = frame(3, 0, vec![unit(1, mcv, 20)]);
    assert_eq!(audio.observe(&config, &lifted, &moving).len(), 1);
    let mut fresh = MovementAudio::default();
    fresh.prime(&config, &initial);
    let immediate = frame(2, 0, vec![unit(1, mcv, 1)]);
    assert_eq!(fresh.observe(&config, &initial, &immediate).len(), 1);
}

#[test]
fn visibility_teleports_and_epoch_changes_never_replay_motion() {
    let (config, mcv, _) = fixture();
    let mut audio = MovementAudio::default();
    let f0 = frame(0, 0, vec![unit(1, mcv, 0)]);
    let f1 = frame(1, 0, f0.entities.clone());
    assert!(audio.observe(&config, &f0, &f1).is_empty());
    let gone = frame(2, 0, vec![]);
    assert!(audio.observe(&config, &f1, &gone).is_empty());
    let revealed = frame(3, 0, vec![unit(1, mcv, 20)]);
    assert!(audio.observe(&config, &gone, &revealed).is_empty());
    let mut teleport = unit(1, mcv, 40);
    teleport.teleport_seq = Some(1);
    let jumped = frame(4, 0, vec![teleport]);
    assert!(audio.observe(&config, &revealed, &jumped).is_empty());
    let new_gen = frame(5, 0, vec![unit((1 << 32) | 1, mcv, 50)]);
    assert!(audio.observe(&config, &jumped, &new_gen).is_empty());
    let other = frame(6, 1, vec![unit((1 << 32) | 1, mcv, 60)]);
    assert!(audio.observe(&config, &new_gen, &other).is_empty());
    let stale = frame(8, 1, vec![unit((1 << 32) | 1, mcv, 80)]);
    assert!(audio.observe(&config, &other, &stale).is_empty());
    let mut reloaded = MovementAudio::default();
    let still_moving = frame(9, 1, vec![unit((1 << 32) | 1, mcv, 90)]);
    assert!(reloaded.observe(&config, &stale, &still_moving).is_empty());
}

#[test]
fn short_halts_do_not_restart_the_same_episode() {
    let (mut c, _, _) = fixture();
    c.move_hold_frames = 3;
    let mut audio = MovementAudio::default();
    let mut before = frame(0, 0, vec![unit(1, 0, 0)]);
    audio.prime(&c, &before);
    for x in [1, 1, 1, 1, 2, 2, 2, 2, 2, 3] {
        let now = frame(before.frame + 1, 0, vec![unit(1, 0, x)]);
        assert_eq!(
            audio.observe(&c, &before, &now).len(),
            usize::from(matches!(now.frame, 1 | 10))
        );
        before = now;
    }
}
