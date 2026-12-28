// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
mod authority;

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
fn playlist_skips_missing_asset_and_muted_startup_never_opens_a_device() {
    let symbols = engine_schema::compile_ini("rules.ini", "").unwrap().symbols;
    let ini = "[MusicPlaylist]\nTracks=A,B\n[Sound:A]\nAsset=absent.wav\nDuration=1\nChannel=Music\n[Sound:B]\nAsset=tone.aud\nChannel=Music\nDuration=1";
    let config = AudioConfig::compile("audio.ini", ini, &symbols).unwrap();
    let mut player = AudioPlayer::new(Path::new(""), &AudioSource, &config);
    assert_eq!(player.decoded_count(), 1);
    for channel in [AudioChannel::Effect, AudioChannel::Eva, AudioChannel::Music] {
        player.set_volume(channel, 0);
    }
    player.start_music(&config);
    assert!(!player.attempted);
    assert_eq!(player.score.next(22050), [1; 2]);
    assert!(player.score.playable());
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
        spatial: Default::default(),
        grant: None,
        sound,
        speaker: None,
        volume: 100,
        follow: None,
        sustain: None,
        decay: None,
        variant,
        all,
        source: None,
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
    mixer.score = Score::prepare(
        &crate::presentation::audio::Playlist {
            tracks: vec![0],
            repeat: true,
        },
        &mixer.clips,
    );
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
        mix: vec![],
        sources: Default::default(),
        reset_pending: false,
        channels: vec![],
        sender: None,
        stream: None,
        attempted: false,
        paused: Arc::default(),
        eva: Arc::default(),
        score: Score::default(),
        listener: None,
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

#[test]
fn camera_moves_rebalance_and_then_release_an_active_effect() {
    let mut mixer = Mixer::new(
        Arc::new(vec![vec![Some(clip(48000, 1, &[1000; 4]))]]),
        48000,
    );
    let view = |x| {
        Listener::new(
            &crate::Camera {
                center: [x, 0.],
                size: [800., 600.],
                zoom: 1.,
            },
            [0., 0., 800., 600.],
            &AudioConfig::default(),
        )
        .unwrap()
    };
    mixer.update_listener(view(400.));
    mixer.start(Request {
        source: Some([0., 0.]),
        ..request(0, 0, false, false)
    });
    assert_eq!(mixer.next_frame(), [1000, 500]);
    mixer.update_listener(view(-400.));
    assert_eq!(mixer.next_frame(), [500, 1000]);
    mixer.update_listener(view(-1200.));
    assert_eq!(mixer.next_frame(), [0, 0]);
    assert!(mixer.voices.is_empty());
}

#[test]
fn playback_receipt_tracks_real_samples_gaps_and_speaker_generations() {
    let clips = Arc::new(vec![
        vec![Some(clip(100, 1, &[1, 2]))],
        vec![Some(clip(100, 1, &[5]))],
    ]);
    let mut m = Mixer::new(clips, 100);
    m.start(request(0, 0, false, true));
    m.next_frame();
    assert_eq!(m.eva.load(Ordering::Acquire), 2);
    m.next_frame();
    for _ in 0..49 {
        m.next_frame();
    }
    assert_eq!(m.eva.load(Ordering::Acquire), 3);
    m.next_frame();
    assert_eq!(m.eva.load(Ordering::Acquire), 0);
    let a = Request {
        speaker: Some(1),
        ..request(0, 0, false, false)
    };
    m.start(a.clone());
    m.start(a.clone());
    m.start(Request {
        sound: 1,
        ..a.clone()
    });
    m.start(Request {
        speaker: Some(1 + (1 << 32)),
        ..a
    });
    assert_eq!(m.voices.len(), 2);
    m.next_frame();
    m.next_frame();
    assert_eq!(m.next_frame(), [5, 5]);
}

#[test]
fn flight_cycles_until_stop_and_hidden_sources_do_not_play_release() {
    let clips = Arc::new(vec![vec![
        Some(clip(100, 1, &[1])),
        Some(clip(100, 1, &[2])),
        Some(clip(100, 1, &[3])),
    ]]);
    let mut m = Mixer::new(clips, 100);
    let a = Request {
        follow: Some((1, crate::presentation::audio::AudioEvent::MoveLoop)),
        sustain: Some(1),
        decay: Some(2),
        ..request(0, 0, false, false)
    };
    m.follow(a.clone());
    assert_eq!(m.next_frame(), [1, 1]);
    m.follow(a.clone());
    assert_eq!(m.next_frame(), [2, 2]);
    assert_eq!(m.next_frame(), [2, 2]);
    m.end((1, crate::presentation::audio::AudioEvent::MoveLoop));
    assert_eq!(m.next_frame(), [3, 3]);
    assert!(m.voices.is_empty());
    let permission = Arc::new(AtomicBool::new(true));
    m.follow(Request {
        grant: Some(permission.clone()),
        ..a
    });
    permission.store(false, Ordering::Release);
    m.discard_revoked();
    assert_eq!(m.next_frame(), [0, 0]);
}

#[test]
fn paused_world_audio_keeps_sample_position_but_menu_plays_and_sources_can_be_revoked() {
    let clips = Arc::new(vec![
        vec![Some(clip(100, 1, &[1, 2, 3]))],
        vec![Some(clip(100, 1, &[10]))],
    ]);
    let mut m = Mixer::new(clips, 100);
    let tracked = Request {
        follow: Some((17, crate::presentation::audio::AudioEvent::MoveLoop)),
        sustain: Some(0),
        source: Some([1., 2.]),
        ..request(0, 0, false, false)
    };
    m.follow(tracked.clone());
    assert_eq!(m.next_frame(), [1; 2]);
    m.paused.store(true, Ordering::Relaxed);
    m.start(request(1, 0, false, false));
    assert_eq!(m.next_frame(), [10; 2]);
    assert_eq!(m.next_frame(), [0; 2]);
    m.paused.store(false, Ordering::Relaxed);
    assert_eq!(m.next_frame(), [2; 2]);
    m.follow(Request {
        sound: 1,
        ..tracked
    });
    assert_eq!(m.next_frame(), [10; 2]);
    m.paused.store(true, Ordering::Relaxed);
    m.end((17, crate::presentation::audio::AudioEvent::MoveLoop));
    m.paused.store(false, Ordering::Relaxed);
    assert_eq!(m.next_frame(), [0; 2]);
    assert!(m.voices.is_empty());
}
