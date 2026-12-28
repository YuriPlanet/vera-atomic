// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::{
    Layer,
    fx::{Cue, CueKind, Point, Pose},
};

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_skirmish_air_height_and_turret_shadow_masks() {
    let mut w = World::alamo();
    w.mask(FogCell::Visible, FogCell::Visible);
    let plane = w.add_display("ORCA", [4.5, 2.5, 0.], 0, Layer::Air);
    let tank = w.add_display("HTNK", [2.5, 4.5, 0.], 0, Layer::Ground);
    let tank_id = w.frame.entities[tank].handle;
    let plane_id = w.frame.entities[plane].handle;
    let floor = w.frame.entities[plane].z;
    let mut sizes = vec![];
    for (step, altitude) in [0, 750, 1500, 3000, 12_000, 15_000].into_iter().enumerate() {
        w.frame.frame += 1;
        w.frame.entities[tank].turret_facing = Some(step as u16 * 8192);
        w.frame.entities[plane].z = floor + (i64::from(altitude) << 24);
        w.draw("shadows", &format!("flight-{step}"));
        let sprites = &w.visuals.sprites.instances;
        let masks = |handle| {
            sprites
                .iter()
                .filter(move |item| item.entity == handle && item.frame.projected_shadow())
        };
        let mut planes = masks(plane_id);
        let mask = planes.next().unwrap();
        assert!(planes.next().is_none());
        assert!(!mask.pickable && mask.pick_through);
        assert_eq!(mask.position[2], (floor as f64 / crate::Q32) as f32);
        let pixels = mask
            .frame
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] != 0)
            .count();
        assert_ne!(pixels, 0);
        sizes.push(pixels);
        // Body, auto-discovered turret and explicit recoil barrel project independently.
        assert_eq!(
            masks(tank_id)
                .filter(|s| !s.pickable && s.pick_through)
                .count(),
            3
        );
        if step > 0 {
            let mut view = w.visuals.sprites.clone();
            w.visuals.interpolate_facing(&mut view, 0.5).unwrap();
            assert_eq!(
                w.visuals
                    .body_samples
                    .iter()
                    .filter(|s| s.entity.handle == tank_id && s.turret && s.shadow_index.is_some())
                    .count(),
                2
            );
        }
    }
    println!("ORCA shadow pixels at 0/750/1500/3000/12000/15000 leptons: {sizes:?}");
    assert!(sizes[..5].windows(2).all(|w| w[0] > w[1]));
    assert_eq!(sizes[4], sizes[5]);
}

#[test]
#[ignore = "requires installed skirmish assets and a GPU adapter"]
fn retail_skirmish_flight_clock_and_impact() {
    let mut w = World::alamo();
    // Compare exact frontmost texels. FXAA taps deliberately include nearby
    // terrain, which differs when the rest of the scene is removed.
    w.vxl_fxaa = false;
    w.mask(FogCell::Visible, FogCell::Visible);
    let jet = w.add_display("SHAD", [1.5, 6.5, 500. / 256.], 57344, Layer::Air);
    let tank = w.add_display("MTNK", [5.5, 2.5, 0.], 8192, Layer::Ground);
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
                    contact_land: None,
                    projectile: Handle(u64::MAX / 2),
                    template: w
                        .host
                        .symbols()
                        .template("GrandCannonWeapon_Projectile")
                        .unwrap()
                        .0,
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
    // Remain airborne without any XY displacement, then set down on the same cell.
    // Let pitch settle before checking both rendered body phases and the rigid hull.
    for airborne in [true, false] {
        if !airborne {
            w.frame.entities[jet].layer = Layer::Ground;
            let xy = crate::entity_xy(&w.frame.entities[jet]);
            w.frame.entities[jet].z =
                (f64::from(w.index.ground_height(xy).unwrap()) * crate::Q32) as i64;
        }
        let mut held = Vec::new();
        for age in 0..18 {
            w.frame.frame += 1;
            w.visuals
                .update_with_terrain(&w.frame, &[], &[], Some(&w.index), Some(&w.host))
                .unwrap();
            if age >= 14 {
                let name = if airborne { "hover" } else { "parked" };
                let pixels = w.render_scene();
                capture::png(
                    "flyover",
                    &format!("{name}-{age}"),
                    w.camera.size.map(|v| v as u32),
                    &pixels,
                );
                let sample = |primary| {
                    w.visuals
                        .sprites
                        .instances
                        .iter()
                        .find(|s| {
                            s.entity == helicopter
                                && s.primary == primary
                                && (primary || s.pick_through)
                        })
                        .unwrap()
                        .frame
                        .clone()
                };
                held.push([sample(true), sample(false)]);
            }
        }
        for pair in held.windows(2) {
            assert_eq!(
                pair[0][0].rgba() != pair[1][0].rgba(),
                airborne,
                "airborne={airborne}"
            );
            assert!(
                pair[0][1].rgba() == pair[1][1].rgba(),
                "hull shadow must stay still"
            );
        }
    }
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
    let reference = w
        .gpu
        .sprites_with_fxaa(&w.camera, &w.index, &w.terrain, &only, w.vxl_fxaa);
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

#[test]
#[ignore = "requires retail skirmish assets and an offscreen GPU"]
fn retail_projector_uses_authorized_roof_plane_and_does_not_leave_a_trail() {
    let mut world = World::with_visuals(
        "[Settings]\nSide=8\nBases=Yes\nUnitCount=0\n",
        "SMCV",
        "SMCV_Deploy",
        "NACNST",
        |source| {
            source.push('\n');
            source.push_str(include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/scenarios/skirmish-pack/testing/projector.visuals.ini"
            )));
        },
    );
    world.mask(FogCell::Visible, FogCell::Visible);
    let tank = world.add_display("HTNK", [-2.5, 1.5, 0.], 16384, Layer::Ground);
    world.camera.center[1] -= 36.;
    let mut centers = Vec::new();
    let frame = world.frame.frame;
    for offset in [0, 20, 40, 60, 80] {
        world.frame.frame = frame + offset;
        world.frame.entities[tank].turret_facing = Some(0);
        let pixels = world.draw("projector", &format!("sweep-{offset:02}"));
        let base = world.render_with_lights(false);
        let changed = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(base.as_chunks::<4>().0.iter())
            .filter(|(a, b)| {
                a[..3]
                    .iter()
                    .zip(&b[..3])
                    .any(|(&x, &y)| x > y.saturating_add(10))
            })
            .count();
        assert!(changed > 2000, "missing projected spot: changed {changed}");
        let mut geom = crate::geometry::Geometry::empty(&world.visuals.sprites);
        world.visuals.append_light_stamps(
            &mut geom,
            &world.camera,
            &world.frame,
            Some(&world.host),
        );
        assert_eq!(geom.light_stamps.len(), 1);
        centers.push(geom.light_stamps[0].origin);
    }
    assert_eq!(centers[0], centers[4]);
    assert_ne!(centers[0], centers[2]);
    world.frame.entities.pop();
    world.frame.frame += 1;
    world.draw("projector", "gone");
    let mut geom = crate::geometry::Geometry::empty(&world.visuals.sprites);
    world
        .visuals
        .append_light_stamps(&mut geom, &world.camera, &world.frame, Some(&world.host));
    assert!(geom.light_stamps.is_empty());
    println!("projector centers {centers:?}");
}
