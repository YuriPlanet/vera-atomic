// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::presentation::audio::{AudioEvent, AudioScheduler};
use engine_render_proto::{
    Entity, Handle, Layer, RenderFramePacket,
    fog::{FogCell::*, FogMode, FogView},
    fx::{AudioTrigger, Point},
};

const INI: &str = "[Sound:Flight]\nSounds=tone,named,priority\nControl=loop\nAttack=1\nDecay=1\nDuration=5\n\
[Event:MoveLoop:Mover]\nSound=Flight\n\
[Sound:Point]\nAsset=priority\nDuration=6\nVisibility=Explored\n\
[Sound:Hum]\nAsset=tone\nControl=loop\nAttack=0\nDecay=0\nVisibility=Explored\nDuration=3\nSource=Local\n\
[Event:Ambient:Beacon]\nSound=Hum\n\
[Sound:Shot]\nAsset=priority\nDuration=10\n\
[Sound:Speech]\nAsset=tone\nChannel=EVA\nDuration=10\n";

type Fixture = (AudioConfig, AudioPlayer, Mixer, mpsc::Receiver<Message>);
fn fixture(depth: usize) -> Fixture {
    let symbols = engine_schema::compile_ini("rules.ini", "[Entity:Mover]\n[Entity:Beacon]\n")
        .unwrap()
        .symbols;
    let config = AudioConfig::compile("audio.ini", INI, &symbols).unwrap();
    let mut player = AudioPlayer::new(Path::new(""), &AudioSource, &config);
    let (tx, rx) = mpsc::sync_channel(depth);
    let mut mixer = Mixer::new(player.clips.clone(), 22050);
    mixer.paused = player.paused.clone();
    mixer.eva = player.eva.clone();
    player.attempted = true;
    player.sender = Some(tx);
    (config, player, mixer, rx)
}

fn packet(t: u64, x: i32, state: engine_render_proto::fog::FogCell) -> RenderFramePacket {
    let entity = Entity {
        handle: Handle(17),
        template_id: 1,
        identity: engine_render_proto::Identity::trusted(1),
        x: i64::from(x) << 32,
        y: 0,
        z: 0,
        layer: Layer::Ground,
        surface_id: 0,
        facing: 0,
        blueprint_pending: false,
        health: None,
        turret_facing: None,
        teleport_seq: Some(0),
    };
    RenderFramePacket {
        frame: t,
        observer: Some(0),
        entities: vec![entity],
        fog: Some(FogView {
            observer: 0,
            allied_houses: 1,
            min: [0, 0],
            width: 4,
            height: 1,
            mode: FogMode::ShroudAndFog,
            cells: Arc::from([Visible as u8, Visible as u8, state as u8, Unexplored as u8]),
        }),
        ..Default::default()
    }
}

fn trigger(c: &AudioConfig, file: &str, seq: u32) -> AudioTrigger {
    let id = c.sounds.iter().position(|a| a.asset == file).unwrap() as u32;
    AudioTrigger {
        frame: 1,
        sequence: seq,
        sound: id,
        position: Point {
            x: 2 << 32,
            y: 0,
            z: 0,
        },
    }
}

#[test]
fn sustained_loop_follows_only_an_observed_connection() {
    let symbols = engine_schema::compile_ini("r", "[Entity:Mover]\n[Entity:Beacon]")
        .unwrap()
        .symbols;
    let text = INI.replace("MoveLoop:Mover", "SustainLoop:Mover");
    let c = AudioConfig::compile("a", &text, &symbols).unwrap();
    let mut p = AudioPlayer::new(Path::new(""), &AudioSource, &c);
    let (tx, rx) = mpsc::sync_channel(16);
    let mut mixer = Mixer::new(p.clips.clone(), 22050);
    p.attempted = true;
    p.sender = Some(tx);
    for tick in 1..=4 {
        let active = matches!(tick, 2 | 3);
        p.follow_motion(
            &c,
            &packet(tick - 1, 0, Visible),
            &packet(tick, 0, Visible),
            |id| id == 17 && active,
        );
        mixer.receive(&rx);
        assert_eq!(
            mixer
                .voices
                .iter()
                .filter(|v| v.request.follow == Some((17, AudioEvent::SustainLoop)))
                .count(),
            usize::from(active)
        );
    }
}

