// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Cue-seeded beam polylines and bounded, terrain-projected ground tint.
use crate::{
    Camera, HALF_HEIGHT, HALF_WIDTH,
    geometry::{Geometry, Vertex},
    project,
    terrain::TerrainIndex,
    visuals::{BeamKind, BeamStyle},
};
use engine_math::mix_u64;

#[derive(Clone, Copy)]
struct Point {
    screen: [f32; 2],
    world: [f32; 3],
}

/// Invert a screen-space offset at the endpoint's height for fog sampling.
pub(super) fn fog_corner(world: [f32; 3], corner: [f32; 2]) -> [f32; 2] {
    let anchor = project(world[0], world[1], world[2]);
    let dx = (corner[0] - anchor[0]) / HALF_WIDTH;
    let dy = (corner[1] - anchor[1]) / HALF_HEIGHT;
    [world[0] + (dx + dy) * 0.5, world[1] + (dy - dx) * 0.5]
}

/// Conservative projected bounds; bends cannot exceed twice amplitude.
fn visible(camera: &Camera, from: [f32; 2], to: [f32; 2], padding: f32) -> bool {
    if !camera.zoom.is_finite()
        || camera.zoom <= 0.0
        || !padding.is_finite()
        || camera
            .size
            .iter()
            .chain(camera.center.iter())
            .any(|v| !v.is_finite())
        || from.iter().chain(to.iter()).any(|v| !v.is_finite())
    {
        return true;
    }
    let a = camera.screen(from);
    let b = camera.screen(to);
    let padding = padding * camera.zoom;
    !(a[0].max(b[0]) + padding < 0.0
        || a[1].max(b[1]) + padding < 0.0
        || a[0].min(b[0]) - padding >= camera.size[0]
        || a[1].min(b[1]) - padding >= camera.size[1])
}

pub(super) fn draw_in_view(
    geometry: &mut Geometry<'_>,
    camera: &Camera,
    (from, to): ([f32; 3], [f32; 3]),
    style: BeamStyle,
    seed: u64,
    age: u64,
    opacity: f32,
) {
    if geometry.world_effect_remaining() < 6 {
        return;
    }
    let a = project(from[0], from[1], from[2]);
    let b = project(to[0], to[1], to[2]);
    if visible(
        camera,
        a,
        b,
        f32::from(style.amplitude) * 2.0 + f32::from(style.width) * 4.0,
    ) {
        draw(geometry, from, to, style, seed, age, opacity);
    }
}

/// Existing FireBeam uses the same fog-aware line as authored beams.
pub(super) fn legacy(
    geometry: &mut Geometry<'_>,
    camera: &Camera,
    from: [f32; 3],
    to: [f32; 3],
    color: [f32; 4],
) {
    if geometry.world_effect_remaining() < 6 {
        return;
    }
    let a = project(from[0], from[1], from[2]);
    let b = project(to[0], to[1], to[2]);
    if !visible(camera, a, b, 1.0) {
        return;
    }
    let length = (b[0] - a[0]).hypot(b[1] - a[1]);
    if length < 0.1 {
        return;
    }
    let count = ((length / 20.0).ceil() as usize).clamp(1, 16);
    let points: Vec<_> = (0..=count)
        .map(|i| {
            let t = i as f32 / count as f32;
            let world = std::array::from_fn(|axis| from[axis] + (to[axis] - from[axis]) * t);
            Point {
                screen: project(world[0], world[1], world[2]),
                world,
            }
        })
        .collect();
    line(geometry, &points, color, 1.0, 0.0);
}

fn midpoint_offsets(count: usize, amplitude: f32, seed: u64) -> Vec<f32> {
    let mut values = vec![0.0; count + 1];
    let mut stack = vec![(0, count, amplitude)];
    while let Some((left, right, spread)) = stack.pop() {
        if right - left < 2 {
            continue;
        }
        let middle = (left + right) / 2;
        let bits = mix_u64(seed ^ (middle as u64).wrapping_mul(0x9e3779b97f4a7c15));
        let random = (bits as u16 as f32 / 32767.5) - 1.0;
        values[middle] = (values[left] + values[right]) * 0.5 + random * spread;
        stack.push((middle, right, spread * 0.5));
        stack.push((left, middle, spread * 0.5));
    }
    values
}

