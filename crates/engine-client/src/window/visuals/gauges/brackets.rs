// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Selected volumes share the real footprint with the bar compiler.
//! Back edges participate in world depth. Front edges are selection UI.
use crate::{
    geometry::Geometry,
    geometry::{Vertex, line},
};

pub(super) fn append(
    geometry: &mut Geometry<'_>,
    work: &mut Vec<Vertex>,
    [x, y]: [f32; 2],
    base: f32,
    corners: [[i16; 2]; 4],
    rise: i16,
) {
    let points = std::array::from_fn::<_, 8, _>(|i| {
        let [dx, dy] = corners[i % 4].map(f32::from);
        let height = if i < 4 { 0. } else { f32::from(rise) };
        [x + dx + 0.5, y + dy - height + 0.5, base + dy + 1.]
    });
    work.clear();
    for (a, b) in [(0, 4), (0, 1), (0, 2), (4, 6), (4, 5)] {
        stub(work, points[a], points[b]);
        stub(work, points[b], points[a]);
    }
    geometry.append_surface_effect(work);
    work.clear();
    for (a, b) in [(3, 2), (3, 1), (2, 6), (1, 5)] {
        stub(work, points[a], points[b]);
        stub(work, points[b], points[a]);
    }
    for (a, b) in [(3, 7), (5, 7), (6, 7)] {
        stub(work, points[a], points[b]);
    }
    geometry.append_overlay(work);
}

fn stub(vertices: &mut Vec<Vertex>, from: [f32; 3], toward: [f32; 3]) {
    let [x, y, z] = from;
    let dx = (toward[0] - x) * 0.25;
    let dy = (toward[1] - y) * 0.25;
    let dz = (toward[2] - z) * 0.25;
    let start = vertices.len();
    line(
        vertices,
        [x, y],
        [x + dx, y + dy],
        1.,
        crate::geometry::linear_rgba([252; 3]),
    );
    let length2 = dx * dx + dy * dy;
    for v in &mut vertices[start..] {
        let [px, py] = v.position;
        v.depth = z + dz * ((px - x) * dx + (py - y) * dy) / length2;
    }
}
