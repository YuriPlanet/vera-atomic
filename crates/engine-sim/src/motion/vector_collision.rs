// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Exact, budgeted grid traversal and vertical contact for vector motion.
use super::*;
use engine_schema::TagId;
use std::cmp::Ordering;
mod support;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SweepResult {
    Clear,
    Hit {
        pose: SpatialPose,
        target: Option<SlotHandle>,
        cell: CellCoord,
    },
    Support {
        pose: SpatialPose,
        node: engine_map::SurfaceNode,
    },
    Exhausted,
}

// Every numerator and denominator is bounded by a difference of i64 values.
#[derive(Clone, Copy)]
struct Fraction {
    n: u128,
    d: u128,
}
impl Fraction {
    const ZERO: Self = Self { n: 0, d: 1 };
    const ONE: Self = Self { n: 1, d: 1 };
    fn cmp(self, other: Self) -> Ordering {
        (self.n * other.d).cmp(&(other.n * self.d))
    }
    fn min(self, other: Self) -> Self {
        if self.cmp(other).is_gt() { other } else { self }
    }
    fn max(self, other: Self) -> Self {
        if self.cmp(other).is_lt() { other } else { self }
    }
}

// Intersect [start,end] with an axis in the inclusive interval [low, high].
fn axis_interval(
    z: i64,
    dz: i128,
    low: i64,
    high: i64,
    start: Fraction,
    end: Fraction,
) -> Option<(Fraction, Fraction)> {
    let z = i128::from(z);
    let (low, high) = (i128::from(low), i128::from(high));
    if dz == 0 {
        return (low <= z && z <= high).then_some((start, end));
    }
    let (enter, leave, den) = if dz > 0 {
        (low - z, high - z, dz as u128)
    } else {
        (z - high, z - low, (-dz) as u128)
    };
    if leave < 0 || enter > den as i128 {
        return None;
    }
    let enter = Fraction {
        n: enter.max(0) as u128,
        d: den,
    };
    let leave = Fraction {
        n: leave.min(den as i128) as u128,
        d: den,
    };
    let first = start.max(enter);
    let last = end.min(leave);
    (first.cmp(last) != Ordering::Greater).then_some((first, last))
}
fn vertical_interval(
    z: i64,
    dz: i128,
    low: i64,
    high: i64,
    start: Fraction,
    end: Fraction,
) -> Option<Fraction> {
    axis_interval(z, dz, low, high, start, end).map(|(first, _)| first)
}

#[derive(Clone, Copy)]
struct Hit {
    at: Fraction,
    cell: CellCoord,
    target: Option<SlotHandle>,
}
fn earlier(a: Hit, b: Hit) -> Hit {
    let order =
        a.at.cmp(b.at)
            .then_with(|| (a.cell.x, a.cell.y).cmp(&(b.cell.x, b.cell.y)))
            .then_with(|| match (a.target, b.target) {
                (Some(x), Some(y)) => (x.slot, x.generation).cmp(&(y.slot, y.generation)),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                _ => Ordering::Equal,
            });
    if order.is_gt() { b } else { a }
}

