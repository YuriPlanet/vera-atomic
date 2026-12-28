// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::Layer;

mod fxaa;

#[test]
#[ignore = "requires retail skirmish assets and a GPU adapter"]
fn retail_building_mounts_share_the_host_without_crossing_parts() {
    let mut w = World::alamo();
    // Isolate depth writes from the intentional FXAA sampling of adjacent
    // shaded ground. The masked post-process has its own mount test.
    w.vxl_fxaa = false;
    w.mask(FogCell::Visible, FogCell::Visible);
    w.frame.entities.clear();
    w.frame.transient_fx.cues.clear();
    let gun = w.add_display("GTGCAN", [1.5, 4.5, 0.], 0, Layer::Ground);
    let mine = w.add_display("YAREFN", [4.5, 1.5, 0.], 0, Layer::Ground);
    w.frame.entities[gun].handle = Handle(100_000);
    w.frame.entities[mine].handle = Handle(100_001);
    w.camera.center = project(
        w.anchor.x as f32 + 3.,
        w.anchor.y as f32 + 3.,
        w.index
            .ground_height([w.anchor.x as f32 + 3., w.anchor.y as f32 + 3.])
            .unwrap(),
    );
    w.camera.center[1] -= 15.;
    w.camera.zoom = 2.;
    w.camera.size = [824., 360.];
    for step in 0..32u16 {
        w.frame.frame += 1;
        for i in [gun, mine] {
            w.frame.entities[i].turret_facing = Some(step << 11);
            w.frame.entities[i].facing = step << 11;
        }
        let pixels = w.draw("mounts", &format!("turn-{step:02}"));
        if step % 4 == 0 {
            check_embedded_shadow(&mut w, gun, &pixels);
        }
        for i in [gun, mine] {
            let id = w.frame.entities[i].handle;
            let parts: Vec<_> = w
                .visuals
                .sprites
                .instances
                .iter()
                .filter(|s| {
                    s.entity == id
                        && !s.primary
                        && !s.frame.darken()
                        && !s.pick_through
                        && s.opacity > 0.
                })
                .collect();
            assert_eq!(parts.len(), 2, "{id:?} facing {step}");
            assert!(parts.iter().all(|s| !s.frame.writes_depth()));
            if i == gun {
                let order = if (12..28).contains(&step) { -1 } else { 1 };
                assert_eq!(
                    parts.iter().map(|s| s.frame.facing_order).sum::<i8>(),
                    order,
                    "step {step}"
                );
            }
        }
    }
}

// Remove just the host's embedded shadow. It must affect the ground but
// never darken a single opaque texel of the rotating assembly.
fn check_embedded_shadow(w: &mut World, index: usize, shaded: &[u8]) {
    let id = w.frame.entities[index].handle;
    let original = w.visuals.sprites.clone();
    w.visuals
        .sprites
        .instances
        .retain(|s| s.entity != id || !s.frame.darken());
    let unshaded = w.render_scene();
    w.visuals.sprites = original;
    assert!(shaded != unshaded, "missing ground shadow");
    let [width, height] = w.camera.size.map(|d| d as usize);
    let zoom = w.camera.zoom as usize;
    let mut samples = 0;
    let mut covered = 0;
    for s in &w.visuals.sprites.instances {
        if s.entity != id || s.primary || s.pick_through || s.frame.darken() {
            continue;
        }
        let [x, y, z] = s.position;
        let [cx, cy] = w.camera.screen(project(x, y, z));
        let f = &s.frame;
        for (i, pixel) in f.rgba().as_chunks::<4>().0.iter().enumerate() {
            if pixel[3] != 255 {
                continue;
            }
            let left =
                (cx + (f.offset_x + (i % f.width as usize) as i32) as f32 * w.camera.zoom) as usize;
            let top =
                (cy + (f.offset_y + (i / f.width as usize) as i32) as f32 * w.camera.zoom) as usize;
            for y in top..top + zoom {
                for x in left..left + zoom {
                    assert!(x < width && y < height);
                    let at = 4 * (width * y + x);
                    samples += 1;
                    covered += usize::from(shaded[at..at + 4] != unshaded[at..at + 4]);
                }
            }
        }
    }
    assert!(samples > 0);
    assert_eq!(
        covered, 0,
        "{covered} of {samples} mounted samples darkened"
    );
}

// All six building mounts at the same heading, independent of combat ROT.
// Render once per direction and save each panel from the same GPU readback.
#[test]
#[ignore = "requires retail skirmish assets and a GPU adapter"]
fn retail_building_mounts_gallery() {
    const NAMES: [&str; 6] = ["GTGCAN", "NASAM", "NALASR", "NAFLAK", "YAGGUN", "YAREFN"];
    const WIDTH: usize = 360;
    const HEIGHT: usize = 300;
    let mut w = World::alamo();
    w.mask(FogCell::Visible, FogCell::Visible);
    w.frame.entities.clear();
    w.frame.transient_fx.cues.clear();
    for (k, name) in NAMES.iter().enumerate() {
        let across = (k % 3) as f32 * 3. - 3.;
        let row = 0.5 + (k / 3) as f32 * 5.;
        let i = w.add_display(name, [row + across, row - across, 0.], 0, Layer::Ground);
        w.frame.entities[i].handle = Handle(100_000 + i as u64);
    }
    let x = w.anchor.x as f32 + 3.;
    let y = w.anchor.y as f32 + 3.;
    w.camera.center = project(x, y, w.index.ground_height([x, y]).unwrap());
    w.camera.center[1] -= 15.;
    w.camera.zoom = 2.;
    w.camera.size = [(WIDTH * 3) as f32, (HEIGHT * 2) as f32];
    let mut previous: [Vec<u8>; 6] = Default::default();
    for step in 0..32u16 {
        w.frame.frame += 1;
        for entity in &mut w.frame.entities {
            entity.turret_facing = Some(step << 11);
        }
        let frame = format!("turn-{step:02}");
        let pixels = w.draw("six-mounts", &frame);
        for (k, name) in NAMES.iter().enumerate() {
            let x = (k % 3) * WIDTH;
            let y = (k / 3) * HEIGHT;
            let panel: Vec<u8> = pixels
                .as_chunks::<{ 3 * WIDTH * 4 }>()
                .0
                .iter()
                .skip(y)
                .take(HEIGHT)
                .flat_map(|row| &row[x * 4..(x + WIDTH) * 4])
                .copied()
                .collect();
            assert!(panel != previous[k], "{name} static at {step}");
            capture::png(name, &frame, [WIDTH as u32, HEIGHT as u32], &panel);
            previous[k] = panel;
        }
    }
}
