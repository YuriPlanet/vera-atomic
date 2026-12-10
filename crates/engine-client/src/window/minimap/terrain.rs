// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Map-lifetime radar texture from already-decoded TMP half-cell colours.
use crate::{HALF_HEIGHT, HALF_WIDTH, project_cell, sprite::SpriteFrame};
use engine_render_proto::{TerrainPacket, terrain_art::TerrainArt};
use std::sync::Arc;

const MAX_EXTENT: f32 = 1024.0;

/// Each stored texel identifies the exact cell that supplied its final color.
pub(super) struct Raster {
    pub image: Arc<SpriteFrame>,
    pub owners: Vec<u32>,
    pub cells: Vec<[i32; 2]>,
}

pub(super) fn fallback(
    pixels: &[Option<[f32; 4]>],
    owners: Vec<u32>,
    cells: Vec<[i32; 2]>,
) -> Raster {
    let mut rgba = vec![0; pixels.len() * 4];
    for (pixel, color) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(pixels) {
        if let Some(color) = color {
            for axis in 0..3 {
                let linear = color[axis].clamp(0.0, 1.0);
                let srgb = if linear <= 0.003_130_8 {
                    linear * 12.92
                } else {
                    1.055 * linear.powf(1.0 / 2.4) - 0.055
                };
                pixel[axis] = (srgb * 255.0).round() as u8;
            }
            pixel[3] = 255;
        }
    }
    Raster {
        image: Arc::new(SpriteFrame::new(
            super::GRID as u32,
            super::GRID as u32,
            0,
            0,
            rgba,
            vec![0.0; pixels.len()],
        )),
        owners,
        cells,
    }
}

pub(super) fn texture(
    terrain: &TerrainPacket,
    art: &TerrainArt,
    colors: &[[[u8; 3]; 2]],
    min: [f32; 2],
    extent: [f32; 2],
) -> Option<Raster> {
    if terrain.cells.len() != art.cells.len()
        || colors.len() != art.tiles.len()
        || terrain.cells.is_empty()
    {
        return None;
    }
    let native = [
        (extent[0] / HALF_WIDTH).ceil().max(1.0),
        (extent[1] / HALF_HEIGHT).ceil().max(1.0),
    ];
    let reduction = (MAX_EXTENT / native[0])
        .min(MAX_EXTENT / native[1])
        .min(1.0);
    let width = (native[0] * reduction).ceil().max(1.0) as u32;
    let height = (native[1] * reduction).ceil().max(1.0) as u32;
    let mut rgba = vec![0u8; width as usize * height as usize * 4];
    let mut owners = vec![0; width as usize * height as usize];
    let cells = terrain.cells.iter().map(|cell| [cell.x, cell.y]).collect();
    for (cell_index, (cell, &index)) in terrain.cells.iter().zip(&art.cells).enumerate() {
        let halves = colors.get(index as usize)?;
        let center = project_cell(cell.x, cell.y, cell.height);
        let x = ((center[0] - min[0]) / extent[0] * width as f32).floor() as i32;
        let y = ((center[1] - min[1]) / extent[1] * height as f32).floor() as i32;
        for (x, color) in [(x - 1, halves[0]), (x, halves[1])] {
            if x >= 0 && y >= 0 && x < width as i32 && y < height as i32 {
                let at = (y as usize * width as usize + x as usize) * 4;
                owners[at / 4] = cell_index as u32 + 1;
                // Keep distinct authored halves while reducing retail radar brightness.
                rgba[at..at + 4].copy_from_slice(&[color[0] / 2, color[1] / 2, color[2] / 2, 255]);
            }
        }
    }
    Some(Raster {
        image: Arc::new(SpriteFrame::new(
            width,
            height,
            0,
            0,
            rgba,
            vec![0.0; width as usize * height as usize],
        )),
        owners,
        cells,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render_proto::{Cell, terrain_art::TileImage};

    #[test]
    fn distinct_road_half_colors_survive_the_texture() {
        let terrain = TerrainPacket {
            cells: vec![Cell {
                x: 0,
                y: 0,
                height: 0,
                blocked: false,
            }],
        };
        let art = TerrainArt {
            palette: None,
            cells: vec![0],
            tiles: vec![TileImage {
                indices: Vec::new(),
                ramp: None,
                width: 1,
                height: 1,
                offset_x: 0,
                offset_y: 0,
                rgba: vec![0; 4],
                depth: vec![0],
            }],
        };
        let image = texture(
            &terrain,
            &art,
            &[[[220, 180, 90], [30, 40, 50]]],
            [-30.0, 0.0],
            [60.0, 30.0],
        )
        .unwrap();
        assert!(
            image
                .image
                .rgba()
                .as_chunks::<4>()
                .0
                .contains(&[110, 90, 45, 255])
        );
        assert!(
            image
                .image
                .rgba()
                .as_chunks::<4>()
                .0
                .contains(&[15, 20, 25, 255])
        );
    }
}
