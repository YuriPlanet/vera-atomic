// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional movement visualization using existing world overlay geometry.
use crate::session::SessionHost;
use crate::{
    geometry::{Geometry, Vertex},
    project, project_cell,
};
use engine_map::{CellCoord, StaticMap, SurfaceId, SurfaceNode};
use engine_render_proto::Handle;
use engine_sim::EntityId;
use std::collections::BTreeSet;

fn line(geometry: &mut Geometry<'_>, a: [f32; 2], b: [f32; 2], color: [f32; 4]) {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let length = dx.hypot(dy);
    if length <= f32::EPSILON {
        return;
    }
    let n = [-dy / length, dx / length];
    let points = [
        [a[0] + n[0], a[1] + n[1]],
        [b[0] + n[0], b[1] + n[1]],
        [b[0] - n[0], b[1] - n[1]],
        [a[0] - n[0], a[1] - n[1]],
    ];
    geometry.append_overlay(&[0, 1, 2, 0, 2, 3].map(|i| Vertex {
        position: points[i],
        color,
        depth: 0.0,
    }));
}

pub(super) fn node_point(map: &StaticMap, node: SurfaceNode) -> Option<[f32; 2]> {
    map.surface_cell(node)
        .map(|cell| project_cell(node.cell.x, node.cell.y, cell.height))
}

fn diamond(geometry: &mut Geometry<'_>, map: &StaticMap, node: SurfaceNode, color: [f32; 4]) {
    let Some([x, y]) = node_point(map, node) else {
        return;
    };
    let points = [[x, y - 15.0], [x + 30.0, y], [x, y + 15.0], [x - 30.0, y]];
    geometry.append_overlay(&[0, 1, 2, 0, 2, 3].map(|i| Vertex {
        position: points[i],
        color,
        depth: 0.0,
    }));
}

pub fn append(
    enabled: bool,
    geometry: &mut Geometry<'_>,
    host: &SessionHost,
    selected: &BTreeSet<Handle>,
) {
    if !enabled || selected.is_empty() {
        return;
    }
    let sim = host.sim();
    let Some(map) = sim.debug_navigation_map() else {
        return;
    };
    let mut nearby = BTreeSet::new();
    for handle in selected {
        let Some(center) = EntityId::from_wire(handle.0)
            .and_then(|id| sim.position(id))
            .map(|p| p.cell_floor())
        else {
            continue;
        };
        for dx in -4..=4 {
            for dy in -4..=4 {
                let cell = CellCoord {
                    x: center.x.saturating_add(dx),
                    y: center.y.saturating_add(dy),
                };
                if map.cell(cell).is_some() {
                    nearby.insert(cell);
                }
            }
        }
    }
    for &cell in &nearby {
        for surface in map.surface_ids() {
            let node = SurfaceNode { cell, surface };
            if sim.debug_node_occupied(node) {
                diamond(geometry, map, node, [1.0, 0.1, 0.1, 0.22]);
            }
        }
    }
    let reserved: BTreeSet<_> = sim
        .debug_reservations()
        .filter(|r| nearby.contains(&r.cell))
        .map(|r| SurfaceNode {
            cell: r.cell,
            surface: SurfaceId(r.surface),
        })
        .collect();
    for node in reserved {
        diamond(geometry, map, node, [1.0, 0.5, 0.0, 0.4]);
    }
    for handle in selected {
        let Some(id) = EntityId::from_wire(handle.0) else {
            continue;
        };
        let Some(view) = sim.debug_movement(id) else {
            continue;
        };
        let Some(pose) = sim.spatial_pose(id) else {
            continue;
        };
        if let Some(goal) = view.goal {
            diamond(geometry, map, goal, [1.0, 0.9, 0.0, 0.38]);
        }
        let fixed = |value: engine_math::SimFixed| (value.to_bits() as f64 / 4294967296.0) as f32;
        let mut last = project(
            fixed(pose.position.x),
            fixed(pose.position.y),
            fixed(pose.z),
        );
        for step in view.path {
            let Some(next) = node_point(map, step.node) else {
                continue;
            };
            line(geometry, last, next, [0.0, 1.0, 1.0, 1.0]);
            last = next;
        }
        if let Some(arc) = view.arc {
            let convert = |p: engine_sim::Position| {
                [
                    p.x.to_bits() as f64 / 4294967296.0,
                    p.y.to_bits() as f64 / 4294967296.0,
                ]
            };
            let a = convert(arc.start);
            let b = convert(arc.control);
            let c = convert(arc.end);
            let z = fixed(pose.z);
            let at = |t: f64| {
                let s = 1.0 - t;
                project(
                    (s * s * a[0] + 2.0 * s * t * b[0] + t * t * c[0]) as f32,
                    (s * s * a[1] + 2.0 * s * t * b[1] + t * t * c[1]) as f32,
                    z,
                )
            };
            let mut prior = at(arc.progress as f64 / 4294967296.0);
            for i in 1..=16 {
                let t = arc.progress as f64 / 4294967296.0;
                let next = at(t + (1.0 - t) * f64::from(i) / 16.0);
                line(geometry, prior, next, [0.1, 1.0, 0.2, 1.0]);
                prior = next;
            }
        }
    }
}
