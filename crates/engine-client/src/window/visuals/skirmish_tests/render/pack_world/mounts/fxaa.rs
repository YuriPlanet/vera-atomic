// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Mixed SHP/VXL presentation probe. No production, firing or combat witness.
use super::*;
use crate::sprite::{DisplayBand, SpriteFrame, SpriteInstance, SpriteScene};
use std::sync::Arc;

#[test]
#[ignore = "requires retail skirmish assets and a GPU adapter"]
fn retail_naflak_fxaa_changes_only_the_visible_mounted_voxel() {
    // Standard NAFLAK uses FLAKTUR. See src/builtype.cpp and the voxel branch
    // in src/building.cpp for the independent 32-heading mount. FXAA is local.
    let mut w = World::alamo();
    w.visuals.audit = None;
    w.frame.entities.clear();
    w.frame.transient_fx.cues.clear();
    w.mask(FogCell::Visible, FogCell::Visible);
    let at = w.add_display("NAFLAK", [2.5, 2.5, 0.], 0, Layer::Ground);
    let id = Handle(100_000);
    w.frame.entities[at].handle = id;
    w.camera.center = crate::project_entity(&w.frame.entities[at]);
    w.camera.center[1] -= 15.;
    w.camera.size = [208., 168.];
    w.camera.zoom = 1.5;
    let mut poses = BTreeSet::new();
    for step in [1u16, 11, 21] {
        w.frame.frame += 1;
        w.frame.entities[at].turret_facing = Some(step << 11);
        w.visuals
            .update_with_terrain(&w.frame, &[], &[], Some(&w.index), Some(&w.host))
            .unwrap();
        let mut scene = w.visuals.sprites.clone();
        scene.instances.retain(|s| s.entity == id);
        let mut voxels = scene
            .instances
            .iter()
            .filter(|s| s.frame.voxel && !s.frame.darken());
        let turret = voxels.next().expect("FLAKTUR");
        assert!(voxels.next().is_none() && !turret.primary && turret.pickable);
        assert!(
            scene
                .instances
                .iter()
                .any(|s| s.primary && !s.frame.voxel && !s.frame.darken())
        );
        let owned = ownership(&w, &scene);
        scene.instances.push(occluder(&w.camera, turret, &owned));
        let raw = draw(&w, &scene, false);
        let filtered = draw(&w, &scene, true);
        let (mut changed, mut blocked, mut base, mut ground) = (0, 0, 0, 0);
        for (i, (a, b)) in raw
            .as_chunks::<4>()
            .0
            .iter()
            .zip(filtered.as_chunks::<4>().0)
            .enumerate()
        {
            let [voxel, shp] = owned[i];
            let covered = *a == CYAN;
            blocked += usize::from(voxel && covered);
            base += usize::from(shp && !covered);
            ground += usize::from(!voxel && !shp && !covered);
            if a != b {
                assert!(
                    voxel && !covered && a[3] == b[3],
                    "heading {step}, pixel {i}: {a:?} -> {b:?}"
                );
                changed += 1;
            }
        }
        eprintln!(
            "NAFLAK heading={step} filtered={changed} covered={blocked} SHP={base} background={ground}"
        );
        assert!(changed > 0 && blocked > 0 && base > 0 && ground > 0);
        assert!(poses.insert(owned), "repeated mount at heading {step}");
    }
}

fn draw(w: &World, scene: &SpriteScene, default_fxaa: bool) -> Vec<u8> {
    let mut geom = geometry::build_with_sprites(
        &w.camera,
        &w.index,
        &w.terrain,
        (&RenderFramePacket::default(), &[], scene),
        &Default::default(),
        None,
        &[],
    );
    assert!(geom.vxl_fxaa);
    if !default_fxaa {
        geom.vxl_fxaa = false;
    }
    w.gpu.render(&w.camera, &w.terrain, &geom)
}

// Compare two unfiltered colour probes without changing alpha, depth, sorting,
// shadow masks or sampling. Equal palette colours cannot hide a mount pixel.
fn ownership(w: &World, scene: &SpriteScene) -> Vec<[bool; 2]> {
    let probe = |bit| {
        let mut tagged = scene.clone();
        for s in &mut tagged.instances {
            if !s.frame.darken() {
                s.tint = [0.; 3];
                s.color_mask = if s.frame.voxel {
                    [bit, 0, 0]
                } else {
                    [0, bit, 0]
                };
            }
        }
        draw(w, &tagged, false)
    };
    let dark = probe(0);
    let tagged = probe(255);
    dark.as_chunks::<4>()
        .0
        .iter()
        .zip(tagged.as_chunks::<4>().0)
        .map(|(a, b)| [a[0] != b[0], a[1] != b[1]])
        .collect()
}

const CYAN: [u8; 4] = [0, 255, 255, 255];

// Put a narrow opaque non-voxel sprite over a measured turret column. This
// exercises world occlusion before the resolve, independent of the HUD pass.
fn occluder(camera: &Camera, turret: &SpriteInstance, owned: &[[bool; 2]]) -> SpriteInstance {
    let width = camera.size[0] as usize;
    let col = owned
        .iter()
        .enumerate()
        .filter(|(_, p)| p[0])
        .map(|(i, _)| i % width)
        .min_by_key(|x| x.abs_diff(width / 2))
        .unwrap();
    let [x, y, z] = turret.position;
    let left = (camera.world([col as f32 + 0.5, 0.])[0] - project(x, y, z)[0]).floor() as i32 - 1;
    let height = turret.frame.height;
    let count = 3 * height as usize;
    SpriteInstance {
        entity: Handle(100_001),
        frame: Arc::new(SpriteFrame::new(
            3,
            height,
            left,
            turret.frame.offset_y,
            CYAN.repeat(count),
            vec![0.; count],
        )),
        band: DisplayBand::Top,
        primary: true,
        depth_offset: 0.,
        opacity: 1.,
        color_mask: [0; 3],
        tint: [1.; 3],
        lighting: [1.; 4],
        ..turret.clone()
    }
}
