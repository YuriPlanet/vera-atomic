// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared, bounded fixed-point area geometry.
use super::{CellBounds, CellCoord, Layer, Position, SpatialPose};
use engine_schema::AreaShape;

const ONE: i128 = 1_i128 << 32;

#[derive(Clone, Copy)]
pub(crate) struct Direction {
    x: i64,
    y: i64,
    length: i128,
    exact: Option<(i128, i128)>,
}

impl Direction {
    pub(crate) fn components(self) -> (i64, i64) {
        (self.x, self.y)
    }

    pub(crate) fn between(from: Position, to: Position) -> Option<Self> {
        let dx = i128::from(to.x.to_bits()) - i128::from(from.x.to_bits());
        let dy = i128::from(to.y.to_bits()) - i128::from(from.y.to_bits());
        let max = dx.abs().max(dy.abs());
        if max == 0 {
            return None;
        }
        let x = (dx * ONE / max) as i64;
        let y = (dy * ONE / max) as i64;
        let length = (i128::from(x) * i128::from(x) + i128::from(y) * i128::from(y)) as u128;
        Some(Self {
            x,
            y,
            length: length.isqrt() as i128,
            exact: Some((dx, dy)),
        })
    }

    pub(crate) fn facing(facing: u16) -> Self {
        let (x, y) = match facing {
            0 => (ONE as i64, 0),
            8192 => (ONE as i64, ONE as i64),
            16384 => (0, ONE as i64),
            24576 => (-(ONE as i64), ONE as i64),
            32768 => (-(ONE as i64), 0),
            40960 => (-(ONE as i64), -(ONE as i64)),
            49152 => (0, -(ONE as i64)),
            57344 => (ONE as i64, -(ONE as i64)),
            _ => {
                let mut angle = i32::from(facing as i16);
                let mut sign = 1_i64;
                if angle > 16384 {
                    angle -= 32768;
                    sign = -1;
                }
                if angle < -16384 {
                    angle += 32768;
                    sign = -1;
                }
                let (mut x, mut y) = (2_608_131_496_i64, 0_i64);
                for (shift, turn) in [
                    8192, 4836, 2555, 1297, 651, 326, 163, 81, 41, 20, 10, 5, 3, 1, 1,
                ]
                .into_iter()
                .enumerate()
                {
                    let direction = if angle >= 0 { 1_i64 } else { -1 };
                    let next_x = x - direction * (y >> shift);
                    y += direction * (x >> shift);
                    x = next_x;
                    angle -= direction as i32 * turn;
                }
                (x * sign, y * sign)
            }
        };
        let length = (i128::from(x) * i128::from(x) + i128::from(y) * i128::from(y)) as u128;
        Self {
            x,
            y,
            length: length.isqrt() as i128,
            exact: None,
        }
    }
}

fn offsets(a: Position, b: Position) -> (i128, i128) {
    (
        i128::from(b.x.to_bits()) - i128::from(a.x.to_bits()),
        i128::from(b.y.to_bits()) - i128::from(a.y.to_bits()),
    )
}

#[derive(Clone, Copy)]
pub(crate) struct SearchArea {
    index_margin: i64,
    origin: Position,
    radius: i64,
    z: i64,
    shape: AreaShape,
    direction: Option<Direction>,
}

impl SearchArea {
    /// Only broad-phase clipping changes. Distances use the original geometry.
    pub(crate) fn with_index_margin(mut self, margin: i64) -> Self {
        self.index_margin = margin;
        self
    }

    #[cfg(test)]
    pub(super) fn square(mut self) -> Self {
        self.shape = AreaShape::Square;
        self
    }
    pub(crate) fn new(origin: Position, radius: i64) -> Result<Self, ()> {
        Self::world(
            SpatialPose {
                position: origin,
                z: super::super::SimFixed::from_bits(0),
                layer: Layer::Ground,
                surface_id: 0,
            },
            radius,
            AreaShape::Cylinder,
        )
    }

    pub(crate) fn world(origin: SpatialPose, radius: i64, shape: AreaShape) -> Result<Self, ()> {
        Self::directed(origin, radius, shape, None)
    }