struct Sweep<'a> {
    sim: &'a Sim,
    from: SpatialPose,
    to: SpatialPose,
    tags: &'a [TagId],
    terrain: Option<(u16, Option<SimFixed>)>,
    previous_level: Option<i16>,
    ignored: &'a [SlotHandle],
    budget: &'a mut usize,
    best: Option<Hit>,
    support_entity: Option<(SlotHandle, bool)>,
    best_support: Option<support::SupportHit>,
}
impl Sweep<'_> {
    fn charge(&mut self) -> Result<(), ()> {
        if *self.budget == 0 {
            return Err(());
        }
        *self.budget -= 1;
        Ok(())
    }
    fn candidate(&mut self, cell: CellCoord, start: Fraction, end: Fraction) -> Result<(), ()> {
        self.charge()?;
        let Some(map) = self.sim.map.as_ref() else {
            return Err(());
        };
        let Some(ground) = map.cell(cell) else {
            return Ok(());
        };
        if let Some((entity, requires_lease)) = self.support_entity {
            for candidate in map.additional_surface_cells_at(cell) {
                *self.budget = self.budget.checked_sub(1).ok_or(())?;
                if !self.sim.surface_enabled(candidate.node) {
                    continue;
                }
                if requires_lease
                    && self
                        .sim
                        .landing_on_node(entity, candidate.node, None)
                        .is_none()
                {
                    continue;
                }
                let Some(hit) = support::crossing(
                    self.from,
                    self.to,
                    candidate.node,
                    candidate.terrain,
                    start,
                    end,
                    self.budget,
                )
                .map_err(|_| ())?
                else {
                    continue;
                };
                if requires_lease
                    && self
                        .sim
                        .landing_on_node(entity, candidate.node, Some(hit.pose.z))
                        .is_none()
                {
                    continue;
                }
                let replace = match self.best_support {
                    None => true,
                    Some(old) => match old.at.cmp_fraction(start).map_err(|_| ())? {
                        Ordering::Less => false,
                        Ordering::Equal => {
                            hit.at.cmp_fraction(start).map_err(|_| ())? == Ordering::Equal
                                && hit.node < old.node
                        }
                        Ordering::Greater => {
                            (hit.at.local(), hit.node) < (old.at.local(), old.node)
                        }
                    },
                };
                if replace {
                    self.best_support = Some(hit);
                }
            }
        }
        let dz = i128::from(self.to.z.to_bits()) - i128::from(self.from.z.to_bits());
        if let Some((step, origin)) = self.terrain {
            let floor = engine_math::terrain_level_z(ground.height).to_bits();
            // Exact surface contact is the default. Cliff mode tolerates shallow ridges,
            // but never tunnels deeper than the configured step through a plateau.
            let cliff = step > 0
                && self.previous_level.is_some_and(|last| {
                    i32::from(ground.height) - i32::from(last) >= i32::from(step)
                })
                && origin.is_none_or(|z| floor > z.to_bits());
            let height = if cliff {
                floor
            } else {
                floor - i64::from(step) * engine_math::TERRAIN_LEVEL_Q32
            };
            if let Some(at) =
                vertical_interval(self.from.z.to_bits(), dz, i64::MIN, height, start, end)
            {
                let z = self.from.z.to_bits();
                // Tangential or upward motion from a surface is not a new
                // impact; a rising cliff whose top is above the path still is.
                let touching_from_below = if dz == 0 {
                    z == height
                } else if dz > 0 && z <= height {
                    at.cmp(Fraction {
                        n: (i128::from(height) - i128::from(z)) as u128,
                        d: dz as u128,
                    }) != Ordering::Less
                } else {
                    false
                };
                if !touching_from_below {
                    let hit = Hit {
                        at,
                        cell,
                        target: None,
                    };
                    self.best = Some(self.best.map_or(hit, |old| earlier(old, hit)));
                }
            }
        }
        if !self.tags.is_empty() {
            for entity in self.sim.actual_ground_occupants(cell).into_iter().flatten() {
                self.charge()?;
                if self.ignored.contains(&entity) {
                    continue;
                }
                let mut matches = false;
                for index in 0..self.tags.len() {
                    self.charge()?;
                    if self
                        .sim
                        .has_tag_slot(SlotTarget::Entity(entity), self.tags[index])
                    {
                        matches = true;
                        break;
                    }
                }
                if matches && self.sim.spatial_pose_slot(entity).is_some() {
                    let def = &self.sim.rules.templates()
                        [self.sim.entities.templates[entity.slot as usize].0 as usize];
                    // Each occupied footprint cell has its own terrain height.
                    let bottom = engine_math::terrain_level_z(ground.height).to_bits();
                    let top = bottom.saturating_add(def.collision_height);
                    if let Some(at) =
                        vertical_interval(self.from.z.to_bits(), dz, bottom, top, start, end)
                    {
                        let hit = Hit {
                            at,
                            cell,
                            target: Some(entity),
                        };
                        self.best = Some(self.best.map_or(hit, |old| earlier(old, hit)));
                    }
                }
            }
        }
        Ok(())
    }
    fn pose(&self, t: Fraction) -> Option<SpatialPose> {
        let axis = |a: i64, b: i64| -> Option<i64> {
            let delta = i128::from(b) - i128::from(a);
            let magnitude = delta.unsigned_abs().checked_mul(t.n)? / t.d;
            let step = i128::try_from(magnitude).ok()? * delta.signum();
            i64::try_from(i128::from(a).checked_add(step)?).ok()
        };
        Some(SpatialPose {
            position: Position {
                x: SimFixed::from_bits(axis(
                    self.from.position.x.to_bits(),
                    self.to.position.x.to_bits(),
                )?),
                y: SimFixed::from_bits(axis(
                    self.from.position.y.to_bits(),
                    self.to.position.y.to_bits(),
                )?),
            },
            z: SimFixed::from_bits(axis(self.from.z.to_bits(), self.to.z.to_bits())?),
            ..self.from
        })
    }
}

