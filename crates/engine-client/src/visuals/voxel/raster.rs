// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared pixel-centre coverage for the colour surface and projected mask.
use super::{Canvas, Point, VoxelError};

const TRIANGLES: [[usize; 3]; 12] = [
    [0, 1, 3],
    [0, 3, 2],
    [4, 6, 7],
    [4, 7, 5],
    [0, 4, 5],
    [0, 5, 1],
    [2, 3, 7],
    [2, 7, 6],
    [0, 2, 6],
    [0, 6, 4],
    [1, 5, 7],
    [1, 7, 3],
];
pub(super) const QUAD: [[usize; 3]; 2] = [[0, 1, 3], [0, 3, 2]];

impl Canvas {
    /// Test the pixel centres inside the projected primitive. Most native VXL
    /// cells touch only one or two centres. Walk that box just once instead of
    /// scanning twelve rounded-out triangle boxes, one per face triangle.
    #[inline]
    fn surface<const MASK: bool, const N: usize>(
        &mut self,
        points: &[Point; N],
        triangles: &[[usize; 3]],
        color: [u8; 4],
    ) -> Result<(), VoxelError> {
        let mut left = points[0].x;
        let mut top = points[0].y;
        let mut right = left;
        let mut bottom = top;
        for p in &points[1..] {
            left = left.min(p.x);
            top = top.min(p.y);
            right = right.max(p.x);
            bottom = bottom.max(p.y);
        }
        let [ox, oy] = self.origin;
        let x0 = ((left - 0.5).ceil() as i32 - ox).max(0) as usize;
        let y0 = ((top - 0.5).ceil() as i32 - oy).max(0) as usize;
        let x1 = (((right + 0.5).floor() as i32 - ox).max(0) as usize).min(self.width);
        let y1 = (((bottom + 0.5).floor() as i32 - oy).max(0) as usize).min(self.height);
        if x0 >= x1 || y0 >= y1 {
            return Ok(());
        }
        self.spend((x1 - x0) * (y1 - y0) * triangles.len())?;
        for y in y0..y1 {
            let py = oy as f32 + y as f32 + 0.5;
            for x in x0..x1 {
                let index = y * self.width + x;
                if MASK && self.rgba[4 * index + 3] != 0 {
                    continue;
                }
                let px = ox as f32 + x as f32 + 0.5;
                for &[a, b, c] in triangles {
                    let [a, b, c] = [points[a], points[b], points[c]];
                    let edge = |p: Point, q: Point, x: f32, y: f32| {
                        (q.x - p.x) * (y - p.y) - (q.y - p.y) * (x - p.x)
                    };
                    let area = edge(a, b, c.x, c.y);
                    if area.abs() < 1e-6 {
                        continue;
                    }
                    let (wa, wb, wc) = (edge(b, c, px, py), edge(c, a, px, py), edge(a, b, px, py));
                    if (area > 0.0 && wa >= 0.0 && wb >= 0.0 && wc >= 0.0)
                        || (area < 0.0 && wa <= 0.0 && wb <= 0.0 && wc <= 0.0)
                    {
                        if MASK {
                            self.rgba[4 * index + 3] = 255;
                            break;
                        }
                        self.write(
                            x,
                            y,
                            (wa * a.depth + wb * b.depth + wc * c.depth) / area,
                            color,
                        );
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn cube(&mut self, points: &[Point; 8], color: [u8; 4]) -> Result<(), VoxelError> {
        self.surface::<false, 8>(points, &TRIANGLES, color)
    }

    pub(super) fn shadow_cell<const N: usize>(
        &mut self,
        points: &[Point; N],
    ) -> Result<(), VoxelError> {
        self.surface::<true, N>(
            points,
            if N == 4 { &QUAD } else { &TRIANGLES },
            [0, 0, 0, 255],
        )
    }

    #[cfg(test)]
    pub(super) fn triangle(
        &mut self,
        vertices: [Point; 3],
        color: [u8; 4],
    ) -> Result<(), VoxelError> {
        self.surface::<false, 3>(&vertices, &[[0, 1, 2]], color)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Footprint {
    radius: f32,
}
impl Footprint {
    /// A transformed voxel projects to at most this many pixel centres
    /// on either axis, including both ends of a closed interval.
    pub(super) fn max_span(self) -> u64 {
        ((self.radius * 2.).floor() as u64 + 1).min(super::MAX_SIDE as u64)
    }
    pub(super) fn new(
        step: [f32; 3],
        bounds: [f32; 6],
        matrix: &[f32; 12],
        scale: f32,
        pose: Option<super::pose::VoxelPose>,
        expansion: f32,
    ) -> Self {
        let mut magnitude = 0.;
        let mut radius_sq = 0.;
        for row in matrix.as_chunks::<4>().0 {
            let mut span = 0.;
            for i in 0..3 {
                span += row[i].abs() * step[i];
                magnitude += row[i].abs() * (bounds[i].abs() + bounds[i + 3].abs());
            }
            magnitude += row[3].abs() * scale;
            radius_sq += span * span;
        }
        let factor = pose.map_or(1.0, |p| f32::from(p.scale_percent) / 100.);
        magnitude *= factor;
        if let Some(p) = pose {
            for i in 0..3 {
                magnitude += f32::from(p.scale_pivot[i]).abs() * (1. + factor)
                    + f32::from(p.turret_offset[i]).abs()
                    + 2. * f32::from(p.barrel_pivot[i]).abs();
            }
        }
        // Each rigid pose preserves length. Bound round-off in the chain
        // (including the HVA translation and both pivots) before allowing
        // centre-pass occlusion. The rounded camera basis needs a small
        // additional margin over a unit projection.
        let error = (magnitude + 1.) * (512. * f32::EPSILON);
        Self {
            radius: (radius_sq.sqrt() * 0.5 * factor + error) * expansion * 1.001,
        }
    }
}

impl Canvas {
    #[inline]
    pub(super) fn visible<const MASK: bool>(&self, p: Point, footprint: Footprint) -> bool {
        let r = footprint.radius;
        if r >= 2.0 {
            return true;
        }
        let [ox, oy] = self.origin;
        let x0 = ((p.x - r - 0.5).ceil() as i32 - ox).max(0) as usize;
        let y0 = ((p.y - r - 0.5).ceil() as i32 - oy).max(0) as usize;
        let x1 = (((p.x + r + 0.5).floor() as i32 - ox).max(0) as usize).min(self.width);
        let y1 = (((p.y + r + 0.5).floor() as i32 - oy).max(0) as usize).min(self.height);
        for y in y0..y1 {
            for x in x0..x1 {
                let pixel = y * self.width + x;
                let visible = if MASK {
                    self.rgba[4 * pixel + 3] == 0
                } else {
                    self.depth[pixel] <= p.depth + r + 1. / super::DEPTH_STEPS
                };
                if visible {
                    return true;
                }
            }
        }
        false
    }
}