#[test]
fn turret_loops_are_axis_driven_and_end_independently_of_movement() {
    let loop_ini = format!(
        "{INI}
[Sound:Rotate]
Sounds=tone,named,priority
Control=loop
Attack=1
Decay=1
Duration=5
[Event:TurretLoop:Mover]
Sound=Rotate
"
    );
    let symbols = engine_schema::compile_ini("r", "[Entity:Mover]\n[Entity:Beacon]")
        .unwrap()
        .symbols;
    let parse = |ini: &str| AudioConfig::compile("a", ini, &symbols);
    assert!(parse(&loop_ini.replace("TurretLoop:Mover", "TurretLoop")).is_err());
    assert!(parse(&loop_ini.replace("Sound=Rotate", "Sound=Point")).is_err());
    let c = parse(&loop_ini).unwrap();
    let mut p = AudioPlayer::new(Path::new(""), &AudioSource, &c);
    let (tx, rx) = mpsc::sync_channel(16);
    let mut m = Mixer::new(p.clips.clone(), 22050);
    p.attempted = true;
    p.sender = Some(tx);
    let mut a = packet(0, 0, Visible);
    a.entities[0].turret_facing = Some(65535);
    let mut b = packet(1, 1, Visible);
    b.entities[0].turret_facing = Some(2);
    p.follow_motion(&c, &a, &b, |_| false);
    m.receive(&rx);
    for kind in [AudioEvent::MoveLoop, AudioEvent::TurretLoop] {
        assert!(
            m.voices
                .iter()
                .any(|v| v.request.follow == Some((17, kind)))
        );
    }
    let mut d = packet(2, 2, Visible);
    d.entities[0].turret_facing = Some(2);
    p.follow_motion(&c, &b, &d, |_| false);
    m.receive(&rx);
    assert!(
        m.voices
            .iter()
            .any(|v| v.request.follow == Some((17, AudioEvent::MoveLoop)))
    );
    assert!(
        m.voices
            .iter()
            .any(|v| v.request.follow.is_none() && v.current == 2)
    );
    let mut hidden = packet(3, 2, Fog);
    hidden.entities[0].turret_facing = Some(4);
    p.follow_motion(&c, &d, &hidden, |_| false);
    m.receive(&rx);
    assert!(m.voices.is_empty());
}

#[test]
fn authorized_sources_follow_mix_and_stop_across_pause_and_lost_sight() {
    let (c, mut p, mut m, rx) = fixture(8);
    let camera = crate::Camera {
        center: [30., 20.],
        size: [200., 100.],
        zoom: 1.,
    };
    let view = |camera: &crate::Camera| Listener::new(camera, [0., 0., 200., 100.], &c).unwrap();
    p.set_listener(view(&camera));
    let a = packet(0, 0, Visible);
    let b = packet(1, 1, Visible);
    assert!(
        c.events
            .contains_key(&(AudioEvent::MoveLoop, Some(b.entities[0].template_id)))
    );
    p.follow_motion(&c, &a, &b, |_| false);
    m.receive(&rx);
    assert_eq!(m.voices.len(), 1);
    assert_eq!(m.voices[0].current, 0);
    let initial = m.voices[0].gains;
    p.set_paused(true);
    p.set_listener(view(&crate::Camera {
        center: [-50., 20.],
        ..camera
    }));
    m.receive(&rx);
    assert!(m.voices[0].gains[0] < initial[0]);
    assert_eq!(m.next_frame(), [0; 2]);
    assert_eq!(m.voices[0].position, 0);
    p.set_paused(false);
    m.next_frame();
    m.next_frame();
    assert_eq!(m.voices[0].current, 1);
    let d = packet(2, 2, Visible);
    p.follow_motion(&c, &b, &d, |_| false);
    m.receive(&rx);
    assert_eq!(m.voices[0].current, 1);
    assert_eq!(
        m.voices[0].request.source,
        Some(crate::project_entity(&d.entities[0]))
    );
    let e = packet(3, 2, Visible);
    p.follow_motion(&c, &d, &e, |_| false);
    m.receive(&rx);
    assert_eq!(m.voices[0].current, 2);
    assert_eq!(m.voices[0].request.follow, None);
    p.set_paused(true);
    p.follow_motion(&c, &e, &packet(4, 2, Fog), |_| false);
    m.receive(&rx);
    assert!(
        m.voices.is_empty(),
        "even the decay is subject to live fog permission"
    );
}

