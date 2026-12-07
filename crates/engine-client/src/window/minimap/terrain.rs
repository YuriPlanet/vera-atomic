// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Map-lifetime radar texture from already-decoded TMP half-cell colours.
use crate::{HALF_HEIGHT, HALF_WIDTH, project_cell, sprite::SpriteFrame};
use engine_render_proto::{TerrainPacket, terrain_art::TerrainArt};
use std::sync::Arc;

const MAX_EXTENT: f32 = 1024.0;

pub(super) fn texture(
    terrain: &TerrainPacket,
    art: &TerrainArt,
    colors: &[[[u8; 3]; 2]],
    min: [f32; 2],
    extent: [f32; 2],
) -> Option<Arc<SpriteFrame>> {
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
    for (cell, &index) in terrain.cells.iter().zip(&art.cells) {
        let halves = colors.get(index as usize)?;
        let center = project_cell(cell.x, cell.y, cell.height);
        let x = ((center[0] - min[0]) / extent[0] * width as f32).floor() as i32;
        let y = ((center[1] - min[1]) / extent[1] * height as f32).floor() as i32;
        for (x, color) in [(x - 1, halves[0]), (x, halves[1])] {
            if x >= 0 && y >= 0 && x < width as i32 && y < height as i32 {
                let at = (y as usize * width as usize + x as usize) * 4;
                // Keep distinct authored halves while reducing retail radar brightness.
                rgba[at..at + 4].copy_from_slice(&[color[0] / 2, color[1] / 2, color[2] / 2, 255]);
            }
        }
    }
    Some(Arc::new(SpriteFrame::new(
        width,
        height,
        0,
        0,
        rgba,
        vec![0.0; width as usize * height as usize],
    )))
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
            cells: vec![0],
            tiles: vec![TileImage {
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
                .rgba()
                .as_chunks::<4>()
                .0
                .contains(&[110, 90, 45, 255])
        );
        assert!(image.rgba().as_chunks::<4>().0.contains(&[15, 20, 25, 255]));
    }
}
