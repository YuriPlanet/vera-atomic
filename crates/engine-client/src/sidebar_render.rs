// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Physical-pixel sidebar and world-space placement feedback.

mod glyph;
#[cfg(test)]
mod tests;

use crate::{
    Camera, HALF_HEIGHT, HALF_WIDTH,
    geometry::{Geometry, Vertex},
    project_cell,
    sidebar::SidebarDraw,
};

/// One checked footprint cell. `valid` comes from placement validation, not rendering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreviewCell {
    pub x: i32,
    pub y: i32,
    pub height: i16,
    pub valid: bool,
}

fn quad(out: &mut Vec<Vertex>, p: [[f32; 2]; 4], color: [f32; 4]) {
    for i in [0, 1, 2, 0, 2, 3] {
        out.push(Vertex {
            position: p[i],
            color,
            depth: 0.0,
        });
    }
}

/// Draw placement feedback over the world, before adding screen-space UI.
pub fn append_footprint(geometry: &mut Geometry<'_>, cells: &[PreviewCell]) {
    let mut vertices = Vec::with_capacity(cells.len().saturating_mul(6));
    for cell in cells {
        let p = project_cell(cell.x, cell.y, cell.height);
        let color = if cell.valid {
            [0.10, 0.90, 0.28, 0.42]
        } else {
            [0.95, 0.12, 0.10, 0.48]
        };
        quad(
            &mut vertices,
            [
                [p[0], p[1] - HALF_HEIGHT],
                [p[0] + HALF_WIDTH, p[1]],
                [p[0], p[1] + HALF_HEIGHT],
                [p[0] - HALF_WIDTH, p[1]],
            ],
            color,
        );
    }
    geometry.append_overlay(&vertices);
}

fn rect(out: &mut Vec<Vertex>, camera: &Camera, mut bounds: [f32; 4], color: [f32; 4]) {
    if bounds.iter().any(|v| !v.is_finite())
        || camera.zoom <= 0.0
        || !camera.zoom.is_finite()
        || camera
            .size
            .iter()
            .any(|size| !size.is_finite() || *size <= 0.0)
    {
        return;
    }
    // Snap all layout boundaries to the same physical pixel grid before
    // converting through the existing world-coordinate overlay pipeline.
    bounds[0] = bounds[0].round().clamp(0.0, camera.size[0]);
    bounds[1] = bounds[1].round().clamp(0.0, camera.size[1]);
    bounds[2] = bounds[2].round().clamp(0.0, camera.size[0]);
    bounds[3] = bounds[3].round().clamp(0.0, camera.size[1]);
    if bounds[0] >= bounds[2] || bounds[1] >= bounds[3] {
        return;
    }
    quad(
        out,
        [
            camera.world([bounds[0], bounds[1]]),
            camera.world([bounds[2], bounds[1]]),
            camera.world([bounds[2], bounds[3]]),
            camera.world([bounds[0], bounds[3]]),
        ],
        color,
    );
}

/// Draw the ordered sidebar DTO as one final overlay. Glyphs use a 6×8 cell;
/// unsupported characters use a visible box instead of disappearing.
pub fn append_sidebar(geometry: &mut Geometry<'_>, camera: &Camera, draws: &[SidebarDraw]) {
    let mut vertices = Vec::new();
    for draw in draws {
        match draw {
            SidebarDraw::Rect {
                rect: bounds,
                color,
            } => rect(&mut vertices, camera, *bounds, *color),
            SidebarDraw::Text {
                origin,
                text,
                color,
                scale,
            } => {
                if *scale == 0 {
                    continue;
                }
                let scale = *scale as f32;
                for (index, ch) in text.chars().enumerate() {
                    let x = origin[0] + index as f32 * 6.0 * scale;
                    if x >= camera.size[0] {
                        break;
                    }
                    for (y, row) in glyph::rows(ch).into_iter().enumerate() {
                        // Adjacent pixels on the same row share one quad.
                        let mut col = 0;
                        while col < 5 {
                            if row & (1 << (4 - col)) == 0 {
                                col += 1;
                                continue;
                            }
                            let start = col;
                            while col < 5 && row & (1 << (4 - col)) != 0 {
                                col += 1;
                            }
                            let top = origin[1] + y as f32 * scale;
                            rect(
                                &mut vertices,
                                camera,
                                [
                                    x + start as f32 * scale,
                                    top,
                                    x + col as f32 * scale,
                                    top + scale,
                                ],
                                *color,
                            );
                        }
                    }
                }
            }
        }
    }
    geometry.append_overlay(&vertices);
}