    pub(crate) fn directed(
        origin: SpatialPose,
        radius: i64,
        shape: AreaShape,
        direction: Option<Direction>,
    ) -> Result<Self, ()> {
        if radius < 0
            || (matches!(shape, AreaShape::Cone { .. } | AreaShape::Line { .. })
                && direction.is_none())
        {
            return Err(());
        }
        Ok(Self {
            index_margin: 0,
            origin: origin.position,
            radius,
            z: origin.z.to_bits(),
            shape,
            direction,
        })
    }

    pub(crate) fn distance_squared(self, pose: SpatialPose) -> Option<i128> {
        // Bound each magnitude before widening. Two squares of non-negative
        // i64 values always fit in i128, even at opposite coordinate extremes.
        let radial = matches!(self.shape, AreaShape::Cylinder | AreaShape::Sphere);
        if radial {
            let dx = self.origin.x.to_bits().abs_diff(pose.position.x.to_bits());
            let dy = self.origin.y.to_bits().abs_diff(pose.position.y.to_bits());
            if dx.max(dy) > self.radius as u64 {
                return None;
            }
            let limit = i128::from(self.radius).pow(2);
            let mut squared = i128::from(dx).pow(2) + i128::from(dy).pow(2);
            if self.shape == AreaShape::Sphere {
                let dz = self.z.abs_diff(pose.z.to_bits());
                if squared > limit || dz > self.radius as u64 {
                    return None;
                }
                squared += i128::from(dz).pow(2);
            }
            return (squared <= limit).then_some(squared);
        }
        let (dx, dy) = offsets(self.origin, pose.position);
        let squared = dx.checked_mul(dx)?.checked_add(dy.checked_mul(dy)?)?;
        match self.shape {
            AreaShape::Sphere | AreaShape::Cylinder => unreachable!(),
            AreaShape::GridSquare => {
                let a = self.origin.cell_floor();
                let b = pose.position.cell_floor();
                let cells = a.x.abs_diff(b.x).max(a.y.abs_diff(b.y));
                let distance = i128::from(cells) << 32;
                (distance <= i128::from(self.radius)).then(|| distance * distance)
            }
            AreaShape::Square => {
                let distance = dx.abs().max(dy.abs());
                (distance <= i128::from(self.radius)).then_some(distance * distance)
            }
            AreaShape::Cone { cos_half_angle } => {
                if squared > i128::from(self.radius).pow(2) {
                    return None;
                }
                if squared == 0 {
                    return Some(0);
                }
                let direction = self.direction?;
                let dot = dx * i128::from(direction.x) + dy * i128::from(direction.y);
                if dot < 0 {
                    return None;
                }
                if cos_half_angle == ONE as i64
                    && let Some((x, y)) = direction.exact
                {
                    let cross = dx.checked_mul(y)?.checked_sub(dy.checked_mul(x)?)?;
                    return (cross == 0).then_some(squared);
                }
                let distance = (squared as u128).isqrt() as i128;
                (dot * ONE >= distance * direction.length * i128::from(cos_half_angle))
                    .then_some(squared)
            }
            AreaShape::Line {
                half_width,
                stop_at_target,
            } => {
                let direction = self.direction?;
                if stop_at_target {
                    // Compare the exact projection against the endpoint, including
                    // the entire cap. A facing alone is not an endpoint.
                    let (x, y) = direction.exact?;
                    if (dx - x)
                        .checked_mul(x)?
                        .checked_add((dy - y).checked_mul(y)?)?
                        > 0
                    {
                        return None;
                    }
                }
                let dot = dx * i128::from(direction.x) + dy * i128::from(direction.y);
                let cross = dx * i128::from(direction.y) - dy * i128::from(direction.x);
                if let Some((x, y)) = direction.exact {
                    let exact_cross = dx.checked_mul(y)?.checked_sub(dy.checked_mul(x)?)?;
                    if exact_cross == 0 {
                        let exact_dot = dx.checked_mul(x)?.checked_add(dy.checked_mul(y)?)?;
                        return (exact_dot >= 0 && squared <= i128::from(self.radius).pow(2))
                            .then_some(squared);
                    }
                }
                let lateral = if half_width == 0 {
                    match direction.exact {
                        Some((x, y)) => dx.checked_mul(y)?.checked_sub(dy.checked_mul(x)?)? == 0,
                        None => cross == 0,
                    }
                } else {
                    cross.abs() <= i128::from(half_width) * direction.length
                };
                (dot >= 0 && dot <= i128::from(self.radius) * direction.length && lateral)
                    .then_some(squared)
            }
        }
    }