/// The whole step is discarded if the work budget or exact arithmetic is exhausted.
#[cfg(test)]
pub(crate) fn sweep(
    sim: &Sim,
    from: SpatialPose,
    to: SpatialPose,
    blocked_tags: &[TagId],
    blocked_by_terrain: bool,
    ignored: &[SlotHandle],
    budget: &mut usize,
) -> SweepResult {
    sweep_with_support(
        sim,
        from,
        to,
        blocked_tags,
        blocked_by_terrain.then_some((0, None)),
        (ignored, None),
        budget,
    )
}

pub(crate) fn sweep_with_support(
    sim: &Sim,
    from: SpatialPose,
    to: SpatialPose,
    blocked_tags: &[TagId],
    terrain: Option<(u16, Option<SimFixed>)>,
    context: (&[SlotHandle], Option<(SlotHandle, bool)>),
    budget: &mut usize,
) -> SweepResult {
    let (ignored, support_entity) = context;
    if blocked_tags.is_empty() && terrain.is_none() && support_entity.is_none() {
        return SweepResult::Clear;
    }
    let mut scan = Sweep {
        sim,
        from,
        to,
        tags: blocked_tags,
        terrain,
        previous_level: None,
        ignored,
        budget,
        best: None,
        support_entity,
        best_support: None,
    };
    let dx = i128::from(to.position.x.to_bits()) - i128::from(from.position.x.to_bits());
    let dy = i128::from(to.position.y.to_bits()) - i128::from(from.position.y.to_bits());
    let Some(map) = sim.map.as_ref() else {
        return SweepResult::Exhausted;
    };
    let Some(bounds) = map.bounds() else {
        return SweepResult::Clear;
    };
    let min = bounds.min();
    let max_x = i64::from(min.x) + bounds.width() as i64 - 1;
    let max_y = i64::from(min.y) + bounds.height() as i64 - 1;
    let raw = |v: i64| -> i64 {
        (i128::from(v) << 32).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
    };
    let Some((first, last)) = axis_interval(
        from.position.x.to_bits(),
        dx,
        raw(i64::from(min.x)),
        raw(max_x + 1),
        Fraction::ZERO,
        Fraction::ONE,
    )
    .and_then(|(a, b)| {
        axis_interval(
            from.position.y.to_bits(),
            dy,
            raw(i64::from(min.y)),
            raw(max_y + 1),
            a,
            b,
        )
    }) else {
        return SweepResult::Clear;
    };
    let (Some(first_pose), Some(last_pose)) = (scan.pose(first), scan.pose(last)) else {
        return SweepResult::Exhausted;
    };
    let clamp_cell = |p: Position| {
        let c = p.cell_floor();
        CellCoord {
            x: i64::from(c.x).clamp(i64::from(min.x), max_x) as i32,
            y: i64::from(c.y).clamp(i64::from(min.y), max_y) as i32,
        }
    };
    let mut cell = clamp_cell(first_pose.position);
    let end_cell = clamp_cell(last_pose.position);
    let mut entry = first;
    loop {
        if scan.best.is_some_and(|hit| entry.cmp(hit.at).is_gt()) {
            break;
        }
        if let Some(hit) = scan.best_support {
            match hit.at.cmp_fraction(entry) {
                Ok(Ordering::Less) => break,
                Ok(_) => {}
                Err(_) => return SweepResult::Exhausted,
            }
        }
        let crossing = |axis: i128, origin: i64, coord: i32, pending: bool| -> Fraction {
            if !pending {
                return Fraction::ONE;
            }
            let edge = if axis > 0 {
                (i128::from(coord) + 1) << 32
            } else {
                i128::from(coord) << 32
            };
            Fraction {
                n: (edge - i128::from(origin)).unsigned_abs(),
                d: axis.unsigned_abs(),
            }
        };
        let tx = crossing(dx, from.position.x.to_bits(), cell.x, cell.x != end_cell.x);
        let ty = crossing(dy, from.position.y.to_bits(), cell.y, cell.y != end_cell.y);
        let leave = tx.min(ty).min(last);
        if scan.candidate(cell, entry, leave).is_err() {
            return SweepResult::Exhausted;
        }
        if scan.best.is_some_and(|hit| hit.at.cmp(leave).is_lt()) {
            break;
        }
        if let Some(hit) = scan.best_support {
            match hit.at.cmp_fraction(leave) {
                Ok(Ordering::Less) => break,
                Ok(_) => {}
                Err(_) => return SweepResult::Exhausted,
            }
        }
        if cell == end_cell {
            break;
        }
        let x_cross = cell.x != end_cell.x && tx.cmp(leave) == Ordering::Equal;
        let y_cross = cell.y != end_cell.y && ty.cmp(leave) == Ordering::Equal;
        if !x_cross && !y_cross {
            break;
        }
        let nx = if x_cross {
            cell.x.checked_add(dx.signum() as i32)
        } else {
            Some(cell.x)
        };
        let ny = if y_cross {
            cell.y.checked_add(dy.signum() as i32)
        } else {
            Some(cell.y)
        };
        let (Some(nx), Some(ny)) = (nx, ny) else {
            return SweepResult::Exhausted;
        };
        if x_cross && y_cross {
            let mut side = [
                CellCoord { x: nx, y: cell.y },
                CellCoord { x: cell.x, y: ny },
            ];
            side.sort_unstable_by_key(|c| (c.x, c.y));
            for c in side {
                if scan.candidate(c, leave, leave).is_err() {
                    return SweepResult::Exhausted;
                }
            }
        }
        if matches!(scan.terrain, Some((1.., _))) {
            scan.previous_level = map.cell(cell).map(|cell| cell.height);
        }
        cell = CellCoord { x: nx, y: ny };
        entry = leave;
    }
    if let Some(support) = scan.best_support {
        let before_collision = match scan.best {
            None => true,
            Some(hit) => match support.at.cmp_fraction(hit.at) {
                Ok(order) => {
                    order == Ordering::Less || (order == Ordering::Equal && hit.target.is_none())
                }
                Err(_) => return SweepResult::Exhausted,
            },
        };
        if before_collision {
            return SweepResult::Support {
                pose: support.pose,
                node: support.node,
            };
        }
    }
    match scan.best {
        None => SweepResult::Clear,
        Some(hit) => match scan.pose(hit.at) {
            Some(pose) => SweepResult::Hit {
                pose,
                target: hit.target,
                cell: hit.cell,
            },
            None => SweepResult::Exhausted,
        },
    }
}

/// A top-surface descent is distinct from striking a vertical terrain face.
pub(crate) fn landed_on_terrain(
    sim: &Sim,
    from: SpatialPose,
    hit: SpatialPose,
    cell: CellCoord,
    target: Option<SlotHandle>,
) -> bool {
    if target.is_some() || hit.z.to_bits() >= from.z.to_bits() {
        return false;
    }
    let Some(terrain) = sim.map.as_ref().and_then(|map| map.cell(cell)) else {
        return false;
    };
    let ground = engine_math::terrain_level_z(terrain.height).to_bits();
    from.z.to_bits() > ground && hit.z.to_bits() <= ground.saturating_add(1)
}

#[cfg(test)]
mod tests;
