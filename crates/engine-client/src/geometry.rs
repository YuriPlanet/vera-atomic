//! CPU-generated colored geometry, batched into a single GPU draw.
use crate::{Camera, HALF_HEIGHT, HALF_WIDTH, entity_xy, facing_direction, project, project_cell};
#[cfg(feature = "window")]
use bytemuck::{Pod, Zeroable};
use engine_render_proto::{Handle, RenderFramePacket, TerrainPacket};
use std::collections::{BTreeSet, HashMap};

#[repr(C)]
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "window", derive(Pod, Zeroable))]
pub struct Vertex {
    pub position: [f32; 2],
    pub color: [f32; 4],
}

fn vertex(camera: &Camera, world: [f32; 2], color: [f32; 4]) -> Vertex {
    let p = camera.screen(world);
    Vertex {
        position: [
            p[0] * 2.0 / camera.size[0] - 1.0,
            1.0 - p[1] * 2.0 / camera.size[1],
        ],
        color,
    }
}

fn polygon(out: &mut Vec<Vertex>, camera: &Camera, points: &[[f32; 2]], color: [f32; 4]) {
    for i in 1..points.len() - 1 {
        for p in [points[0], points[i], points[i + 1]] {
            out.push(vertex(camera, p, color));
        }
    }
}

fn line(
    out: &mut Vec<Vertex>,
    camera: &Camera,
    a: [f32; 2],
    b: [f32; 2],
    width: f32,
    color: [f32; 4],
) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let length = d[0].hypot(d[1]).max(0.001);
    let n = [-d[1] / length * width / 2.0, d[0] / length * width / 2.0];
    polygon(
        out,
        camera,
        &[
            [a[0] + n[0], a[1] + n[1]],
            [b[0] + n[0], b[1] + n[1]],
            [b[0] - n[0], b[1] - n[1]],
            [a[0] - n[0], a[1] - n[1]],
        ],
        color,
    );
}

fn visible(camera: &Camera, p: [f32; 2], radius: f32) -> bool {
    let p = camera.screen(p);
    let r = radius * camera.zoom;
    p[0] >= -r && p[0] <= camera.size[0] + r && p[1] >= -r && p[1] <= camera.size[1] + r
}

