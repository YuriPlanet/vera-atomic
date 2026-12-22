// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Exact, budgeted grid traversal and vertical contact for vector motion.
use super::*;
use engine_map::SurfaceNode;
use engine_schema::TagId;
use std::cmp::Ordering;
mod support;

type SurfaceProbe = fn(
    SpatialPose,
    SpatialPose,
    SurfaceNode,
    engine_map::TerrainCell,
    Fraction,
    Fraction,
    &mut usize,
) -> Result<Option<support::SupportHit>, support::SupportExhausted>;

/// The concrete face that stopped a vector segment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ContactSurface {
    Map(SurfaceNode),
    Entity(SlotHandle),
}

/// Exact rational times are kept for terrain and entity slabs. Curved ramp
/// contacts retain their local Q32 probe time inside the original interval.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ContactTime {
    Exact(Fraction),
    Probe(support::SupportTime),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SweepResult {
    Clear,
    Hit {
        at: ContactTime,
        pose: SpatialPose,
        target: Option<SlotHandle>,
        cell: CellCoord,
        surface: ContactSurface,
    },
    Support {
        pose: SpatialPose,
        node: SurfaceNode,
    },
    Exhausted,
}

// Every numerator and denominator is bounded by a difference of i64 values.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Fraction {
    pub(crate) n: u128,
    pub(crate) d: u128,
}
impl PartialEq for Fraction {
    fn eq(&self, other: &Self) -> bool {
        self.n * other.d == other.n * self.d
    }
}
impl Eq for Fraction {}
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum HitKind {
    Collision,
    Support,
}

#[derive(Clone, Copy)]
struct Hit {
    at: ContactTime,
    cell: CellCoord,
    target: Option<SlotHandle>,
    surface: ContactSurface,
    kind: HitKind,
    probe_pose: Option<SpatialPose>,
}

impl Hit {
    fn category(self) -> u8 {
        match self.kind {
            HitKind::Support => 1,
            HitKind::Collision => match self.surface {
                ContactSurface::Entity(_) => 0,
                ContactSurface::Map(_) => 2,
            },
        }
    }

    fn face_cmp(self, other: Self) -> Ordering {
        match (self.surface, other.surface) {
            (ContactSurface::Entity(a), ContactSurface::Entity(b)) => {
                (a.slot, a.generation).cmp(&(b.slot, b.generation))
            }
            (ContactSurface::Map(a), ContactSurface::Map(b)) => a.cmp(&b),
            (ContactSurface::Entity(_), ContactSurface::Map(_)) => Ordering::Less,
            (ContactSurface::Map(_), ContactSurface::Entity(_)) => Ordering::Greater,
        }
    }

    fn tie_cmp(self, other: Self) -> Ordering {
        (self.cell.x, self.cell.y)
            .cmp(&(other.cell.x, other.cell.y))
            .then_with(|| self.category().cmp(&other.category()))
            .then_with(|| self.face_cmp(other))
            .then_with(|| match (self.target, other.target) {
                (Some(x), Some(y)) => (x.slot, x.generation).cmp(&(y.slot, y.generation)),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                _ => Ordering::Equal,
            })
    }
}

/// Compare contact times, using `entry` for probes inside the current DDA
/// interval. Any failed exact conversion exhausts the whole sweep.
fn compare_time(old: ContactTime, new: ContactTime, entry: Fraction) -> Result<Ordering, ()> {
    match (old, new) {
        (ContactTime::Exact(a), ContactTime::Exact(b)) => Ok(a.cmp(b)),
        (ContactTime::Probe(a), ContactTime::Exact(b)) => a.cmp_fraction(b).map_err(|_| ()),
        (ContactTime::Exact(a), ContactTime::Probe(b)) => b
            .cmp_fraction(a)
            .map(|order| order.reverse())
            .map_err(|_| ()),
        (ContactTime::Probe(a), ContactTime::Probe(b)) => {
            match a.cmp_fraction(entry).map_err(|_| ())? {
                Ordering::Less => Ok(Ordering::Less),
                Ordering::Greater => {
                    if a.same_interval(b) {
                        Ok(a.local().cmp(&b.local()))
                    } else {
                        Err(())
                    }
                }
                Ordering::Equal => match b.cmp_fraction(entry).map_err(|_| ())? {
                    Ordering::Greater => Ok(Ordering::Less),
                    Ordering::Equal => Ok(Ordering::Equal),
                    Ordering::Less => Ok(Ordering::Greater),
                },
            }
        }
    }
}

