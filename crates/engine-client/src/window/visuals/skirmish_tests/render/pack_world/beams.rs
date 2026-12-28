// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::window::visuals::Shape;
use engine_math::SimFixed;
use engine_sim::Position;

pub(super) fn spawn(w: &mut World, name: &str, owner: HouseId, at: [i32; 2]) -> EntityId {
    let before = collect(&w.host, owner, name);
    spawn_now(w, name, owner, at);
    collect(&w.host, owner, name)
        .into_iter()
        .find(|e| !before.contains(e))
        .unwrap_or_else(|| {
            let cell = engine_map::CellCoord {
                x: w.anchor.x + at[0],
                y: w.anchor.y + at[1],
            };
            panic!(
                "spawn {name} {at:?} on {:?}, diagnostics {:?}, events {:?}",
                w.host.map().cell(cell),
                w.host.sim().diagnostics(),
                w.host.sim().presentation_events()
            )
        })
}

pub(super) fn spawn_now(w: &mut World, name: &str, owner: HouseId, at: [i32; 2]) {
    let center = |x: i32| SimFixed::from_bits((i64::from(x) << 32) + (1 << 31));
    w.host
        .step(&[Command::Spawn {
            house: owner,
            template: w.host.symbols().template(name).unwrap(),
            position: Position {
                x: center(w.anchor.x + at[0]),
                y: center(w.anchor.y + at[1]),
            },
        }])
        .unwrap();
}
pub(super) fn place(w: &mut World, name: &str, at: [i32; 2]) -> EntityId {
    let caster = spawn(w, name, PLAYER, at);
    let ability = w.host.symbols().ability("Ability_PlaceBuilding").unwrap();
    w.host
        .step(&[Command::RequestAbility {
            house: PLAYER,
            caster: caster.into(),
            ability,
        }])
        .unwrap();
    let cast = w.host.sim().cast_sessions(caster)[0].id;
    assert!(
        w.host
            .sim()
            .preview_blueprint_at(PLAYER, caster, cell(w.anchor.x + at[0], w.anchor.y + at[1]))
            .unwrap()
            .valid,
        "invalid placement for {name} at {at:?}"
    );
    let target = AbilityTarget::Cell(cell(w.anchor.x + at[0], w.anchor.y + at[1]));
    w.host
        .step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: PLAYER,
            caster: caster.into(),
            cast,
            target,
        }])
        .unwrap();
    assert!(
        w.host.sim().cast_sessions(caster).is_empty(),
        "place {name} {at:?}"
    );
    assert_eq!(w.host.sim().is_blueprint_pending(caster), Some(false));
    caster
}
#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_skirmish_beam_mounts() {
    let mut w = World::match_view(
        "[Settings]\nSide=0\nColor=1\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "AMCV",
        "AMCV_Deploy",
        "GACNST",
    );
    w.host.enable_presentation();
    let plants = [
        place(&mut w, "GAPOWR", [-2, 0]),
        place(&mut w, "GAPOWR", [-2, 2]),
    ];
    let link = place(&mut w, "ATESLA", [2, 6]);
    let main = place(&mut w, "ATESLA", [5, 4]);
    for _ in 0..85 {
        w.host.step(&[]).unwrap();
    }
    w.frame = w.host.snapshot_for(PLAYER, None);
    let b = w
        .frame
        .entities
        .iter()
        .find(|e| e.handle == Handle(main.to_wire()))
        .unwrap();
    w.camera.center = project(
        b.x as f32 / crate::Q32 as f32,
        b.y as f32 / crate::Q32 as f32,
        b.z as f32 / crate::Q32 as f32,
    );
    w.camera.center[0] += 15.;
    w.camera.zoom = 2.;
    w.camera.size = [948., 504.];
    let tower = Handle(main.to_wire());
    let source = Handle(link.to_wire());
    let idle = w.draw("prism", "idle");
    assert!(
        counter(&w.host, ScopeTarget::House(PLAYER), "Power_Supply")
            >= counter(&w.host, ScopeTarget::House(PLAYER), "Power_Demand")
    );
    let recording = std::env::var_os("VERA_TEST_ARTIFACT_DIR").is_some();
    let head = |w: &World| {
        w.visuals
            .sprites
            .instances
            .iter()
            .filter(|s| s.entity == tower && s.pickable && !s.primary)
            .count()
    };
    assert!(head(&w) > 0);
    let mut shot = None;
    let target = spawn(&mut w, "HTNK", OPPONENT, [11, 4]);
    for i in 0..67 {
        if i != 0 {
            w.host.step(&[]).unwrap();
        }
        w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
        let cues = &w.frame.transient_fx.cues;
        let fired = cues
            .iter()
            .any(|c| matches!(c.kind,CueKind::WeaponFired{source,..} if source==tower));
        if fired {
            assert_eq!(shot.replace(i), None);
            assert!(cues.iter().any(|c|matches!(c.kind,CueKind::Assisted{source:s,receiver,..} if s==source&&receiver==tower)));
        }
        if !recording && !matches!(i, 0 | 14 | 28 | 43 | 59) && !fired {
            w.visuals
                .update_with_terrain(&w.frame, cues, &[], Some(&w.index), Some(&w.host))
                .unwrap();
            continue;
        }
        let pixels = w.draw("prism", &format!("{i:03}"));
        assert!(head(&w) > 0, "missing tower head at {i}");
        let beams = w
            .visuals
            .effects
            .iter()
            .filter_map(|v| {
                if let Shape::StyledBeam {
                    from, to, style, ..
                } = v.shape
                {
                    Some((from, to, style))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        if fired {
            assert_eq!(beams.len(), 2);
            let &(a, b, link) = beams.iter().find(|v| v.2.target_muzzle.is_some()).unwrap();
            let &(p, q, main) = beams.iter().find(|v| v.2.target_muzzle.is_none()).unwrap();
            assert_eq!(b, p, "relay must end at the same world position that fires");
            let lens = |x: i32, y: i32| {
                [
                    (w.anchor.x + x) as f32 - 34. / 256.,
                    (w.anchor.y + y) as f32 - 34. / 256.,
                    q[2] + 378. / 256.,
                ]
            };
            assert_eq!(a, lens(2, 6));
            assert_eq!(p, lens(5, 4));
            assert_eq!(link.width, 3);
            assert_eq!(main.supported_width, Some(5));
            assert!(main.house_color && link.house_color);
            assert_eq!(main.core, link.core);
            // Both lenses and the outgoing ray are lit on top of the actual building art.
            for [x, y] in [[144, 75], [444, 105], [624, 268]] {
                assert!(
                    (y - 2..=y + 2).any(|v| (x - 2..=x + 2).any(|u| {
                        let k = 4 * (v * 948 + u);
                        pixels[k + 1] > 180 && pixels[k + 1] > idle[k + 1].saturating_add(30)
                    })),
                    "unlit beam at {x},{y}"
                );
            }
            assert!(
                !w.visuals
                    .effects
                    .iter()
                    .any(|v| matches!(v.shape, Shape::Flare { .. }))
            );
        }
        if i >= 43 {
            assert!(beams.is_empty());
        }
        if i == 59 {
            let smoke=w.visuals.effects.iter().filter(|e|matches!(e.shape,Shape::Particle{motion:Some(ref s),..} if s.spec.animation.is_some())).count();
            assert_eq!(smoke, 4);
            // The SHP decoder trims transparent margins. Test the smoke over the road,
            // not the dimensions of the resulting atlas rectangle.
            let cloud = (280..380)
                .flat_map(|y| (763..841).map(move |x| 4 * (948 * y + x)))
                .filter(|&k| pixels[k].abs_diff(idle[k]) > 16)
                .count();
            assert!(cloud > 300, "smoke pixels: {cloud}");
        }
    }
    assert_eq!(shot, Some(28));
    assert_eq!(w.host.sim().health(target), Some((100, 400)));
    let sell = w.host.symbols().ability("Structure_Sell").unwrap();
    w.host
        .step(&plants.map(|caster| Command::RequestAbility {
            house: PLAYER,
            caster: caster.into(),
            ability: sell,
        }))
        .unwrap();
    w.frame = w.host.snapshot_for(PLAYER, None);
    let unpowered = w.draw("prism", "offline");
    assert!(head(&w) > 0);
    assert_eq!(
        counter(&w.host, ScopeTarget::House(PLAYER), "Power_Supply"),
        0
    );
    for _ in 0..8 {
        w.host.step(&[]).unwrap();
    }
    w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
    let still = w.draw("prism", "paused");
    for y in 74..128 {
        let k = (y * 948 + 415) * 4;
        assert_eq!(
            unpowered[k..k + 220],
            still[k..k + 220],
            "paused head row {y}"
        );
    }
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_world_wave_fixture() {
    use crate::window::visuals::effects::{Effect, Shape};
    let mut w = World::alamo();
    w.camera.zoom = 2.;
    w.camera.size = [720., 408.];
    let origin = w
        .frame
        .entities
        .iter()
        .find(|e| e.handle == w.yard)
        .unwrap();
    let [x, y, z] = [origin.x, origin.y, origin.z].map(|v| v as f32 / crate::Q32 as f32);
    // M9/M10 own the actual source units. This display-only fixture never
    // attaches a weapon to an unrelated unit or sends an order.
    let ini = "[BeamVisual:Wave]\nKind=Refraction\nTicks=24\nWidth=48\nAmplitude=7\nCycles=4\nTapered=yes\nTint=16\nColor=92C0FF\n";
    let compiled = engine_schema::compile_ini("fixture", "[Entity:Sample]").unwrap();
    let style = VisualConfig::compile("fixture", ini, &compiled.rules, &compiled.symbols)
        .unwrap()
        .beam_styles["wave"];
    let still = w.draw("refraction", "00");
    let start = w.frame.frame;
    w.visuals.effects.push(Effect {
        shape: Shape::StyledBeam {
            from: [x - 1.7, y + 3.5, z + 0.6],
            to: [x + 4.3, y - 1.5, z + 0.6],
            style,
            source: None,
            lift: [0.; 2],
            seed: 1,
        },
        color: [1.; 3],
        frame: start,
        duration: style.ticks.into(),
    });
    let recording = std::env::var_os("VERA_TEST_ARTIFACT_DIR").is_some();
    for step in 1..=24 {
        w.frame.frame = start + step;
        if step != 1 && step != 24 && !recording {
            continue;
        }
        let pixels = w.draw("refraction", &format!("{step:02}"));
        if step == 1 {
            let moved = still
                .as_chunks::<4>()
                .0
                .iter()
                .zip(pixels.as_chunks::<4>().0.iter())
                .filter(|(a, b)| a[0].abs_diff(b[0]) > 16)
                .count();
            assert!(moved > 2000, "{moved} displaced pixels");
        }
    }
    assert!(
        w.visuals
            .effects
            .iter()
            .all(|v| !matches!(v.shape, Shape::StyledBeam { .. }))
    );
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_skirmish_tesla_charge() {
    let mut w = World::match_view(
        "[Settings]\nSide=5\nColor=2\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "SMCV",
        "SMCV_Deploy",
        "NACNST",
    );
    w.host.enable_presentation();
    place(&mut w, "NAPOWR", [-3, 0]);
    let main = place(&mut w, "TESLA", [5, 4]);
    let helper = spawn(&mut w, "SHK", PLAYER, [4, 5]);
    for _ in 0..85 {
        w.host.step(&[]).unwrap();
    }
    let target = spawn(&mut w, "HTNK", OPPONENT, [11, 4]);
    w.frame = w.host.snapshot_for(PLAYER, None);
    let tower = Handle(main.to_wire());
    let b = w.frame.entities.iter().find(|e| e.handle == tower).unwrap();
    w.camera.center = project(
        b.x as f32 / crate::Q32 as f32,
        b.y as f32 / crate::Q32 as f32,
        b.z as f32 / crate::Q32 as f32,
    );
    w.camera.center[0] += 60.;
    w.camera.zoom = 2.;
    w.camera.size = [744., 446.];
    let recording = std::env::var_os("VERA_TEST_ARTIFACT_DIR").is_some();
    let mut fire = None;
    let mut first_charge = None;
    let mut poses = Vec::new();

    for i in 0..52 {
        if i > 0 {
            w.host.step(&[]).unwrap();
        }
        w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
        let cues = &w.frame.transient_fx.cues;
        let fired = cues
            .iter()
            .any(|c| matches!(c.kind,CueKind::WeaponFired{source,..} if source==tower));
        let linked=cues.iter().any(|c|matches!(c.kind,CueKind::Assisted{source,receiver,..} if source==Handle(helper.to_wire())&&receiver==tower));
        if fired {
            assert_eq!(fire.replace(i), None)
        }

        if linked {
            first_charge.get_or_insert(i);
        }
        if !recording && !linked && !fired && i != 0 {
            w.visuals
                .update_with_terrain(&w.frame, cues, &[], Some(&w.index), Some(&w.host))
                .unwrap();
        } else {
            w.draw("coil", &format!("{i:02}"));
        }
        if let Some(n) = first_charge {
            let pose = w
                .visuals
                .sprites
                .instances
                .iter()
                .find(|s| s.entity == Handle(helper.to_wire()) && s.primary)
                .unwrap()
                .frame
                .clone();
            let j = usize::try_from(i - n).unwrap();
            if j < 6 {
                poses.push(pose)
            } else if j < 25 {
                assert!(
                    poses.iter().all(|p| pose.rgba() != p.rgba()),
                    "unexpected repeated fire action {i}"
                );
            }
        }
        if fired || linked {
            let muzzle = if fired {
                tower
            } else {
                Handle(helper.to_wire())
            };
            assert!(w.visuals.effects.iter().any(|e| matches!(e.shape,Shape::StyledBeam{source,style,..} if source.is_none() && e.frame==w.frame.frame+u64::from(style.delay) && style.delay==if fired{0}else{2} && style.color==[252,252,84] && style.width==1 && !style.fade)),"electric cast {muzzle:?} at {i}");
            if linked {
                let body = w.visuals.animation.visible(muzzle).unwrap();
                assert!(body.facing != 0, "helper must be turned toward receiver");
            }
        }
    }
    assert_eq!(fire, Some(28));
    assert_eq!(first_charge, Some(14));
    assert_eq!(poses.len(), 6);
    assert_eq!(w.host.sim().health(target), Some((100, 400)));
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_skirmish_tesla_direct() {
    let mut w = World::match_view(
        "[Settings]\nSide=5\nColor=2\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "SMCV",
        "SMCV_Deploy",
        "NACNST",
    );
    w.host.enable_presentation();
    let soldier = spawn(&mut w, "SHK", PLAYER, [5, 5]);
    for _ in 0..70 {
        w.host.step(&[]).unwrap();
    }
    w.frame = w.host.snapshot_for(PLAYER, None);
    let actor = Handle(soldier.to_wire());
    let body = w.frame.entities.iter().find(|e| e.handle == actor).unwrap();
    w.camera.center = project(
        body.x as f32 / crate::Q32 as f32,
        body.y as f32 / crate::Q32 as f32,
        body.z as f32 / crate::Q32 as f32,
    );
    w.camera.center[0] += 45.;
    w.camera.center[1] -= 10.;
    w.camera.zoom = 3.;
    w.camera.size = [596., 340.];
    let mut shot = None;
    let mut target = None;
    let mut lit = 0;
    let mut facing = Vec::new();
    let mut poses = Vec::new();
    let mut peak = 0;
    let recording = std::env::var_os("VERA_TEST_ARTIFACT_DIR").is_some();
    for i in 0..48 {
        if i == 6 {
            target = Some(spawn(&mut w, "HTNK", OPPONENT, [7, 4]))
        } else {
            w.host.step(&[]).unwrap();
        }
        w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
        for c in &w.frame.transient_fx.cues {
            if let CueKind::WeaponFired { source, .. } = c.kind
                && source == actor
            {
                assert_eq!(shot.replace(i), None)
            }
            assert!(!matches!(c.kind, CueKind::Assisted { .. }));
        }
        let pixels = if recording || matches!(i, 8..=24) {
            w.draw("discharge", &format!("{i:02}"))
        } else {
            w.visuals
                .update_with_terrain(
                    &w.frame,
                    &w.frame.transient_fx.cues,
                    &[],
                    Some(&w.index),
                    Some(&w.host),
                )
                .unwrap();
            Vec::new()
        };
        let particles = w
            .visuals
            .effects
            .iter()
            .filter(|e| matches!(&e.shape,Shape::Particle{motion:Some(s),..} if s.key.0==actor))
            .count();
        if i == 8 {
            assert!((3..=5).contains(&particles));
        }
        if !(8..30).contains(&i) {
            assert_eq!(particles, 0);
        }
        if (8..22).contains(&i) {
            let sprites = w.visuals.sprites.instances.clone();
            assert!(
                sprites
                    .iter()
                    .any(|s| s.entity.0 == u64::MAX && !s.frame.writes_depth())
            );
            w.visuals
                .sprites
                .instances
                .retain(|s| s.entity.0 != u64::MAX);
            let without = w.render_scene();
            let covered = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .zip(without.as_chunks::<4>().0.iter())
                .filter(|(p, q)| p != q)
                .count();
            assert!(covered > 0);
            peak = peak.max(covered);
            w.visuals.sprites.instances = sprites;
        }
        let seen = w.visuals.animation.visible(actor).unwrap();
        let pose = w
            .visuals
            .sprites
            .instances
            .iter()
            .find(|s| s.entity == actor && s.primary)
            .unwrap()
            .frame
            .clone();
        let idx = poses
            .iter()
            .position(|s: &std::sync::Arc<crate::sprite::SpriteFrame>| s.rgba() == pose.rgba())
            .unwrap_or_else(|| {
                poses.push(pose);
                poses.len() - 1
            });
        if (6..12).contains(&i) {
            assert_eq!(idx, i - 5);
            assert_ne!(seen.facing, 0);
        } else if i < 36 {
            assert_eq!(idx, 0);
        }
        if let Some(t) = target.and_then(|t| {
            w.frame
                .entities
                .iter()
                .find(|e| e.handle == Handle(t.to_wire()))
        }) {
            let turret = t.turret_facing.unwrap();
            facing.push(turret);
        }
        let ray = w.visuals.effects.iter().find_map(|e| match e.shape {
            Shape::StyledBeam {
                style,
                source: None,
                ..
            } => Some(style),
            _ => None,
        });
        if let Some(style) = ray {
            assert_eq!(style.color, [80, 80, 252]);
            assert_eq!(style.core, [252; 3]);
            assert_eq!(style.width, 1);
            assert!(!style.follow);
            let blue = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| {
                    p[0].abs_diff(80) < 3 && p[1].abs_diff(80) < 3 && p[2].abs_diff(252) < 3
                })
                .count();
            assert!(blue > 0, "no fork at {i}");
            lit += 1;
        }
    }
    assert_eq!(lit, 17);
    assert!(peak > 1000, "contact sprite hidden: {peak}");
    // The initial passive scan is spread across births. From acquisition on,
    // every frame advances by the authored ROT, clamping at the target.
    let first = facing.iter().position(|&angle| angle != 0).unwrap();
    assert!(first <= usize::from(w.host.rules().diplomacy.unwrap().initial_scan_spread));
    assert!(facing.len() >= first + 23);
    for (step, &angle) in facing[first..].iter().enumerate() {
        assert_eq!(usize::from(angle), ((step + 1) * 5 * 256).min(28978));
    }
    assert_eq!(shot, Some(8));
    assert_eq!(w.host.sim().health(target.unwrap()), Some((350, 400)));
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_skirmish_turret_reaction() {
    let mut w = World::match_view(
        "[Settings]\nSide=5\nColor=2\nBases=Yes\nUnitCount=0\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "SMCV",
        "SMCV_Deploy",
        "NACNST",
    );
    w.host.enable_presentation();
    let tank = spawn(&mut w, "HTNK", PLAYER, [5, 5]);
    let actor = Handle(tank.to_wire());
    w.frame = w.host.snapshot_for(PLAYER, None);
    let body = w.frame.entities.iter().find(|e| e.handle == actor).unwrap();
    w.camera.center = project(
        body.x as f32 / crate::Q32 as f32,
        body.y as f32 / crate::Q32 as f32,
        body.z as f32 / crate::Q32 as f32,
    );
    w.camera.center[1] -= 12.;
    w.camera.zoom = 4.;
    w.camera.size = [360., 238.];
    let recording = std::env::var_os("VERA_TEST_ARTIFACT_DIR").is_some();
    for (group, [x, y]) in [("forward", [3, 0]), ("side", [0, 3]), ("back", [-3, 0])] {
        let cmd = Command::ForceAttack {
            house: PLAYER,
            entities: vec![tank],
            target: AbilityTarget::Cell(cell(w.anchor.x + 5 + x, w.anchor.y + 5 + y)),
        };
        let mut fired = None;
        let mut frames = std::collections::VecDeque::new();
        for i in 0..140 {
            w.host
                .step(if i == 4 {
                    std::slice::from_ref(&cmd)
                } else {
                    &[]
                })
                .unwrap();
            w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
            let cues = &w.frame.transient_fx.cues;
            if cues
                .iter()
                .any(|c| matches!(c.kind,CueKind::WeaponFired{source,..} if source==actor))
            {
                assert!(fired.replace(i).is_none());
            }
            w.visuals
                .update_with_terrain(&w.frame, cues, &[], Some(&w.index), Some(&w.host))
                .unwrap();
            if recording {
                let pixels = w.render_scene();
                if fired.is_none() && frames.len() == 4 {
                    frames.pop_front();
                }
                frames.push_back(pixels);
            }
            if let Some(start) = fired {
                let tilt = w
                    .visuals
                    .body_samples
                    .iter()
                    .find(|s| s.entity.handle == actor && !s.turret)
                    .and_then(|s| s.rock)
                    .map(|(_, current)| current)
                    .unwrap_or_default();
                let base = w
                    .visuals
                    .sprites
                    .instances
                    .iter()
                    .find(|s| s.entity == actor && s.primary)
                    .unwrap()
                    .position;
                let recoil = w
                    .visuals
                    .sprites
                    .instances
                    .iter()
                    .filter(|s| s.entity == actor)
                    .map(|s| {
                        let dx = s.position[0] - base[0];
                        let dy = s.position[1] - base[1];
                        assert!(
                            dx * x as f32 + dy * y as f32 <= 0.001,
                            "barrel moved away from hull {group}"
                        );
                        dx.hypot(dy)
                    })
                    .fold(0.0_f32, f32::max);
                // YRBarrelStyle has no hold. The 32-lepton stroke returns
                // eight leptons per tick (src/techno.cpp, RecoilData::Update).
                let expected = [32., 24., 16., 8.]
                    .get((i - start) as usize)
                    .copied()
                    .unwrap_or(0.)
                    / 256.;
                assert!(
                    (recoil - expected).abs() < 0.001,
                    "barrel {group} {i} {recoil}"
                );
                if i == start {
                    assert!(
                        tilt[0] as i32 * x - tilt[1] as i32 * y > 0,
                        "wrong tilt {group} {tilt:?}"
                    );
                } else if i - start >= 4 {
                    assert_eq!(tilt, [0, 0]);
                }
                if i - start == 11 {
                    break;
                }
            }
        }
        assert!(fired.is_some(), "no shot {group}");
        for (i, frame) in frames.iter().enumerate() {
            capture::png(group, &format!("{i:02}"), [360, 238], frame);
        }
    }
}