/// Terrain and entities are ordered together by ground depth for natural overlap.
pub fn build(
    camera: &Camera,
    terrain: &TerrainPacket,
    frame: &RenderFramePacket,
    selected: &BTreeSet<Handle>,
    drag: Option<([f32; 2], [f32; 2])>,
    patrol: &[(i32, i32)],
) -> Vec<Vertex> {
    let heights: HashMap<_, _> = terrain
        .cells
        .iter()
        .map(|c| ((c.x, c.y), c.height))
        .collect();
    let mut objects = Vec::with_capacity(terrain.cells.len() + frame.entities.len());
    for (i, cell) in terrain.cells.iter().enumerate() {
        let p = project_cell(cell.x, cell.y, cell.height);
        if visible(camera, p, 50.0) {
            objects.push((i64::from(cell.x) + i64::from(cell.y) + 1, 0_u8, i));
        }
    }
    for (i, entity) in frame.entities.iter().enumerate() {
        let [x, y] = entity_xy(entity);
        let h = heights
            .get(&(x.floor() as i32, y.floor() as i32))
            .copied()
            .unwrap_or(0);
        if visible(camera, project(x, y, f32::from(h)), 50.0) {
            objects.push((((x + y) * 1024.0) as i64, 1, i));
        }
    }
    // Terrain uses centered cell coordinates; entities can be fractional.
    for obj in &mut objects {
        if obj.1 == 0 {
            obj.0 *= 1024;
        }
    }
    objects.sort_unstable();
    let mut vertices = Vec::with_capacity(objects.len() * 9);
    for (_, kind, i) in objects {
        if kind == 0 {
            let c = &terrain.cells[i];
            let p = project_cell(c.x, c.y, c.height);
            let shade = (f32::from(c.height) * 0.025).clamp(-0.15, 0.2);
            let color = if c.blocked {
                [0.35 + shade, 0.27 + shade, 0.22 + shade, 1.0]
            } else {
                [0.24 + shade, 0.41 + shade, 0.28 + shade, 1.0]
            };
            polygon(
                &mut vertices,
                camera,
                &[
                    [p[0], p[1] - HALF_HEIGHT + 0.5],
                    [p[0] + HALF_WIDTH - 0.5, p[1]],
                    [p[0], p[1] + HALF_HEIGHT - 0.5],
                    [p[0] - HALF_WIDTH + 0.5, p[1]],
                ],
                color,
            );
        } else {
            let entity = &frame.entities[i];
            let [x, y] = entity_xy(entity);
            let h = heights
                .get(&(x.floor() as i32, y.floor() as i32))
                .copied()
                .unwrap_or(0);
            let p = project(x, y, f32::from(h));
            if selected.contains(&entity.handle) {
                let diamond = [
                    [p[0], p[1] - 10.0],
                    [p[0] + 17.0, p[1]],
                    [p[0], p[1] + 10.0],
                    [p[0] - 17.0, p[1]],
                ];
                for j in 0..4 {
                    line(
                        &mut vertices,
                        camera,
                        diamond[j],
                        diamond[(j + 1) % 4],
                        2.0 / camera.zoom,
                        [1.0, 1.0, 0.2, 1.0],
                    );
                }
            }
            // Spread the 32 player slots evenly around the hue wheel.
            let hue = (entity.house % 32) as f32 / 32.0 * 6.0;
            let mid = 0.25 + 0.65 * (1.0 - (hue % 2.0 - 1.0).abs());
            let color = match hue as u32 {
                0 => [0.9, mid, 0.25, 1.0],
                1 => [mid, 0.9, 0.25, 1.0],
                2 => [0.25, 0.9, mid, 1.0],
                3 => [0.25, mid, 0.9, 1.0],
                4 => [mid, 0.25, 0.9, 1.0],
                _ => [0.9, 0.25, mid, 1.0],
            };
            let dir = facing_direction(entity.facing);
            let side = [-dir[1], dir[0]];
            polygon(
                &mut vertices,
                camera,
                &[
                    [p[0] + dir[0] * 10.0, p[1] + dir[1] * 10.0 - 4.0],
                    [
                        p[0] - dir[0] * 7.0 + side[0] * 6.0,
                        p[1] - dir[1] * 7.0 + side[1] * 6.0 - 4.0,
                    ],
                    [
                        p[0] - dir[0] * 7.0 - side[0] * 6.0,
                        p[1] - dir[1] * 7.0 - side[1] * 6.0 - 4.0,
                    ],
                ],
                color,
            );
        }
    }
    let path: Vec<_> = patrol
        .iter()
        .map(|&(x, y)| project_cell(x, y, *heights.get(&(x, y)).unwrap_or(&0)))
        .collect();
    for segment in path.windows(2) {
        line(
            &mut vertices,
            camera,
            segment[0],
            segment[1],
            2.0 / camera.zoom,
            [1.0, 0.8, 0.1, 1.0],
        );
    }
    for p in path {
        polygon(
            &mut vertices,
            camera,
            &[
                [p[0], p[1] - 4.0 / camera.zoom],
                [p[0] + 4.0 / camera.zoom, p[1]],
                [p[0], p[1] + 4.0 / camera.zoom],
                [p[0] - 4.0 / camera.zoom, p[1]],
            ],
            [1.0, 0.8, 0.1, 1.0],
        );
    }
    if let Some((a, b)) = drag {
        let a = camera.world(a);
        let b = camera.world(b);
        let corners = [a, [b[0], a[1]], b, [a[0], b[1]]];
        for j in 0..4 {
            line(
                &mut vertices,
                camera,
                corners[j],
                corners[(j + 1) % 4],
                1.5 / camera.zoom,
                [0.9, 1.0, 0.4, 1.0],
            );
        }
    }
    vertices
}
