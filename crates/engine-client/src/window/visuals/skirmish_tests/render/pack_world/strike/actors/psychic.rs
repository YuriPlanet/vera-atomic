// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! PsiWave and SuperPsiWave release once per deployment, including empty casts.
//! See rulesmd.ini [PsiPulse]/[SuperPsiPulse], artmd.ini [YuriSequence],
//! [YuriXSequence], [RING1], src/infantry.cpp and src/anim.cpp.
use super::*;
use crate::{
    app::skirmish::pack::scenario_file, presentation::audio::AudioConfig, sprite::SpriteFrame,
    window::audio::AudioFeedback,
};
use engine_render_proto::fx::Point;

const RING: &str = "Anim_PulseRing";
const LIFETIME: u32 = 21 * 3;

struct Pulse {
    actor: &'static str,
    ability: &'static str,
    notice: &'static str,
    first: u32,
    port: [f32; 2],
}

struct Probe {
    ring: Vec<Arc<SpriteFrame>>,
    audio: AudioConfig,
    feedback: AudioFeedback,
}

impl Probe {
    fn new(w: &mut World) -> Self {
        let (cfg, assets) = w.visuals.assets.as_mut().unwrap();
        let id = cfg
            .animations
            .clips
            .iter()
            .position(|c| c.name == RING)
            .unwrap();
        let clip = &cfg.animations.clips[id];
        assert_eq!(clip.visual.image, "ring1.shp");
        assert_eq!(clip.visual.idle.frames, 21);
        assert_eq!(clip.duration(), u64::from(LIFETIME));
        let ring = (0..21)
            .map(|i| assets.animation_frame(cfg, id, i).unwrap().frame)
            .collect();
        let text = crate::ini::read_bundle(&scenario_file("audio.ini"), 2 * 1024 * 1024).unwrap();
        Self {
            ring,
            audio: AudioConfig::compile("audio", &text, w.host.symbols()).unwrap(),
            feedback: AudioFeedback::default(),
        }
    }

    // Check the real notice route and the independent weapon-cue route together.
    // Re-observing a tick must not enqueue another weapon report or ring edge.
    fn observe(&mut self, w: &mut World, expected: Option<Point>, age: Option<u32>) {
        let frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
        let cues = &frame.transient_fx.cues;
        let is_report = |id| self.audio.sound(id).unwrap().asset == "iyurat2a";
        assert!(!self.audio.triggers(cues).iter().any(|t| is_report(t.sound)));
        for pass in 0..2 {
            let feedback =
                self.feedback
                    .triggers(&self.audio, &w.host, &w.frame, &frame, cues, None);
            let reports: Vec<_> = feedback
                .iter()
                .filter(|t| is_report(t.sound))
                .map(|t| (t.frame, t.position))
                .collect();
            let wanted = expected.filter(|_| pass == 0).map(|pos| (frame.frame, pos));
            assert_eq!(reports, wanted.as_slice(), "report age={age:?} pass={pass}");
        }
        w.frame = frame;
        for pass in 0..2 {
            sample(w);
            let edges: Vec<_> = w
                .visuals
                .animation_pool
                .take_sounds()
                .into_iter()
                .filter(|e| e.name == RING)
                .map(|e| (e.frame, e.start))
                .collect();
            let wanted = age
                .filter(|&t| pass == 0 && (t == 0 || t == LIFETIME))
                .map(|t| (w.frame.frame, t == 0));
            assert_eq!(edges, wanted.as_slice(), "ring age={age:?} pass={pass}");
        }
    }

    fn drawn(&self, w: &World) -> Vec<usize> {
        w.visuals
            .sprites
            .instances
            .iter()
            .enumerate()
            .filter_map(|(i, sprite)| {
                self.ring
                    .iter()
                    .any(|art| Arc::ptr_eq(art, &sprite.frame))
                    .then_some(i)
            })
            .collect()
    }
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_psychic_pulses_play_one_visible_ring_and_deploy_strip_per_release() {
    let mut w = World::match_view(
        "[Settings]\nSide=9\nColor=1\nBases=Yes\nUnitCount=0\nAIPlayers=1\nFogOfWar=Yes\n[HouseHandicaps]\nMulti2=1\n",
        "PCV",
        "PCV_Deploy",
        "YACNST",
    );
    w.host.enable_presentation();
    w.visuals.set_animation_rate(15);
    w.camera.size = [440., 280.];
    w.camera.zoom = 1.5;
    let mut probe = Probe::new(&mut w);
    for pulse in [
        Pulse {
            actor: "YURI",
            ability: "PsiWave",
            notice: "Control_PulseReleased",
            first: 292,
            port: [15., 140.],
        },
        Pulse {
            actor: "YURIPR",
            ability: "SuperPsiWave",
            notice: "Control_SuperPulseReleased",
            first: 265,
            port: [10., 330.],
        },
    ] {
        pulse.hidden(&mut w, &mut probe);
        let actor = beams::spawn(&mut w, pulse.actor, PLAYER, [5, 4]);
        pulse.release(&mut w, &mut probe, actor, &[]);
        // Mind-control-resistant infantry let the pulse itself decide both deaths.
        // The distant witness keeps the enemy's sight after the targets are gone.
        let witness = beams::spawn(&mut w, "YURI", OPPONENT, [11, 4]);
        let targets = [[6, 4], [7, 4]].map(|at| beams::spawn(&mut w, "YURI", OPPONENT, at));
        pulse.release(&mut w, &mut probe, actor, &targets);
        assert_eq!(w.host.sim().health(witness), Some((100, 100)));
        w.host
            .step(&[
                Command::Despawn { entity: witness },
                Command::Despawn { entity: actor },
            ])
            .unwrap();
    }
}

impl Pulse {
    fn order(&self, w: &World, house: HouseId, actor: EntityId) -> Command {
        Command::RequestAbility {
            house,
            caster: actor.into(),
            ability: w.host.symbols().ability(self.ability).unwrap(),
        }
    }