fn polyline(
    from: [f32; 3],
    to: [f32; 3],
    style: BeamStyle,
    seed: u64,
    age: u64,
    strand: u8,
) -> Vec<Point> {
    let from_screen = project(from[0], from[1], from[2]);
    let to_screen = project(to[0], to[1], to[2]);
    let delta = [to_screen[0] - from_screen[0], to_screen[1] - from_screen[1]];
    let length = delta[0].hypot(delta[1]);
    if length < 0.1 {
        return Vec::new();
    }
    let normal = [-delta[1] / length, delta[0] / length];
    let count = usize::from(style.segments);
    let offsets = midpoint_offsets(
        count,
        f32::from(style.amplitude),
        seed ^ u64::from(strand).wrapping_mul(0xd6e8feb86659fd93) ^ age.rotate_left(17),
    );
    (0..=count)
        .map(|i| {
            let t = i as f32 / count as f32;
            let world = std::array::from_fn(|axis| from[axis] + (to[axis] - from[axis]) * t);
            let shift = if style.kind == BeamKind::Radiation {
                (t * std::f32::consts::TAU * 2.0 + age as f32 * 0.45).sin()
                    * (t * std::f32::consts::PI).sin()
                    * f32::from(style.amplitude)
            } else {
                offsets[i]
            };
            Point {
                screen: [
                    from_screen[0] + delta[0] * t + normal[0] * shift,
                    from_screen[1] + delta[1] * t + normal[1] * shift,
                ],
                world,
            }
        })
        .collect()
}

fn line(geometry: &mut Geometry<'_>, points: &[Point], color: [f32; 4], width: f32, offset: f32) {
    for pair in points.windows(2) {
        if geometry.world_effect_remaining() < 6 {
            break;
        }
        let [a, b] = [pair[0], pair[1]];
        let delta = [b.screen[0] - a.screen[0], b.screen[1] - a.screen[1]];
        let len = delta[0].hypot(delta[1]);
        if len < 0.01 {
            continue;
        }
        let normal = [-delta[1] / len, delta[0] / len];
        let corners = [
            [
                a.screen[0] + normal[0] * (offset - width),
                a.screen[1] + normal[1] * (offset - width),
            ],
            [
                a.screen[0] + normal[0] * (offset + width),
                a.screen[1] + normal[1] * (offset + width),
            ],
            [
                b.screen[0] + normal[0] * (offset + width),
                b.screen[1] + normal[1] * (offset + width),
            ],
            [
                b.screen[0] + normal[0] * (offset - width),
                b.screen[1] + normal[1] * (offset - width),
            ],
        ];
        let indices = [0, 1, 2, 0, 2, 3];
        let depths = [geometry.depth_at(a.world), geometry.depth_at(b.world)];
        let vertices = indices.map(|i| Vertex {
            position: corners[i],
            color,
            depth: depths[usize::from(i >= 2)],
        });
        let fog = indices.map(|i| {
            let point = if i < 2 { a } else { b };
            fog_corner(point.world, corners[i])
        });
        geometry.append_world_effect(&vertices, &fog);
    }
}

pub(super) fn draw(
    geometry: &mut Geometry<'_>,
    from: [f32; 3],
    to: [f32; 3],
    style: BeamStyle,
    seed: u64,
    age: u64,
    opacity: f32,
) {
    if geometry.world_effect_remaining() < 6 {
        return;
    }
    let rgb = |color: [u8; 3], alpha: f32| {
        [
            f32::from(color[0]) / 255.0,
            f32::from(color[1]) / 255.0,
            f32::from(color[2]) / 255.0,
            alpha * opacity,
        ]
    };
    let width = f32::from(style.width);
    match style.kind {
        BeamKind::Electric => {
            for strand in 0..style.strands {
                if geometry.world_effect_remaining() < 6 {
                    break;
                }
                let points = polyline(from, to, style, seed, age, strand);
                let color = if strand + 1 == style.strands {
                    style.core
                } else {
                    style.color
                };
                line(geometry, &points, rgb(style.color, 0.3), width * 1.25, 0.0);
                line(geometry, &points, rgb(color, 1.0), width * 0.5, 0.0);
            }
        }
        BeamKind::Laser => {
            let points = polyline(from, to, style, seed, 0, 0);
            let outer = std::array::from_fn(|channel| {
                let spread = i32::from(style.spread[channel]);
                let random = mix_u64(seed ^ age.rotate_left(13) ^ channel as u64);
                let delta = (random % (2 * spread + 1) as u64) as i32 - spread;
                (i32::from(style.color[channel]) + delta).clamp(0, 255) as u8
            });
            let width = width * (0.15 + 0.85 * opacity.clamp(0.0, 1.0));
            line(geometry, &points, rgb(outer, 0.4), width * 1.5, 0.0);
            line(
                geometry,
                &points,
                rgb(style.core, 1.0),
                width * 0.3,
                -width * 0.45,
            );
            line(
                geometry,
                &points,
                rgb(style.core, 1.0),
                width * 0.3,
                width * 0.45,
            );
        }
        BeamKind::Radiation => {
            let points = polyline(from, to, style, seed, age, 0);
            line(geometry, &points, rgb(style.color, 0.5), width, 0.0);
            line(geometry, &points, rgb(style.core, 1.0), width * 0.4, 0.0);
        }
    }
}