#[test]
fn revoke_survives_full_channel_and_observer_changes() {
    let (c, mut p, mut m, rx) = fixture(1);
    let a = packet(0, 1, Visible);
    let b = packet(1, 2, Visible);
    p.follow_motion(&c, &a, &b, |_| false);
    // Still queued, now hidden. Revocation must not need another message.
    let hidden = packet(2, 2, Unexplored);
    p.follow_motion(&c, &b, &hidden, |_| false);
    m.receive(&rx);
    assert!(m.voices.is_empty());
    let visible = packet(3, 1, Visible);
    let absent = RenderFramePacket {
        entities: vec![],
        ..packet(4, 0, Visible)
    };
    p.follow_motion(&c, &hidden, &visible, |_| false);
    m.receive(&rx);
    assert_eq!(m.voices.len(), 1);
    p.follow_motion(&c, &visible, &absent, |_| false);
    m.receive(&rx);
    assert!(
        m.voices.is_empty(),
        "a lost actor cannot play the landing sound"
    );
    p.follow_motion(&c, &visible, &packet(4, 2, Visible), |_| false);
    let mut switched = packet(5, 2, Visible);
    switched.observer = Some(1);
    p.follow_motion(&c, &visible, &switched, |_| false);
    assert!(p.reset_pending);
    m.receive(&rx);
    assert!(m.voices.is_empty());
    switched.fog.as_mut().unwrap().observer = 1;
    p.follow_motion(&c, &switched, &switched, |_| false);
    m.receive(&rx);
    assert!(!p.reset_pending);
}

#[test]
fn current_and_explored_audio_filter_before_admission_and_after_start() {
    let (c, mut p, mut m, rx) = fixture(8);
    let mut t = trigger(&c, "priority", 1);
    let mut at = packet(1, 2, Fog);
    at.entities[0].template_id = 0;
    let basis = packet(0, 2, Fog);
    p.follow_motion(&c, &basis, &at, |_| false);
    let mut scheduler = AudioScheduler::new(c.clone());
    let id = |mode| {
        c.sounds
            .iter()
            .position(|s| s.asset == "priority" && s.spatial.visibility == mode)
            .unwrap() as u32
    };
    use crate::presentation::audio::SourceVisibility;
    t.sound = id(SourceVisibility::Explored);
    let hidden = AudioTrigger {
        sound: id(SourceVisibility::Visible),
        sequence: 2,
        ..t
    };
    let b = scheduler.advance_in_view(&at, &[], &[t, hidden], None);
    assert_eq!(b.dropped, 1);
    assert_eq!(b.starts[0].trigger, t);
    p.submit(&b);
    m.receive(&rx);
    assert_eq!(m.voices.len(), 2, "authorized ambient and shot");
    let mut dark = packet(2, 2, Unexplored);
    dark.entities[0].template_id = 0;
    p.follow_motion(&c, &at, &dark, |_| false);
    m.receive(&rx);
    assert!(m.voices.is_empty());
    let ui = AudioTrigger {
        sequence: spatial::GLOBAL_PROMPT,
        frame: 2,
        ..hidden
    };
    assert_eq!(
        scheduler
            .advance_in_view(&dark, &[], &[ui], None)
            .starts
            .len(),
        1
    );
}