    fn grants(&self, w: &World, actor: EntityId, observer: HouseId) -> Vec<Point> {
        let signal = w.host.symbols().tag(self.notice).unwrap();
        w.host
            .sim()
            .notices(observer)
            .filter(|n| n.tag == signal)
            .map(|n| {
                assert_eq!(n.anchor, actor);
                assert_eq!(n.template, w.host.symbols().template(self.actor).unwrap());
                Point {
                    x: n.pose.position.x.to_bits(),
                    y: n.pose.position.y.to_bits(),
                    z: n.pose.z.to_bits(),
                }
            })
            .collect()
    }

    fn hidden(&self, w: &mut World, probe: &mut Probe) {
        let remote = beams::spawn(w, self.actor, OPPONENT, [14, 5]);
        inspect(w);
        let order = self.order(w, OPPONENT, remote);
        w.host.step(&[order]).unwrap();
        assert_eq!(self.grants(w, remote, OPPONENT).len(), 1);
        assert!(self.grants(w, remote, PLAYER).is_empty());
        probe.observe(w, None, None);
        assert!(probe.drawn(w).is_empty());
        assert!(
            !w.frame
                .entities
                .iter()
                .any(|e| e.handle == Handle(remote.to_wire()))
        );
        w.host.step(&[Command::Despawn { entity: remote }]).unwrap();
    }

    fn release(&self, w: &mut World, probe: &mut Probe, actor: EntityId, targets: &[EntityId]) {
        inspect(w);
        assert!(shows(w, actor, "Ready") && probe.drawn(w).is_empty());
        for &target in targets {
            assert_eq!(w.host.sim().owner(target), Some(OPPONENT));
            assert_eq!(w.host.sim().health(target), Some((100, 100)));
        }
        let id = Handle(actor.to_wire());
        let caster = w.frame.entities.iter().find(|e| e.handle == id).unwrap();
        w.camera.center = crate::project_entity(caster);
        let [x, y, z] = [caster.x, caster.y, caster.z].map(|n| (n as f64 / crate::Q32) as f32);
        let start = w.frame.frame + 1;
        let order = [self.order(w, PLAYER, actor)];
        let mut origin = None;
        for age in 0..=LIFETIME {
            // Retry while cooling down, during and after the body's recovery.
            w.host
                .step(if matches!(age, 0 | 1 | 8 | 30) {
                    &order
                } else {
                    &[]
                })
                .unwrap();
            let ours = self.grants(w, actor, PLAYER);
            assert_eq!(
                ours.len(),
                usize::from(age == 0),
                "{} age={age}",
                self.ability
            );
            let theirs = self.grants(w, actor, OPPONENT);
            if targets.is_empty() {
                assert!(theirs.is_empty());
            } else {
                assert_eq!(theirs, ours);
                assert!(targets.iter().all(|&id| !w.host.sim().is_alive(id)));
            }
            probe.observe(w, ours.first().copied(), Some(age));
            assert_eq!(w.frame.frame, start + u64::from(age));
            let drawn = probe.drawn(w);
            assert_eq!(
                drawn.len(),
                usize::from(age < LIFETIME),
                "{} age={age}",
                self.ability
            );
            if age >= 15 {
                assert!(!shows(w, actor, "Deploy"));
                if age == 15 {
                    assert!(shows(w, actor, "Ready"));
                } else if age == LIFETIME {
                    // The second release spans the 120-tick idle interval.
                    assert!(shows(w, actor, "Ready") || shows(w, actor, "Idle1"));
                }
            }
            let Some(&index) = drawn.first() else {
                continue;
            };
            let ring = &w.visuals.sprites.instances[index];
            assert!(Arc::ptr_eq(&ring.frame, &probe.ring[(age / 3) as usize]));
            assert_eq!(ring.band, crate::sprite::DisplayBand::Air);
            assert!(!ring.primary && !ring.pickable && ring.pick_through && !ring.ignore_fog);
            assert_eq!(ring.position, *origin.get_or_insert(ring.position));
            let [fx, fy, fz] = ring.position;
            assert!(((fx - x).hypot(fy - y) - self.port[0] / 256.).abs() < 0.0001);
            assert!((fz - z - self.port[1] / 256.).abs() < 0.0001);
            if age < 15 {
                let body = body_showing(w, actor, "Deploy", Some((self.first, age)))
                    .unwrap_or_else(|| panic!("{} deploy phase {age}", self.actor));
                if age == 8 {
                    let pixels = contributions(w, [body, index]);
                    eprintln!(
                        "{} victims={} body/ring pixels={pixels:?}",
                        self.ability,
                        targets.len()
                    );
                    assert!(pixels.iter().all(|&n| n > 0));
                }
            }
        }
    }
}

// Compare each contribution independently with the unchanged real scene.
// The suppressed sprites must never become animation inventory evidence.
fn contributions(w: &mut World, parts: [usize; 2]) -> [usize; 2] {
    let actual = w.render_scene();
    let audit = w.visuals.audit.take();
    let pixels = parts.map(|index| {
        let old = std::mem::replace(&mut w.visuals.sprites.instances[index].opacity, 0.);
        let masked = w.render_scene();
        w.visuals.sprites.instances[index].opacity = old;
        actual
            .as_chunks::<4>()
            .0
            .iter()
            .zip(masked.as_chunks::<4>().0)
            .filter(|(a, b)| a != b)
            .count()
    });
    w.visuals.audit = audit;
    pixels
}