/// Maximum cell visits across all stains in one draw, independent of map size.
const MAX_GROUND_CELLS: usize = 1024;

pub(super) fn ground(
    geometry: &mut Geometry<'_>,
    camera: &Camera,
    terrain: &TerrainIndex,
    center: (i32, i32),
    style: BeamStyle,
    opacity: f32,
    visited: &mut usize,
) {
    if geometry.fog.as_ref().is_some_and(|fog| {
        fog.view.get(center.0, center.1) == engine_render_proto::fog::FogCell::Unexplored
    }) {
        return;
    }
    let radius = i32::from(style.ground_radius);
    if radius == 0 {
        return;
    }
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            if *visited >= MAX_GROUND_CELLS || geometry.world_effect_remaining() < 6 {
                return;
            }
            let distance = ((dx * dx + dy * dy) as f32).sqrt();
            if distance > radius as f32 {
                continue;
            }
            let (Some(x), Some(y)) = (center.0.checked_add(dx), center.1.checked_add(dy)) else {
                continue;
            };
            if !terrain.contains_cell(x, y) {
                continue;
            }
            let cell_center = crate::project_cell(x, y, terrain.height(x, y));
            // Analytic ramps rise at most two levels above the base cell.
            if !visible(
                camera,
                cell_center,
                cell_center,
                HALF_WIDTH + 2.0 * crate::HEIGHT_STEP,
            ) {
                continue;
            }
            *visited += 1;
            let color = [
                f32::from(style.ground_color[0]) / 255.0,
                f32::from(style.ground_color[1]) / 255.0,
                f32::from(style.ground_color[2]) / 255.0,
                opacity * f32::from(style.ground_opacity) / 100.0
                    * (1.0 - distance / (radius as f32 + 1.0)),
            ];
            let level = terrain.height(x, y);
            let ramp = terrain.ramp(x, y).unwrap_or(0);
            // Four-by-four sampling follows the same visible per-pixel terrain depth.
            for row in 0..4 {
                for col in 0..4 {
                    if geometry.world_effect_remaining() < 6 {
                        return;
                    }
                    let uv = |n: i32| (n as f32 / 4.0).clamp(0.001, 0.999);
                    let coords = [
                        [uv(col), uv(row)],
                        [uv(col + 1), uv(row)],
                        [uv(col + 1), uv(row + 1)],
                        [uv(col), uv(row + 1)],
                    ];
                    let mut verts = [Vertex {
                        position: [0.0; 2],
                        color,
                        depth: 0.0,
                    }; 4];
                    let mut valid = true;
                    for (i, [u, v]) in coords.into_iter().enumerate() {
                        let q = |fraction: f32| (f64::from(fraction) * 4_294_967_296.0) as i64;
                        let height = engine_map::sample_ramp(
                            level,
                            ramp,
                            q(u),
                            q(v),
                            engine_math::TERRAIN_LEVEL_Q32,
                        )
                        .map_or_else(
                            || engine_math::terrain_level_z(level).to_bits(),
                            |sample| sample.height,
                        );
                        let z = (height as f64 / 4_294_967_296.0) as f32;
                        let p = project(x as f32 + u, y as f32 + v, z);
                        if let Some(depth) = terrain.depth_on_cell(x, y, p) {
                            verts[i] = Vertex {
                                position: p,
                                color,
                                depth: depth + 0.05,
                            };
                        } else {
                            valid = false;
                            break;
                        }
                    }
                    if valid {
                        let indices = [0, 1, 2, 0, 2, 3];
                        let vertices = indices.map(|i| verts[i]);
                        let fog =
                            indices.map(|i| [x as f32 + coords[i][0], y as f32 + coords[i][1]]);
                        geometry.append_world_surface_effect(&vertices, &fog);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "beam_tests.rs"]
mod tests;