#[test]
fn fog_policy_is_checked_and_not_accepted_for_voice_or_score() {
    let symbols = engine_schema::compile_ini("rules.ini", "").unwrap().symbols;
    for x in [
        "Visibility=Never",
        "Visibility=Visible\nChannel=EVA",
        "Channel=Music\nVisibility=Explored",
    ] {
        let text = format!("[Sound:A]\nAsset=a\nDuration=1\n{x}\n");
        assert!(AudioConfig::compile("audio.ini", &text, &symbols).is_err());
    }
}

#[test]
fn rapid_visibility_changes_do_not_transfer_a_revoked_loop_grant() {
    let (c, mut p, mut m, rx) = fixture(8);
    let a = packet(0, 1, Visible);
    let b = packet(1, 2, Visible);
    let cull = packet(2, 2, Unexplored);
    let back = packet(3, 1, Visible);
    p.follow_motion(&c, &a, &b, |_| false);
    p.follow_motion(&c, &b, &cull, |_| false);
    p.follow_motion(&c, &cull, &back, |_| false);
    m.receive(&rx);
    assert_eq!(m.voices.len(), 1);
    assert_eq!(
        m.voices[0].request.source,
        Some(crate::project_entity(&back.entities[0]))
    );
}

#[test]
fn standalone_submissions_recycle_finished_grants() {
    let (c, mut p, mut m, rx) = fixture(8);
    let t = trigger(&c, "priority", 1);
    let mut scheduler = AudioScheduler::new(c.clone());
    let frame = packet(1, 2, Visible);
    let batch = scheduler.advance_in_view(&frame, &[], &[t], None);
    for _ in 0..(3 * VOICES) {
        p.submit(&batch);
        m.receive(&rx);
        assert_eq!(m.voices.len(), 1);
        m.voices.clear();
    }
}

#[test]
fn jumps_and_missing_ticks_neither_start_nor_resume_a_motion_loop() {
    for gap in [true, false] {
        let (mut cfg, mut player, mut mixer, rx) = fixture(8);
        cfg.move_hold_frames = 3;
        let start = packet(0, 0, Visible);
        let moving = packet(1, 1, Visible);
        player.follow_motion(&cfg, &start, &moving, |_| false);
        mixer.receive(&rx);
        assert_eq!(mixer.voices.len(), 1);
        let mut jumped = packet(if gap { 3 } else { 2 }, 2, Visible);
        if !gap {
            jumped.entities[0].teleport_seq = Some(1);
        }
        player.follow_motion(&cfg, &moving, &jumped, |_| false);
        mixer.receive(&rx);
        assert!(
            mixer.voices.is_empty(),
            "active loop must not travel over a discontinuity"
        );
        let mut idle = jumped.clone();
        idle.frame += 1;
        player.follow_motion(&cfg, &jumped, &idle, |_| false);
        mixer.receive(&rx);
        assert!(mixer.voices.is_empty(), "stationary arrival is silent");
        let mut next = idle.clone();
        next.frame += 1;
        next.entities[0].z += 1 << 30;
        player.follow_motion(&cfg, &idle, &next, |_| false);
        mixer.receive(&rx);
        assert_eq!(mixer.voices.len(), 1, "fresh vertical motion starts again");
    }
}

#[test]
fn movement_loops_share_the_grace_period_but_drop_immediately_on_concealment() {
    for hidden in [false, true] {
        let (mut c, mut p, mut m, rx) = fixture(8);
        c.move_hold_frames = 3;
        let mut last = packet(0, 0, Visible);
        for tick in 1..=5 {
            let hide = hidden && tick == 3;
            let next = packet(tick, 2, if hide { Fog } else { Visible });
            p.follow_motion(&c, &last, &next, |_| false);
            m.receive(&rx);
            if hide {
                assert!(m.voices.is_empty());
                break;
            }
            assert_eq!(m.voices.len(), 1);
            assert_eq!(
                m.voices[0].request.follow,
                (tick < 5).then_some((17, AudioEvent::MoveLoop))
            );
            last = next;
        }
    }
}