fn time_cmp_exact(time: ContactTime, exact: Fraction) -> Result<Ordering, ()> {
    match time {
        ContactTime::Exact(value) => Ok(value.cmp(exact)),
        ContactTime::Probe(value) => value.cmp_fraction(exact).map_err(|_| ()),
    }
}

fn earlier(old: Hit, new: Hit, entry: Fraction) -> Result<Hit, ()> {
    let time = compare_time(old.at, new.at, entry)?;
    let order = time.then_with(|| old.tie_cmp(new));
    Ok(if order.is_gt() { new } else { old })
}

/// Directional slab test for an entity box sharing the visited cell footprint.
fn entity_contact(
    from: SpatialPose,
    to: SpatialPose,
    cell: CellCoord,
    start: Fraction,
    end: Fraction,
    bottom: i64,
    top: i64,
) -> Option<Fraction> {
    let dz = i128::from(to.z.to_bits()) - i128::from(from.z.to_bits());
    let (first, _) = axis_interval(from.z.to_bits(), dz, bottom, top, start, end)?;
    if start != Fraction::ZERO {
        return Some(first);
    }
    // A segment already inside the solid is a contact at its start. A point
    // on a face only hits when its velocity enters the strict interior;
    // leaving and sliding-along contacts are ignored.
    let x0 = from.position.x.to_bits();
    let y0 = from.position.y.to_bits();
    let z0 = from.z.to_bits();
    let low_x = i64::from(cell.x).checked_shl(32)?;
    let high_x = low_x.checked_add(1_i64 << 32)?;
    let low_y = i64::from(cell.y).checked_shl(32)?;
    let high_y = low_y.checked_add(1_i64 << 32)?;
    let in_closed = (low_x..=high_x).contains(&x0)
        && (low_y..=high_y).contains(&y0)
        && (bottom..=top).contains(&z0);
    if in_closed {
        let dx = i128::from(to.position.x.to_bits()) - i128::from(x0);
        let dy = i128::from(to.position.y.to_bits()) - i128::from(y0);
        let enters = |value: i64, low: i64, high: i64, delta: i128| {
            if value == low {
                delta > 0
            } else if value == high {
                delta < 0
            } else {
                true
            }
        };
        return if enters(x0, low_x, high_x, dx)
            && enters(y0, low_y, high_y, dy)
            && enters(z0, bottom, top, dz)
        {
            Some(Fraction::ZERO)
        } else {
            None
        };
    }
    Some(first)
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
    support_entity: Option<SlotHandle>,
}
impl Sweep<'_> {
    fn charge(&mut self) -> Result<(), ()> {
        if *self.budget == 0 {
            return Err(());
        }
        *self.budget -= 1;
        Ok(())
    }

    fn consider(&mut self, hit: Hit, entry: Fraction) -> Result<(), ()> {
        self.best = Some(match self.best {
            Some(old) => earlier(old, hit, entry)?,
            None => hit,
        });
        Ok(())
    }

    fn surface_probe(
        &mut self,
        node: SurfaceNode,
        terrain: engine_map::TerrainCell,
        start: Fraction,
        end: Fraction,
        probe: SurfaceProbe,
        kind: HitKind,
    ) -> Result<(), ()> {
        let Some(hit) =
            probe(self.from, self.to, node, terrain, start, end, self.budget).map_err(|_| ())?
        else {
            return Ok(());
        };
        self.consider(
            Hit {
                at: ContactTime::Probe(hit.at),
                cell: hit.node.cell,
                target: None,
                surface: ContactSurface::Map(hit.node),
                kind,
                probe_pose: Some(hit.pose),
            },
            start,
        )
    }

    fn entity_candidates(
        &mut self,
        node: SurfaceNode,
        terrain: engine_map::TerrainCell,
        start: Fraction,
        end: Fraction,
    ) -> Result<(), ()> {
        for entity in self
            .sim
            .actual_ground_occupants_node(node)
            .into_iter()
            .flatten()
        {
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
            if !matches || self.sim.spatial_pose_slot(entity).is_none() {
                continue;
            }
            let def = &self.sim.rules.templates()
                [self.sim.entities.templates[entity.slot as usize].0 as usize];
            let bottom = engine_math::terrain_level_z(terrain.height).to_bits();
            let top = bottom.saturating_add(def.collision_height);
            if let Some(at) = entity_contact(self.from, self.to, node.cell, start, end, bottom, top)
            {
                self.consider(
                    Hit {
                        at: ContactTime::Exact(at),
                        cell: node.cell,
                        target: Some(entity),
                        surface: ContactSurface::Entity(entity),
                        kind: HitKind::Collision,
                        probe_pose: None,
                    },
                    start,
                )?;
            }
        }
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
                    self.consider(
                        Hit {
                            at: ContactTime::Exact(at),
                            cell,
                            target: None,
                            surface: ContactSurface::Map(SurfaceNode {
                                surface: engine_map::SurfaceId(0),
                                cell,
                            }),
                            kind: HitKind::Collision,
                            probe_pose: None,
                        },
                        start,
                    )?;
                }
            }
        }
        let base = SurfaceNode {
            surface: engine_map::SurfaceId(0),
            cell,
        };
        if !self.tags.is_empty() {
            self.entity_candidates(base, ground, start, end)?;
        }
        let need_support = self.support_entity.is_some();
        let need_collision = self.terrain.is_some();
        let need_entities = !self.tags.is_empty();
        for candidate in map.additional_surface_cells_at(cell) {
            *self.budget = self.budget.checked_sub(1).ok_or(())?;
            if !self.sim.surface_enabled(candidate.node) {
                continue;
            }
            if need_support {
                self.surface_probe(
                    candidate.node,
                    candidate.terrain,
                    start,
                    end,
                    support::crossing,
                    HitKind::Support,
                )?;
            }
            if need_collision {
                if need_support {
                    self.surface_probe(
                        candidate.node,
                        candidate.terrain,
                        start,
                        end,
                        support::crossing_rising,
                        HitKind::Collision,
                    )?;
                } else {
                    self.surface_probe(
                        candidate.node,
                        candidate.terrain,
                        start,
                        end,
                        support::crossing_both,
                        HitKind::Collision,
                    )?;
                }
            }
            if need_entities {
                self.entity_candidates(candidate.node, candidate.terrain, start, end)?;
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
    context: (&[SlotHandle], Option<SlotHandle>),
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
        if let Some(best) = scan.best {
            match time_cmp_exact(best.at, entry) {
                Ok(Ordering::Less) => break,
                Ok(_) => {}
                Err(()) => return SweepResult::Exhausted,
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
        if let Some(best) = scan.best {
            match time_cmp_exact(best.at, leave) {
                Ok(Ordering::Less) => break,
                Ok(_) => {}
                Err(()) => return SweepResult::Exhausted,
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
    let Some(hit) = scan.best else {
        return SweepResult::Clear;
    };
    let pose = match hit.probe_pose {
        Some(pose) => pose,
        None => match hit.at {
            ContactTime::Exact(at) => match scan.pose(at) {
                Some(pose) => pose,
                None => return SweepResult::Exhausted,
            },
            ContactTime::Probe(_) => return SweepResult::Exhausted,
        },
    };
    match hit.kind {
        HitKind::Support => match hit.surface {
            ContactSurface::Map(node) => SweepResult::Support { pose, node },
            ContactSurface::Entity(_) => SweepResult::Exhausted,
        },
        HitKind::Collision => SweepResult::Hit {
            at: hit.at,
            pose,
            target: hit.target,
            cell: hit.cell,
            surface: hit.surface,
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
