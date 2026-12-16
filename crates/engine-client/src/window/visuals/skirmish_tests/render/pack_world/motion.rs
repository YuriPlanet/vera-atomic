// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::{
    Layer,
    fx::{Cue, CueKind, Point, Pose},
};

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_skirmish_flight_clock_and_impact() {
    let mut w = World::alamo();
    w.mask(FogCell::Visible, FogCell::Visible);
    let jet = w.add_display("SHAD", [1.5, 6.5, 500. / 256.], 57344, Layer::Air);
    let tank = w.add_display("GTNK", [5.5, 2.5, 0.], 8192, Layer::Ground);
    let v = w.frame.entities[tank];
    let helicopter = w.frame.entities[jet].handle;
    let mut samples = Vec::new();
    let mut covered = 0;
    for i in 0..30 {
        w.frame.frame += 1;
        let e = &mut w.frame.entities[jet];
        e.x += 1 << 29;
        e.y -= 1 << 29;
        w.frame.transient_fx.cues.clear();
        if i == 8 {
            w.frame.transient_fx.cues.push(Cue {
                frame: w.frame.frame,
                sequence: 1,
                kind: CueKind::ProjectileArrived {
                    projectile: Handle(u64::MAX / 2),
                    template: w.host.symbols().template("RoundGTGCANPrimary").unwrap().0,
                    pose: Pose {
                        position: Point {
                            x: v.x + (1 << 32),
                            y: v.y,
                            z: v.z,
                        },
                        layer: Layer::Ground,
                        surface_id: 0,
                    },
                    target: None,
                },
            });
        }
        let pixels = w.draw("flyover", &format!("{i:02}"));
        covered += check_flyover(&mut w, helicopter, &pixels);
        let sample = |handle, primary| {
            let s = w
                .visuals
                .sprites
                .instances
                .iter()
                .find(|s| s.entity == handle && s.primary == primary && (primary || s.pick_through))
                .expect("visible body or shadow");
            assert_eq!(
                s.band,
                if primary && handle == helicopter {
                    crate::sprite::DisplayBand::Top
                } else {
                    crate::sprite::DisplayBand::Ground
                }
            );
            let rgba = s.frame.rgba();
            assert!(rgba.as_chunks::<4>().0.iter().any(|p| p[3] != 0));
            std::sync::Arc::clone(&s.frame)
        };
        samples.push([
            sample(helicopter, true),
            sample(helicopter, false),
            sample(v.handle, true),
        ]);
    }
    // SHAD's blades animate, but ART selects the rigid hull (section 2)
    // to cast the shadow. Its pixels must not pulse with the rotor.
    for j in 6..28 {
        assert!(
            samples[j][0].rgba() != samples[j + 1][0].rgba(),
            "frozen blades tick {j}"
        );
        assert!(
            samples[j][0].rgba() == samples[j + 2][0].rgba(),
            "blade phase drift tick {j}"
        );
        let shadow = |n: usize| &samples[n][1];
        assert!(!std::sync::Arc::ptr_eq(shadow(j), shadow(j + 1)));
        assert!(std::sync::Arc::ptr_eq(shadow(j), shadow(j + 2)));
        assert!(
            shadow(j).rgba() == shadow(j + 1).rgba(),
            "rigid hull flicker tick {j}"
        );
    }
    assert!(
        samples[7][2].rgba() != samples[8][2].rgba(),
        "no hull response"
    );
    assert!(
        samples[7][2].rgba() == samples[29][2].rgba(),
        "residual tilt"
    );
    assert_eq!(covered, 0, "lost airframe pixels");
}

/// Compare actual sky pixels against the opaque body sampled at the same
/// sub-pixel position with all other sprites removed.
fn check_flyover(w: &mut World, handle: Handle, pixels: &[u8]) -> usize {
    let mut only = crate::sprite::SpriteScene::default();
    let mut full = w.visuals.sprites.clone();
    w.lighting.apply(&w.index, &mut full);
    only.instances.extend(
        full.instances
            .iter()
            .filter(|s| s.entity == handle && s.primary)
            .cloned(),
    );
    let body = &only.instances[0];
    let reference = w.gpu.sprites(&w.camera, &w.index, &w.terrain, &only);
    let screen = |s: &crate::sprite::SpriteInstance| {
        let [x, y, z] = s.position;
        project(x, y, z)
    };
    let base = screen(body);

    let mut lost = 0;
    let mut drawn = 0;
    let mut missed = 0;

    for (i, rgba) in body.frame.rgba().as_chunks::<4>().0.iter().enumerate() {
        if rgba[3] != 255 {
            continue;
        }
        let pos = [
            base[0] + body.frame.offset_x as f32 + (i % body.frame.width as usize) as f32 + 0.5,
            base[1] + body.frame.offset_y as f32 + (i / body.frame.width as usize) as f32 + 0.5,
        ];
        let [x, y] = w.camera.screen(pos).map(f32::floor);
        if !(0.0..w.camera.size[0]).contains(&x) || !(0.0..w.camera.size[1]).contains(&y) {
            continue;
        }
        drawn += 1;
        let px = (y as usize * w.camera.size[0] as usize + x as usize) * 4;
        if reference[px..px + 3] != pixels[px..px + 3] {
            lost += 1;
        }
        if crate::sprite::pick(&w.camera, &w.index, &full, [x + 0.5, y + 0.5]) != Some(handle) {
            missed += 1;
        }
    }
    eprintln!(
        "frame={} pixels={drawn} lost={lost} missed={missed} h={:?}",
        w.frame.frame, body.position
    );
    assert!(drawn > 200);
    lost + missed
}
