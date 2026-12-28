// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
#[ignore = "requires local retail assets and GPU"]
fn retail_directional_flashes_and_translucency() {
    let (host, mut view) = setup();
    let mut cues = Vec::new();
    for (row, (unit, skill)) in [
        ("E1", "E1_Primary"),
        ("E1_FormDeployed", "Para"),
        ("GAPILL", "Vulcan2"),
        ("NALASR", "Vulcan"),
        ("HTK", "FlakTrackAAGun"),
    ]
    .into_iter()
    .enumerate()
    {
        for (i, (x, y)) in RING.into_iter().enumerate() {
            let seq = cues.len() as u32;
            let a = 10 + i as i64 + row as i64 * 2;
            let b = 17 - i as i64 + row as i64 * 2;
            cues.push(Cue {
                frame: 1,
                sequence: seq,
                kind: CueKind::WeaponFired {
                    burst_index: 0,
                    port: None,
                    source: Handle(100 + u64::from(seq)),
                    source_template: host.symbols().template(unit).unwrap().0,
                    ability: host.symbols().ability(skill).unwrap().0,
                    source_pose: pose(a, b),
                    facing: 0,
                    target: None,
                    aim: pose(a + x, b + y),
                },
            });
        }
    }
    for tick in 1..=7 {
        let frame = RenderFramePacket {
            frame: tick,
            ..Default::default()
        };
        view.update(&frame, if tick == 1 { &cues } else { &[] }, &[])
            .unwrap();
        // Inspect both channels before isolating the muzzle-only pixel regression.
        let (cfg, assets) = view.assets.as_mut().unwrap();
        let hit = cfg
            .animations
            .clips
            .iter()
            .position(|c| c.name == "Anim_piffpiff")
            .unwrap();
        let expected = assets.animation_frame(cfg, hit, tick - 1).unwrap();
        let mut muzzles = view.sprites.clone();
        let mut targets = Vec::new();
        muzzles.instances.retain(|part| {
            if part.frame.rgba() == expected.frame.rgba() {
                targets.push(part.position);
                false
            } else {
                true
            }
        });
        let points: Vec<_> = cues[..32]
            .iter()
            .map(|cue| {
                let CueKind::WeaponFired { aim, .. } = cue.kind else {
                    unreachable!()
                };
                super::world(aim.position)
            })
            .collect();
        assert_eq!(targets, points, "aim points at tick {tick}");
        if tick == 1 {
            render(
                "flashes-and-hits",
                &Geometry::empty(&view.sprites),
                project(17.5, 17.5, 0.),
                512,
            );
        }
        let parts = &muzzles.instances;
        assert_eq!(
            parts.len(),
            match tick {
                1..=4 => 40,
                5 | 6 => 32,
                _ => 0,
            }
        );
        if tick <= 4 {
            let alpha = [1., 0.75, 0.5, 0.25][tick as usize - 1];
            assert!(parts[32..].iter().all(|s| s.opacity == alpha));
        }
        if tick <= 6 {
            let (cfg, assets) = view.assets.as_mut().unwrap();
            for (i, (x, y)) in RING.into_iter().enumerate() {
                let dir = [
                    "Anim_MGN",
                    "Anim_MGNE",
                    "Anim_MGE",
                    "Anim_MGSE",
                    "Anim_MGS",
                    "Anim_MGSW",
                    "Anim_MGW",
                    "Anim_MGNW",
                ][i];
                let index = cfg
                    .animations
                    .clips
                    .iter()
                    .position(|a| a.name == dir)
                    .unwrap();
                let expected = assets.animation_frame(cfg, index, tick - 1).unwrap();
                for row in 0..4 {
                    let s = &parts[row * 8 + i];
                    assert_eq!(
                        s.frame.rgba(),
                        expected.frame.rgba(),
                        "{row} {dir} tick {tick}"
                    );
                }
                // The foundation origin is half a cell before the cell center.
                // GAPILL adds (0, 10) screen pixels to its directional FLH,
                // i.e. 85 leptons on both world axes after inverse projection.
                let mount = (-128. + 85.) / 256.;
                let [px, py, z] = parts[16 + i].position;
                let norm = (x as f32).hypot(y as f32);
                let forward = 90. / 256. / norm;
                assert!((px - (14 + i) as f32 - mount - x as f32 * forward).abs() < 0.001);
                assert!((py - (21 - i) as f32 - mount - y as f32 * forward).abs() < 0.001);
                assert_eq!(z, 40. / 256.);
            }
        }
        let rgba = render(
            &format!("flashes-{tick}"),
            &Geometry::empty(&muzzles),
            project(17.5, 17.5, 0.),
            512,
        );
        // GI, deployed GI and the fixed foundation are above the single-clip row.
        let visible = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .take(512 * 280)
            .any(|p| p[0] != 0);
        assert_eq!(visible, matches!(tick, 1 | 3 | 5));
    }
}
