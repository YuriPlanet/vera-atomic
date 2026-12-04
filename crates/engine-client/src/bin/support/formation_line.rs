// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Client-only formation line geometry and bounded assignment.

#[path = "formation_line/assignment.rs"]
mod assignment;
#[path = "formation_line/placement.rs"]
mod placement;

pub(crate) use assignment::assign;
pub(crate) use placement::unique_cells;

const MAX_MEMBERS: usize = 20_000;
const MAX_NODES: usize = 4096;
const NODE_SPACING: f64 = 4.0;

#[derive(Clone, Debug)]
pub(crate) struct FormationPath {
    nodes: Vec<[f32; 2]>,
    block: bool,
}

fn distance(a: [f32; 2], b: [f32; 2]) -> f64 {
    (f64::from(a[0]) - f64::from(b[0])).hypot(f64::from(a[1]) - f64::from(b[1]))
}

impl FormationPath {
    pub(crate) fn new(start: [f32; 2], block: bool) -> Self {
        Self {
            nodes: if start.into_iter().all(f32::is_finite) {
                vec![start]
            } else {
                Vec::new()
            },
            block,
        }
    }

    pub(crate) fn push(&mut self, point: [f32; 2]) -> bool {
        if !point.into_iter().all(f32::is_finite)
            || self
                .nodes
                .last()
                .is_none_or(|&last| distance(last, point) < NODE_SPACING)
        {
            return false;
        }
        if self.nodes.len() < MAX_NODES {
            self.nodes.push(point);
        } else if let Some(last) = self.nodes.last_mut() {
            // Retain a bounded trail while keeping the current endpoint live.
            *last = point;
        }
        true
    }

    pub(crate) fn is_order(&self) -> bool {
        !self.nodes.is_empty()
            && (self.block
                || self
                    .nodes
                    .windows(2)
                    .map(|p| distance(p[0], p[1]))
                    .sum::<f64>()
                    >= f64::from(engine_client::HALF_WIDTH))
    }

    /// One projected-world point per member. No matching is performed here.
    pub(crate) fn points(&self, count: usize) -> Vec<[f32; 2]> {
        if count == 0 || count > MAX_MEMBERS || self.nodes.is_empty() {
            return Vec::new();
        }
        let points = if self.block {
            self.block_points(count)
        } else {
            self.line_points(count)
        };
        if points.iter().flatten().all(|value| value.is_finite()) {
            points
        } else {
            Vec::new()
        }
    }

    fn line_points(&self, count: usize) -> Vec<[f32; 2]> {
        let first = self.nodes[0];
        let last = *self.nodes.last().expect("nonempty path");
        if count == 1 {
            return vec![last];
        }
        let total: f64 = self
            .nodes
            .windows(2)
            .map(|pair| distance(pair[0], pair[1]))
            .sum();
        if total == 0.0 {
            return vec![first; count];
        }
        let mut points = Vec::with_capacity(count);
        let mut segment = 0;
        let mut passed = 0.0;
        for i in 0..count {
            if i + 1 == count {
                points.push(last);
                break;
            }
            let target = total * i as f64 / (count - 1) as f64;
            while segment + 1 < self.nodes.len() - 1 {
                let len = distance(self.nodes[segment], self.nodes[segment + 1]);
                if passed + len >= target {
                    break;
                }
                passed += len;
                segment += 1;
            }
            let a = self.nodes[segment];
            let b = self.nodes[segment + 1];
            let len = distance(a, b);
            let fraction = if len == 0.0 {
                0.0
            } else {
                ((target - passed) / len).clamp(0.0, 1.0)
            };
            points.push([
                (f64::from(a[0]) + (f64::from(b[0]) - f64::from(a[0])) * fraction) as f32,
                (f64::from(a[1]) + (f64::from(b[1]) - f64::from(a[1])) * fraction) as f32,
            ]);
        }
        points
    }

    fn block_points(&self, count: usize) -> Vec<[f32; 2]> {
        let origin = self.nodes[0];
        let end = *self.nodes.last().expect("nonempty path");
        let dx = f64::from(end[0]) - f64::from(origin[0]);
        let dy = f64::from(end[1]) - f64::from(origin[1]);
        let length = dx.hypot(dy);
        let half_width = f64::from(engine_client::HALF_WIDTH);
        let half_height = f64::from(engine_client::HALF_HEIGHT);
        let directions = [
            (2.0 * half_width, 0.0),
            (-2.0 * half_width, 0.0),
            (0.0, 2.0 * half_height),
            (0.0, -2.0 * half_height),
            (half_width, half_height),
            (half_width, -half_height),
            (-half_width, half_height),
            (-half_width, -half_height),
        ];
        let mut along = directions[0];
        let mut columns = ((count as f64 / 2.0).sqrt().round() as usize).max(1);
        if length >= half_width {
            let mut score = f64::NEG_INFINITY;
            for direction in directions {
                let candidate =
                    (direction.0 * dx + direction.1 * dy) / direction.0.hypot(direction.1);
                if candidate > score {
                    score = candidate;
                    along = direction;
                }
            }
            columns = (length / along.0.hypot(along.1)).min(count as f64) as usize + 1;
        }
        columns = columns.clamp(1, count);
        let rows = count.div_ceil(columns);
        let behind = (
            -along.1 * half_width / half_height,
            along.0 * half_height / half_width,
        );
        let stagger = along.0 == 0.0 || along.1 == 0.0;
        (0..count)
            .map(|i| {
                let row = i / columns;
                let in_row = if row + 1 == rows {
                    count - row * columns
                } else {
                    columns
                };
                let mut across = (i % columns + (columns - in_row) / 2) as f64;
                let mut down = row as f64;
                if stagger {
                    down *= 0.5;
                    across += if row % 2 == 1 { 0.5 } else { 0.0 };
                }
                [
                    (f64::from(origin[0]) + across * along.0 + down * behind.0) as f32,
                    (f64::from(origin[1]) + across * along.1 + down * behind.1) as f32,
                ]
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "formation_line/tests.rs"]
mod tests;
