// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Pixel comparisons and material checks for skirmish captures.
use super::{Camera, Handle, PathBuf, SceneVisuals, project};

pub(super) fn record_roi(name: &str, changed: usize) {
    println!("{name}_roi_pixels_changed={changed}");
    if let Some(root) = std::env::var_os("VERA_TEST_ARTIFACT_DIR") {
        std::fs::write(
            PathBuf::from(root).join(format!("{name}-roi.txt")),
            format!("same-frame same-camera ROI changed pixels: {changed}\n"),
        )
        .unwrap();
    }
}

pub(super) fn assert_animation_material(
    visuals: &mut SceneVisuals,
    name: &str,
) -> crate::sprite::SpriteInstance {
    let (config, assets) = visuals.assets.as_mut().unwrap();
    let index = config
        .animations
        .clips
        .iter()
        .position(|clip| clip.name == name)
        .expect("configured animation");
    let expected = assets.resolve_animation(config, index, 0).unwrap().frame;
    visuals
        .sprites
        .instances
        .iter()
        .find(|sprite| {
            sprite.entity == Handle(u64::MAX) && std::sync::Arc::ptr_eq(&sprite.frame, &expected)
        })
        .unwrap_or_else(|| panic!("authored animation {name} must appear in the scene"))
        .clone()
}

pub(super) fn changed_pixels(
    a: &[u8],
    b: &[u8],
    camera: &Camera,
    sprite: &crate::sprite::SpriteInstance,
) -> usize {
    let origin = camera.screen(project(
        sprite.position[0],
        sprite.position[1],
        sprite.position[2],
    ));
    let left = (origin[0] + sprite.frame.offset_x as f32).floor() as i32;
    let top = (origin[1] + sprite.frame.offset_y as f32).floor() as i32;
    let mut changed = 0;
    for y in top.max(0)..(top + sprite.frame.height as i32).min(640) {
        for x in left.max(0)..(left + sprite.frame.width as i32).min(960) {
            let offset = (y as usize * 960 + x as usize) * 4;
            changed += usize::from(a[offset..offset + 4] != b[offset..offset + 4]);
        }
    }
    changed
}
