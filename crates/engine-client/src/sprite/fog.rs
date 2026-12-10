// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Observer-local, nonzero edge opacity for already authorized entity sprites.
use super::SpriteScene;
use engine_render_proto::fog::{FogCell, FogMode, FogView};

/// Apply once to the interpolated scene, before both picking and GPU batching.
/// Static resources and remembered buildings use the ground-shading path.
pub fn apply_fog_fade(scene: &mut SpriteScene, fog: Option<&FogView>) {
    apply(scene, fog, |_, _, _, _| None);
}

/// Sample configured edge images with the same cell coordinates as the GPU.
#[cfg(feature = "app")]
pub fn apply_fog_fade_with_masks(
    scene: &mut SpriteScene,
    fog: Option<&FogView>,
    shroud: Option<&crate::visuals::FogMask>,
    fog_image: Option<&crate::visuals::FogMask>,
) {
    apply(scene, fog, |view, cell, local, threshold| {
        let mask = if threshold == 1 { shroud } else { fog_image }?;
        mask_edge(mask, view, cell, local, threshold)
    });
}

fn apply(
    scene: &mut SpriteScene,
    fog: Option<&FogView>,
    sample: impl Fn(&FogView, [i32; 2], [f32; 2], u8) -> Option<f32>,
) {
    let Some(fog) = fog else {
        return;
    };
    for item in &mut scene.instances {
        if item.ignore_fog
            || item.entity.0 == u64::MAX
            || item.position[..2].iter().any(|v| !v.is_finite())
        {
            continue;
        }
        let x = item.position[0].floor() as i32;
        let y = item.position[1].floor() as i32;
        if fog.get(x, y) != FogCell::Visible {
            continue;
        }
        let fx = item.position[0] - x as f32;
        let fy = item.position[1] - y as f32;
        let mut shroud_proximity = 0.0_f32;
        let mut fog_proximity = 0.0_f32;
        for (neighbor, distance) in [
            ((x.saturating_sub(1), y), fx),
            ((x.saturating_add(1), y), 1.0 - fx),
            ((x, y.saturating_sub(1)), fy),
            ((x, y.saturating_add(1)), 1.0 - fy),
        ] {
            let cell = fog.get(neighbor.0, neighbor.1);
            let proximity = ((0.15 - distance) / 0.15).clamp(0.0, 1.0);
            if cell == FogCell::Unexplored {
                shroud_proximity = shroud_proximity.max(proximity);
            } else if cell == FogCell::Fog {
                fog_proximity = fog_proximity.max(proximity);
            }
        }
        let shroud_proximity = sample(fog, [x, y], [fx, fy], 1).unwrap_or(shroud_proximity);
        let fog_proximity = if fog.mode == FogMode::ShroudOnly {
            0.0
        } else {
            sample(fog, [x, y], [fx, fy], 2).unwrap_or(fog_proximity)
        };
        let proximity = shroud_proximity.max(fog_proximity);
        item.opacity *= 1.0 - 0.5 * proximity;
    }
}

