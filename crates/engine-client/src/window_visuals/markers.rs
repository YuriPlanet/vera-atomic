// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::{collections::BTreeMap, sync::Arc};

use engine_client::{
    geometry::{marker_offsets, marker_rgb},
    sprite::SpriteFrame,
};

const SIZE: usize = 28;
const ORIGIN: [i32; 2] = [-14, -18];
const FACING_STEP: u16 = 2048;

#[derive(Default)]
pub struct MarkerFrames {
    frames: BTreeMap<(u16, u32), Arc<SpriteFrame>>,
}

impl MarkerFrames {
    pub fn frame(&mut self, facing: u16, house: u32) -> Arc<SpriteFrame> {
        let direction = facing.wrapping_add(FACING_STEP / 2) / FACING_STEP * FACING_STEP;
        let house = house % 32;
        Arc::clone(
            self.frames
                .entry((direction, house))
                .or_insert_with(|| Arc::new(raster_marker(direction, house))),
        )
    }
}

fn edge([ax, ay]: [f32; 2], [bx, by]: [f32; 2], [x, y]: [f32; 2]) -> f32 {
    (bx - ax) * (y - ay) - (by - ay) * (x - ax)
}

fn raster_marker(facing: u16, house: u32) -> SpriteFrame {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_reuses_heading_and_color_with_visible_pixels() {
        let mut cache = MarkerFrames::default();
        let shape = cache.frame(0, 1);
        assert!(Arc::ptr_eq(&shape, &cache.frame(5, 33)));
        assert_ne!(shape.rgba(), cache.frame(16_384, 1).rgba());
        assert_ne!(shape.rgba(), cache.frame(0, 2).rgba());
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
}