    /// Whether a cell rectangle can participate in the local path around the origin.
    /// Circular shapes intersect the exact cell rectangle; authored boxes stay bounded
    /// by their clipped cells.
    pub(crate) fn cell_within_path(self, cell: CellCoord) -> bool {
        if matches!(self.shape, AreaShape::Square | AreaShape::GridSquare) {
            return true;
        }
        let clamp = |origin: i64, first: i32| -> i128 {
            let low = i128::from(first) << 32;
            let high = low + ONE;
            i128::from(origin).clamp(low, high)
        };
        let origin_x = i128::from(self.origin.x.to_bits());
        let origin_y = i128::from(self.origin.y.to_bits());
        let dx = origin_x - clamp(self.origin.x.to_bits(), cell.x);
        let dy = origin_y - clamp(self.origin.y.to_bits(), cell.y);
        let Some(squared) = dx
            .checked_mul(dx)
            .and_then(|dx| dy.checked_mul(dy).and_then(|dy| dx.checked_add(dy)))
        else {
            return false;
        };
        let reach = i128::from(self.radius)
            + match self.shape {
                AreaShape::Line { half_width, .. } => i128::from(half_width),
                _ => 0,
            };
        squared <= reach.pow(2)
    }

    #[cfg(test)]
    pub(crate) fn circular_distance_squared(self, position: Position) -> Option<i128> {
        let (dx, dy) = offsets(self.origin, position);
        let squared = dx.checked_mul(dx)?.checked_add(dy.checked_mul(dy)?)?;
        (squared <= i128::from(self.radius).pow(2)).then_some(squared)
    }