#[cfg(feature = "app")]
fn mask_edge(
    mask: &crate::visuals::FogMask,
    fog: &FogView,
    [x, y]: [i32; 2],
    [fx, fy]: [f32; 2],
    threshold: u8,
) -> Option<f32> {
    let hidden =
        |dx: i32, dy: i32| (fog.get(x.saturating_add(dx), y.saturating_add(dy)) as u8) < threshold;
    let mut frame = 0usize;
    for (dx, dy, bit) in [(0, -1, 1), (1, 0, 2), (0, 1, 4), (-1, 0, 8)] {
        if hidden(dx, dy) {
            frame |= bit;
        }
    }
    if frame == 0 {
        frame = if hidden(-1, -1) {
            32
        } else if hidden(1, -1) {
            33
        } else if hidden(1, 1) {
            34
        } else if hidden(-1, 1) {
            35
        } else {
            return None;
        };
    }
    let bytes = mask.frames.get(frame)?;
    if mask.width == 0 || mask.height == 0 {
        return None;
    }
    let u = ((fx - fy) * 0.5 + 0.5).clamp(0.0, 0.999_999);
    let v = ((fx + fy) * 0.5).clamp(0.0, 0.999_999);
    let index =
        (v * mask.height as f32) as usize * mask.width as usize + (u * mask.width as f32) as usize;
    let byte = bytes.get(index).copied()?;
    if byte == 254 || (threshold == 2 && byte > 127) {
        return None;
    }
    Some(match byte {
        value @ 0..=127 => 1.0 - f32::from(value) / 127.0,
        _ => 0.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Camera,
        sprite::{SpriteFrame, SpriteInstance, pick},
        terrain::TerrainIndex,
    };
    use engine_render_proto::{Handle, TerrainPacket, fog::FogMode};
    use std::sync::Arc;

    #[test]
    fn authorized_unit_fades_smoothly_but_remains_pickable() {
        let frame = Arc::new(SpriteFrame::new(
            8,
            8,
            -4,
            -4,
            [255; 4].repeat(64),
            vec![0.0; 64],
        ));
        let item = |handle, x| SpriteInstance {
            entity: Handle(handle),
            frame: Arc::clone(&frame),
            position: [x, 0.5, 0.0],
            opacity: 1.0,
            tint: [1.0; 3],
            lighting: [1.0; 4],
            primary: true,
            pickable: true,
            pick_through: false,
            depth_offset: 0.0,
            ignore_fog: false,
        };
        let fog = FogView {
            observer: 0,
            allied_houses: 1,
            mode: FogMode::ShroudAndFog,
            min: [0, 0],
            width: 2,
            height: 1,
            cells: vec![2, 0].into(),
        };
        let mut scene = SpriteScene {
            instances: vec![item(1, 0.95), item(2, 0.5), item(u64::MAX, 0.95)],
        };
        apply_fog_fade(&mut scene, Some(&fog));
        assert!(scene.instances[0].opacity > 0.5 && scene.instances[0].opacity < 1.0);
        assert_eq!(scene.instances[1].opacity, 1.0);
        assert_eq!(scene.instances[2].opacity, 1.0);
        assert!(scene.instances[0].transparent());
        scene.instances.truncate(1);
        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [100.0; 2],
        };
        let point = camera.screen(crate::project(0.95, 0.5, 0.0));
        assert_eq!(
            pick(
                &camera,
                &TerrainIndex::new(&TerrainPacket::default()),
                &scene,
                point
            ),
            Some(Handle(1))
        );
        let mut own_in_shroud = SpriteScene {
            instances: vec![item(3, 1.5)],
        };
        apply_fog_fade(&mut own_in_shroud, Some(&fog));
        assert_eq!(own_in_shroud.instances[0].opacity, 1.0);
    }

    #[cfg(feature = "app")]
    #[test]
    fn configured_shroud_and_fog_images_drive_unit_fade() {
        let image = Arc::new(SpriteFrame::new(1, 1, 0, 0, vec![255; 4], vec![0.0]));
        let item = SpriteInstance {
            entity: Handle(1),
            frame: image,
            position: [1.7, 1.5, 0.0],
            opacity: 1.0,
            tint: [1.0; 3],
            lighting: [1.0; 4],
            primary: true,
            pickable: true,
            pick_through: false,
            depth_offset: 0.0,
            ignore_fog: false,
        };
        let mut frames = vec![Arc::<[u8]>::from(vec![127; 4]); 36];
        frames[2] = Arc::from(vec![0; 4]);
        let mask = crate::visuals::FogMask {
            width: 2,
            height: 2,
            frames,
        };
        for neighbor in [0, 1] {
            let mut cells = vec![2; 9];
            cells[5] = neighbor;
            let fog = FogView {
                observer: 0,
                allied_houses: 1,
                mode: FogMode::ShroudAndFog,
                min: [0, 0],
                width: 3,
                height: 3,
                cells: cells.into(),
            };
            let mut scene = SpriteScene {
                instances: vec![item.clone()],
            };
            apply_fog_fade_with_masks(&mut scene, Some(&fog), Some(&mask), Some(&mask));
            assert_eq!(scene.instances[0].opacity, 0.5);

            let short = crate::visuals::FogMask {
                width: 2,
                height: 2,
                frames: vec![Arc::from(vec![127; 4])],
            };
            let mut near = item.clone();
            near.position[0] = 1.95;
            let mut fallback = SpriteScene {
                instances: vec![near.clone()],
            };
            apply_fog_fade(&mut fallback, Some(&fog));
            let mut incomplete = SpriteScene {
                instances: vec![near.clone()],
            };
            apply_fog_fade_with_masks(&mut incomplete, Some(&fog), Some(&short), Some(&short));
            assert_eq!(
                incomplete.instances[0].opacity,
                fallback.instances[0].opacity
            );
            assert!(incomplete.instances[0].opacity < 1.0);
            let clear = crate::visuals::FogMask {
                width: 2,
                height: 2,
                frames: vec![Arc::from(vec![254; 4]); 3],
            };
            let mut authored_clear = SpriteScene {
                instances: vec![near],
            };
            apply_fog_fade_with_masks(&mut authored_clear, Some(&fog), Some(&clear), Some(&clear));
            assert_eq!(
                authored_clear.instances[0].opacity,
                fallback.instances[0].opacity
            );
        }
    }
}
