// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Physical-pixel sidebar and world-space placement feedback.

mod font;
mod glyph;
use crate::ui_canvas::FontRole;
#[cfg(feature = "window")]
pub(crate) use font::native_bitmap_scale;
pub use font::{install as install_fonts, measure as measure_role, measure_height};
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

fn clipped_rect(
    out: &mut Vec<Vertex>,
    camera: &Camera,
    bounds: [f32; 4],
    clip: [f32; 4],
    color: [f32; 4],
) {
    if clip.iter().any(|v| !v.is_finite()) {
        return;
    }
    rect(
        out,
        camera,
        [
            bounds[0].max(clip[0]),
            bounds[1].max(clip[1]),
            bounds[2].min(clip[2]),
            bounds[3].min(clip[3]),
        ],
        color,
    );
}

/// Width of the same cell advances used by both bitmap and optional CJK glyphs.
pub fn measure_text(text: &str, scale: u32) -> f32 {
    measure_scaled_text(text, scale as f32)
}

/// Width using the same fractional scale as canvas text rendering.
pub fn measure_scaled_text(text: &str, scale: f32) -> f32 {
    measure_role(FontRole::Body, text, scale)
}

/// Draw the ordered sidebar DTO as one final overlay. Glyphs use a 6×8 cell;
/// unsupported characters use a visible box instead of disappearing.
pub fn append_sidebar(geometry: &mut Geometry<'_>, camera: &Camera, draws: &[SidebarDraw]) {
    append_sidebar_impl(geometry, camera, draws, true, None);
}

pub fn append_sidebar_with_font(
    geometry: &mut Geometry<'_>,
    camera: &Camera,
    draws: &[SidebarDraw],
    font_path: Option<&std::path::Path>,
) {
    append_sidebar_impl(geometry, camera, draws, true, font_path);
}

fn append_sidebar_impl(
    geometry: &mut Geometry<'_>,
    camera: &Camera,
    draws: &[SidebarDraw],
    use_font: bool,
    font_path: Option<&std::path::Path>,
) {
    if use_font {
        font::ensure(font_path);
    }
    let mut vertices = Vec::new();
    for draw in draws {
        match draw {
            #[cfg(feature = "window")]
            SidebarDraw::Backdrop { rect, sigma } => {
                if *sigma == 0 || !rect.iter().all(|v| v.is_finite()) {
                    continue;
                }
                let bounds = rect.map(|v| v.round().max(0.) as u32);
                if bounds[0] >= bounds[2] || bounds[1] >= bounds[3] {
                    continue;
                }
                geometry.append_overlay(&vertices);
                vertices.clear();
                geometry.commands.push(crate::geometry::Draw::Backdrop {
                    rect: bounds,
                    sigma: *sigma,
                });
            }
            SidebarDraw::Texture {
                rect: bounds,
                clip,
                image,
            }
            | SidebarDraw::Cameo {
                rect: bounds,
                clip,
                image,
            } => {
                image_run(geometry, camera, &mut vertices, bounds, clip, image);
            }
            SidebarDraw::Rect {
                rect: bounds,
                color,
            } => rect(&mut vertices, camera, *bounds, *color),
            SidebarDraw::Text { .. } | SidebarDraw::ClippedText { .. } => {
                let (origin, text, color, scale, clip, role) = match draw {
                    SidebarDraw::Text {
                        origin,
                        text,
                        color,
                        scale,
                    } => (
                        origin,
                        text,
                        color,
                        *scale as f32,
                        [0.0, 0.0, camera.size[0], camera.size[1]],
                        FontRole::Body,
                    ),
                    SidebarDraw::ClippedText {
                        origin,
                        text,
                        color,
                        scale,
                        clip,
                        role,
                    } => (origin, text, color, *scale, *clip, *role),
                    _ => unreachable!(),
                };
                if !scale.is_finite() || scale <= 0.0 {
                    continue;
                }
                let ink = color.map(|c| (c * 255.).round() as u8);
                let raster = font::raster_scale(role, scale);
                if use_font && let Some(image) = font::texture(role, text, raster, ink) {
                    let [left, top] = origin.map(f32::round);
                    let stretch = scale / raster;
                    let bounds = [
                        left,
                        top,
                        left + image.width as f32 * stretch,
                        top + image.height as f32 * stretch,
                    ];
                    image_run(geometry, camera, &mut vertices, &bounds, &clip, &image);
                    continue;
                }
                // The sRGB glyph texture normally decodes RGB on sampling.
                // Vector fallback needs that same decode before vertex blending.
                let [r, g, b, a] = ink;
                let mut linear = crate::geometry::linear_rgba([r, g, b]);
                linear[3] = f32::from(a) / 255.;
                let mut x = origin[0];
                for ch in text.chars() {
                    if x >= clip[2] {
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
                            clipped_rect(
                                &mut vertices,
                                camera,
                                [
                                    x + start as f32 * scale,
                                    top,
                                    x + col as f32 * scale,
                                    top + scale,
                                ],
                                clip,
                                linear,
                            );
                        }
                    }
                    x += if ch.is_ascii() {
                        6.0 * scale
                    } else {
                        12.0 * scale
                    };
                }
            }
        }
    }
    geometry.append_overlay(&vertices);
}

fn image_run(
    geometry: &mut Geometry<'_>,
    camera: &Camera,
    vertices: &mut Vec<Vertex>,
    bounds: &[f32; 4],
    clip: &[f32; 4],
    image: &std::sync::Arc<crate::sprite::SpriteFrame>,
) {
    geometry.append_overlay(vertices);
    vertices.clear();
    let width = bounds[2] - bounds[0];
    let height = bounds[3] - bounds[1];
    let area = [
        bounds[0].max(clip[0]),
        bounds[1].max(clip[1]),
        bounds[2].min(clip[2]),
        bounds[3].min(clip[3]),
    ];
    if width <= 0.0
        || height <= 0.0
        || area[0] >= area[2]
        || area[1] >= area[3]
        || bounds.iter().chain(clip).any(|v| !v.is_finite())
    {
        return;
    }
    let uv = [
        (area[0] - bounds[0]) / width,
        (area[1] - bounds[1]) / height,
        (area[2] - bounds[0]) / width,
        (area[3] - bounds[1]) / height,
    ];
    let top_left = camera.world([area[0], area[1]]);
    let bottom_right = camera.world([area[2], area[3]]);
    geometry.append_texture(crate::geometry::OverlayTexture {
        frame: std::sync::Arc::clone(image),
        rect: [top_left[0], top_left[1], bottom_right[0], bottom_right[1]],
        uv,
    });
}