    pub(crate) fn clipped_cells(self, bounds: CellBounds) -> Option<(CellCoord, CellCoord)> {
        let extent = match self.shape {
            AreaShape::Line { half_width, .. } => self.radius.saturating_add(half_width),
            _ => self.radius,
        };
        let radius = i128::from(extent) + i128::from(self.index_margin);
        let clip_axis = |origin: i64, first: i32, length: usize| {
            let origin = i128::from(origin);
            let first = i128::from(first);
            let lower = ((origin - radius) >> 32).max(first);
            let upper = ((origin + radius) >> 32).min(first + length as i128 - 1);
            (lower <= upper).then_some((lower as i32, upper as i32))
        };
        let (left, right) = clip_axis(self.origin.x.to_bits(), bounds.min().x, bounds.width())?;
        let (top, bottom) = clip_axis(self.origin.y.to_bits(), bounds.min().y, bounds.height())?;
        Some((
            CellCoord { x: left, y: top },
            CellCoord {
                x: right,
                y: bottom,
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SimFixed;

    fn pose(x: i32, y: i32, z: i32) -> SpatialPose {
        SpatialPose {
            position: Position {
                x: SimFixed::from_int(x),
                y: SimFixed::from_int(y),
            },
            z: SimFixed::from_int(z),
            layer: Layer::Ground,
            surface_id: 0,
        }
    }

    #[test]
    fn target_plane_includes_width_at_the_tip_but_never_extends_range() {
        let origin = pose(0, 0, 0);
        let aim = pose(3, 3, 0);
        let line = |n, d| {
            SearchArea::directed(
                origin,
                n << 32,
                AreaShape::Line {
                    half_width: 2_i64 << 32,
                    stop_at_target: true,
                },
                d,
            )
            .unwrap()
        };
        let direction = Direction::between(origin.position, aim.position);
        let area = line(8_i64, direction);
        assert!(area.distance_squared(aim).is_some());
        assert!(area.distance_squared(pose(2, 4, 0)).is_some());
        assert!(area.distance_squared(pose(3, 4, 0)).is_none());
        assert!(area.distance_squared(pose(4, 4, 0)).is_none());
        assert!(line(4, direction).distance_squared(aim).is_none());
        assert!(
            line(8, Some(Direction::facing(0)))
                .distance_squared(pose(1, 0, 0))
                .is_none()
        );
    }
    #[test]
    fn square_area_includes_diagonal_boundary_and_ranks_by_square_distance() {
        let area = SearchArea::world(pose(0, 0, 0), 2_i64 << 32, AreaShape::Square).unwrap();
        assert_eq!(
            area.distance_squared(pose(2, 2, 0)),
            area.distance_squared(pose(2, 0, 0))
        );
        assert!(area.distance_squared(pose(3, 0, 0)).is_none());
    }

    #[test]
    fn cardinal_and_diagonal_facing_preserve_exact_boundaries() {
        let origin = pose(0, 0, 0);
        assert!(Direction::between(origin.position, origin.position).is_none());
        let line = SearchArea::directed(
            origin,
            3_i64 << 32,
            AreaShape::Line {
                half_width: 0,
                stop_at_target: false,
            },
            Some(Direction::facing(8192)),
        )
        .unwrap();
        assert!(line.distance_squared(pose(2, 2, 0)).is_some());
        assert!(line.distance_squared(pose(2, 1, 0)).is_none());
        assert!(line.distance_squared(pose(-1, -1, 0)).is_none());
        let cone = SearchArea::directed(
            origin,
            2_i64 << 32,
            AreaShape::Cone { cos_half_angle: 0 },
            Some(Direction::facing(0)),
        )
        .unwrap();
        assert!(cone.distance_squared(pose(0, 2, 0)).is_some());
        assert!(cone.distance_squared(pose(-1, 0, 0)).is_none());
        let sphere = SearchArea::world(origin, 2_i64 << 32, AreaShape::Sphere).unwrap();
        assert!(sphere.distance_squared(pose(0, 0, 2)).is_some());
        assert!(sphere.distance_squared(pose(1, 0, 2)).is_none());
    }

    #[test]
    fn radial_checks_bound_each_axis_before_widening() {
        let mut origin = pose(0, 0, 0);
        origin.position.x = SimFixed::from_bits(i64::MIN);
        origin.z = SimFixed::from_bits(i64::MIN);
        for shape in [AreaShape::Cylinder, AreaShape::Sphere] {
            let area = SearchArea::world(origin, i64::MAX, shape).unwrap();
            let mut edge = origin;
            edge.position.x = SimFixed::from_bits(-1);
            let on_edge = Some(i128::from(i64::MAX).pow(2));
            assert_eq!(area.distance_squared(edge), on_edge);
            edge.z = SimFixed::from_bits(i64::MAX);
            assert_eq!(
                area.distance_squared(edge),
                if shape == AreaShape::Cylinder {
                    on_edge
                } else {
                    None
                }
            );
            edge.position.x = SimFixed::from_bits(i64::MAX);
            assert_eq!(area.distance_squared(edge), None);
        }
    }

    #[test]
    fn exact_aim_is_safe_at_fixed_point_extremes() {
        let origin = Position {
            x: SimFixed::from_bits(i64::MIN),
            y: SimFixed::from_bits(i64::MIN),
        };
        let target = Position {
            x: SimFixed::from_bits(i64::MAX),
            y: SimFixed::from_bits(i64::MAX),
        };
        let direction = Direction::between(origin, target).unwrap();
        let source = SpatialPose {
            position: origin,
            z: SimFixed::from_int(0),
            layer: Layer::Ground,
            surface_id: 0,
        };
        let area = SearchArea::directed(
            source,
            3_i64 << 32,
            AreaShape::Line {
                half_width: 0,
                stop_at_target: false,
            },
            Some(direction),
        )
        .unwrap();
        let near = Position {
            x: SimFixed::from_bits(i64::MIN + (1_i64 << 32)),
            y: SimFixed::from_bits(i64::MIN + (1_i64 << 32)),
        };
        assert!(
            area.distance_squared(SpatialPose {
                position: near,
                ..source
            })
            .is_some()
        );
        assert!(
            area.distance_squared(SpatialPose {
                position: target,
                ..source
            })
            .is_none()
        );
    }

    #[test]
    fn exact_aim_excludes_a_single_raw_unit_of_lateral_offset() {
        let source = pose(0, 0, 0);
        let aim = pose(3, 1, 0);
        let direction = Direction::between(source.position, aim.position).unwrap();
        let shifted = SpatialPose {
            position: Position {
                x: aim.position.x,
                y: SimFixed::from_bits(aim.position.y.to_bits() + 1),
            },
            ..aim
        };
        for shape in [
            AreaShape::Line {
                half_width: 0,
                stop_at_target: false,
            },
            AreaShape::Cone {
                cos_half_angle: ONE as i64,
            },
        ] {
            let area = SearchArea::directed(source, 5_i64 << 32, shape, Some(direction)).unwrap();
            assert!(area.distance_squared(aim).is_some());
            assert!(area.distance_squared(shifted).is_none());
        }
    }
}
