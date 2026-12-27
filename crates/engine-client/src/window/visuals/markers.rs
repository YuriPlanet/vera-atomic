// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::{collections::BTreeMap, sync::Arc};

use crate::{
    geometry::{marker_offsets, marker_rgb},
    sprite::SpriteFrame,
};

const SIZE: usize = 28;
const ORIGIN: [i32; 2] = [-14, -18];
const FACING_STEP: u16 = 2048;

#[derive(Default)]
pub struct MarkerFrames {
    frames: BTreeMap<(u16, Option<u32>), Arc<SpriteFrame>>,
    blueprint: Option<Arc<SpriteFrame>>,
    resources: BTreeMap<(u8, u8), Arc<SpriteFrame>>,
}

impl MarkerFrames {
    /// A bounded cache of twelve amount stages and eight resource colors.
    pub fn resource(&mut self, kind: u32, stage: u8) -> Arc<SpriteFrame> {
        let key = ((kind % 8) as u8, stage.clamp(1, 12));
        Arc::clone(
            self.resources
                .entry(key)
                .or_insert_with(|| Arc::new(raster_resource(key.0, key.1))),
        )
    }
    pub fn frame(&mut self, facing: u16, house: Option<u32>) -> Arc<SpriteFrame> {
        let direction = facing.wrapping_add(FACING_STEP / 2) / FACING_STEP * FACING_STEP;
        let house = house.map(|id| id % 32);
        Arc::clone(
            self.frames
                .entry((direction, house))
                .or_insert_with(|| Arc::new(raster_marker(direction, house))),
        )
    }

    /// A common, transparent-masked building silhouette for unmapped blueprints.
    pub fn blueprint(&mut self) -> Arc<SpriteFrame> {
        Arc::clone(
            self.blueprint
                .get_or_insert_with(|| Arc::new(raster_blueprint())),
        )
    }
}

fn raster_resource(kind: u8, stage: u8) -> SpriteFrame {
    const PALETTE: [[u8; 3]; 8] = [
        [225, 184, 50],
        [80, 205, 220],
        [188, 98, 220],
        [98, 212, 112],
        [232, 112, 75],
        [122, 147, 238],
        [220, 126, 181],
        [204, 204, 204],
    ];
    const W: usize = 20;
    const H: usize = 12;
    let mut rgba = vec![0; W * H * 4];
    let mut depth = vec![0.0; W * H];
    let color = PALETTE[kind as usize];
    for n in 0..usize::from(stage) {
        let x = 2 + (n * 7 % 16);
        let y = 2 + (n * 5 % 8);
        for (dx, dy) in [(0, 0), (1, 0), (0, 1)] {
            let at = (y + dy) * W + x + dx;
            rgba[at * 4..at * 4 + 4].copy_from_slice(&[color[0], color[1], color[2], 255]);
            depth[at] = (y + dy) as f32 - 5.0;
        }
    }
    SpriteFrame::new(W as u32, H as u32, -10, -6, rgba, depth)
}

fn edge([ax, ay]: [f32; 2], [bx, by]: [f32; 2], [x, y]: [f32; 2]) -> f32 {
    (bx - ax) * (y - ay) - (by - ay) * (x - ax)
}

fn raster_marker(facing: u16, house: Option<u32>) -> SpriteFrame {
    let triangle = marker_offsets(facing);
    let [red, green, blue] = marker_rgb(house).map(|linear| {
        let srgb = if linear <= 0.003_130_8 {
            12.92 * linear
        } else {
            1.055 * linear.powf(1.0 / 2.4) - 0.055
        };
        (srgb * 255.0).round() as u8
    });
    let mut rgba = vec![0; SIZE * SIZE * 4];
    let mut depth = vec![0.0; SIZE * SIZE];
    for (i, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let position = [
            ORIGIN[0] as f32 + (i % SIZE) as f32 + 0.5,
            ORIGIN[1] as f32 + (i / SIZE) as f32 + 0.5,
        ];
        let edges = [
            edge(triangle[0], triangle[1], position),
            edge(triangle[1], triangle[2], position),
            edge(triangle[2], triangle[0], position),
        ];
        if edges.iter().all(|&side| side >= 0.0) || edges.iter().all(|&side| side <= 0.0) {
            *pixel = [red, green, blue, 255];
            // The marker follows the local horizontal plane just above the ground.
            depth[i] = position[1] + 1.5;
        }
    }
    SpriteFrame::new(SIZE as u32, SIZE as u32, ORIGIN[0], ORIGIN[1], rgba, depth)
}

fn raster_blueprint() -> SpriteFrame {
    let mut rgba = vec![0; SIZE * SIZE * 4];
    let mut depth = vec![0.0; SIZE * SIZE];
    for y in 4..24 {
        let inset = 10_usize.saturating_sub(y);
        let left = 3 + inset;
        let right = 24 - inset;
        for x in left..=right {
            let outline = x == left
                || x == right
                || y == 4
                || y == 23
                || y == 10
                || ((12..=20).contains(&y) && (x == 9 || x == 18));
            let color = if outline {
                [55, 235, 255, 255]
            } else {
                [18, 71, 105, 255]
            };
            let pixel = y * SIZE + x;
            rgba[pixel * 4..pixel * 4 + 4].copy_from_slice(&color);
            // Upright silhouette: upper pixels remain visible above the ground.
            depth[pixel] = -(ORIGIN[1] as f32 + y as f32 + 0.5);
        }
    }
    SpriteFrame::new(SIZE as u32, SIZE as u32, ORIGIN[0], ORIGIN[1], rgba, depth)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_reuses_heading_and_color_with_visible_pixels() {
        let mut cache = MarkerFrames::default();
        let shape = cache.frame(0, Some(1));
        assert!(Arc::ptr_eq(&shape, &cache.frame(5, Some(33))));
        assert_ne!(shape.rgba(), cache.frame(16_384, Some(1)).rgba());
        assert_ne!(shape.rgba(), cache.frame(0, Some(2)).rgba());
        let opaque_pixels = shape
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|color| color[3] != 0)
            .count();
        assert!(opaque_pixels > 80);
        assert!(opaque_pixels < SIZE * SIZE);
    }

    #[test]
    fn blueprint_marker_is_cached_distinct_and_has_transparent_holes() {
        let mut cache = MarkerFrames::default();
        let blueprint = cache.blueprint();
        assert!(Arc::ptr_eq(&blueprint, &cache.blueprint()));
        assert_ne!(blueprint.rgba(), cache.frame(0, Some(0)).rgba());
        assert_eq!(blueprint.rgba()[3], 0);
        let center = (14 * SIZE + 14) * 4;
        assert_eq!(blueprint.rgba()[center + 3], 255);
        assert!(blueprint.rgba()[center + 2] > blueprint.rgba()[center]);
    }
}
