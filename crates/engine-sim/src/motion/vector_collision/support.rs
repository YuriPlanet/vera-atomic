// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Budgeted top-surface contact inside one already-visited DDA cell.
//!
//! This module is intentionally not wired into the sweep yet. The caller owns
//! cell traversal, surface admission, arbitration and the landing transaction.
use super::{Fraction, Ordering, SimFixed, SpatialPose};
use engine_map::{SurfaceNode, TerrainCell, sample_ramp};

const ONE: i128 = 1_i128 << 32;
const END: u64 = 1_u64 << 32;

#[derive(Clone, Copy)]
pub(super) struct SupportHit {
    pub(super) at: SupportTime,
    pub(super) node: SurfaceNode,
    pub(super) pose: SpatialPose,
}

/// A local Q32 time inside the exact rational DDA interval. Keeping the
/// interval avoids discarding cells narrower than one global Q32 time unit.
#[derive(Clone, Copy)]
pub(super) struct SupportTime {
    start: Fraction,
    end: Fraction,
    local: u64,
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
struct Wide([u64; 4]);

impl Wide {
    fn from_u64(value: u64) -> Self {
        Self([value, 0, 0, 0])
    }

    fn mul(self, value: u64) -> Option<Self> {
        let mut out = [0; 4];
        let mut carry = 0_u128;
        for (dest, source) in out.iter_mut().zip(self.0) {
            let product = u128::from(source) * u128::from(value) + carry;
            *dest = product as u64;
            carry = product >> 64;
        }
        (carry == 0).then_some(Self(out))
    }

    fn add(self, other: Self) -> Option<Self> {
        let mut out = [0; 4];
        let mut carry = 0_u128;
        for (index, dest) in out.iter_mut().enumerate() {
            let sum = u128::from(self.0[index]) + u128::from(other.0[index]) + carry;
            *dest = sum as u64;
            carry = sum >> 64;
        }
        (carry == 0).then_some(Self(out))
    }

    fn cmp(self, other: Self) -> Ordering {
        self.0.iter().rev().cmp(other.0.iter().rev())
    }

    fn sub(self, other: Self) -> Self {
        let mut out = [0; 4];
        let mut borrow = false;
        for (index, dest) in out.iter_mut().enumerate() {
            let (partial, first) = self.0[index].overflowing_sub(other.0[index]);
            let (value, second) = partial.overflowing_sub(u64::from(borrow));
            *dest = value;
            borrow = first || second;
        }
        debug_assert!(!borrow);
        Self(out)
    }

    fn shifted(self, bits: u32) -> Option<Self> {
        if bits == 0 {
            return Some(self);
        }
        debug_assert!(bits < 64);
        if self.0[3] >> (64 - bits) != 0 {
            return None;
        }
        let mut out = [0; 4];
        out[0] = self.0[0] << bits;
        for (index, dest) in out.iter_mut().enumerate().skip(1) {
            *dest = (self.0[index] << bits) | (self.0[index - 1] >> (64 - bits));
        }
        Some(Self(out))
    }

    // The quotient is bounded by an absolute i64 coordinate difference.
    fn div_u64_quotient(mut self, divisor: Self) -> Option<u64> {
        if divisor == Self::default() {
            return None;
        }
        let mut quotient = 0_u64;
        for bit in (0..64).rev() {
            if let Some(shifted) = divisor.shifted(bit)
                && self.cmp(shifted) != Ordering::Less
            {
                self = self.sub(shifted);
                quotient |= 1_u64 << bit;
            }
        }
        (self.cmp(divisor) == Ordering::Less).then_some(quotient)
    }
}

impl SupportTime {
    fn ratio(self) -> Result<(Wide, Wide), SupportExhausted> {
        let convert = |value| u64::try_from(value).map_err(|_| SupportExhausted);
        let an = convert(self.start.n)?;
        let ad = convert(self.start.d)?;
        let bn = convert(self.end.n)?;
        let bd = convert(self.end.d)?;
        let a = Wide::from_u64(an)
            .mul(bd)
            .and_then(|v| v.mul(END - self.local));
        let b = Wide::from_u64(bn).mul(ad).and_then(|v| v.mul(self.local));
        let numerator = a.and_then(|a| a.add(b?)).ok_or(SupportExhausted)?;
        let denominator = Wide::from_u64(ad)
            .mul(bd)
            .and_then(|v| v.mul(END))
            .ok_or(SupportExhausted)?;
        Ok((numerator, denominator))
    }

    /// Compare to the existing collision sweep's exact rational time.
    pub(super) fn cmp_fraction(self, other: Fraction) -> Result<Ordering, SupportExhausted> {
        let (numerator, denominator) = self.ratio()?;
        let n = u64::try_from(other.n).map_err(|_| SupportExhausted)?;
        let d = u64::try_from(other.d).map_err(|_| SupportExhausted)?;
        let left = numerator.mul(d).ok_or(SupportExhausted)?;
        let right = denominator.mul(n).ok_or(SupportExhausted)?;
        Ok(left.cmp(right))
    }

    /// Candidates from the same DDA interval can be compared without division.
    pub(super) fn local(self) -> u64 {
        self.local
    }
}

/// No partial result may be committed after budget or precision exhaustion.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct SupportExhausted;

#[derive(Clone, Copy)]
struct Point {
    t: u64,
    x: i64,
    y: i64,
    z: i64,
    height: i64,
    gx: i64,
    gy: i64,
}

impl Point {
    fn distance(self) -> i128 {
        i128::from(self.z) - i128::from(self.height)
    }
}

struct Probe<'a> {
    from: SpatialPose,
    to: SpatialPose,
    node: SurfaceNode,
    terrain: TerrainCell,
    start: Fraction,
    end: Fraction,
    budget: &'a mut usize,
}

impl Probe<'_> {
    fn charge(&mut self) -> Result<(), SupportExhausted> {
        *self.budget = self.budget.checked_sub(1).ok_or(SupportExhausted)?;
        Ok(())
    }

    fn coordinates(&self, t: u64) -> Result<(i64, i64, i64), SupportExhausted> {
        let full_frame = self.start.n == 0 && self.end.n == self.end.d;
        let ratio = if full_frame {
            None
        } else {
            Some(
                SupportTime {
                    start: self.start,
                    end: self.end,
                    local: t,
                }
                .ratio()?,
            )
        };
        let axis = |a: i64, b: i64| -> Result<i64, SupportExhausted> {
            let delta = i128::from(b) - i128::from(a);
            // Match the existing sweep's truncation towards the start point.
            let factor = u64::try_from(delta.unsigned_abs()).map_err(|_| SupportExhausted)?;
            let magnitude = if let Some((numerator, denominator)) = ratio {
                numerator
                    .mul(factor)
                    .and_then(|n| n.div_u64_quotient(denominator))
                    .ok_or(SupportExhausted)?
            } else {
                (u128::from(factor) * u128::from(t) / u128::from(END)) as u64
            };
            i64::try_from(i128::from(a) + i128::from(magnitude) * delta.signum())
                .map_err(|_| SupportExhausted)
        };
        Ok((
            axis(self.from.position.x.to_bits(), self.to.position.x.to_bits())?,
            axis(self.from.position.y.to_bits(), self.to.position.y.to_bits())?,
            axis(self.from.z.to_bits(), self.to.z.to_bits())?,
        ))
    }

    fn local(&self, x: i64, y: i64) -> Result<(i64, i64), SupportExhausted> {
        let lx = i128::from(x) - i128::from(self.node.cell.x) * ONE;
        let ly = i128::from(y) - i128::from(self.node.cell.y) * ONE;
        if !(0..=ONE).contains(&lx) || !(0..=ONE).contains(&ly) {
            return Err(SupportExhausted);
        }
        Ok((lx as i64, ly as i64))
    }

    fn sample(&mut self, t: u64) -> Result<Point, SupportExhausted> {
        self.charge()?;
        let (x, y, z) = self.coordinates(t)?;
        let (lx, ly) = self.local(x, y)?;
        let sample = sample_ramp(
            self.terrain.height,
            self.terrain.ramp,
            lx,
            ly,
            engine_math::TERRAIN_LEVEL_Q32,
        )
        .ok_or(SupportExhausted)?;
        Ok(Point {
            t,
            x,
            y,
            z,
            height: sample.height,
            gx: sample.gradient_x,
            gy: sample.gradient_y,
        })
    }

    /// Ramp surfaces are bilinear or a clamped plane, so the height extrema
    /// of the containing rectangle occur at its corners. No slope geometry is
    /// copied here: all four heights come from the map's canonical sampler.
    fn bounds(&mut self, a: Point, b: Point) -> Result<(i64, i64), SupportExhausted> {
        let (ax, ay) = self.local(a.x, a.y)?;
        let (bx, by) = self.local(b.x, b.y)?;
        let mut low = i64::MAX;
        let mut high = i64::MIN;
        for x in [ax.min(bx), ax.max(bx)] {
            for y in [ay.min(by), ay.max(by)] {
                self.charge()?;
                let height = sample_ramp(
                    self.terrain.height,
                    self.terrain.ramp,
                    x,
                    y,
                    engine_math::TERRAIN_LEVEL_Q32,
                )
                .ok_or(SupportExhausted)?
                .height;
                low = low.min(height);
                high = high.max(height);
            }
        }
        Ok((low, high))
    }

    fn relative_derivative(&self, p: Point) -> i128 {
        let dx =
            i128::from(self.to.position.x.to_bits()) - i128::from(self.from.position.x.to_bits());
        let dy =
            i128::from(self.to.position.y.to_bits()) - i128::from(self.from.position.y.to_bits());
        let dz = i128::from(self.to.z.to_bits()) - i128::from(self.from.z.to_bits());
        dz * ONE - dx * i128::from(p.gx) - dy * i128::from(p.gy)
    }

    fn tangent(&mut self, a: Point, b: Point) -> Result<bool, SupportExhausted> {
        if a.distance() != 0
            || b.distance() != 0
            || self.relative_derivative(a) != 0
            || self.relative_derivative(b) != 0
        {
            return Ok(false);
        }
        let mid = self.sample(a.t + (b.t - a.t) / 2)?;
        Ok(mid.distance() == 0 && self.relative_derivative(mid) == 0)
    }

    /// Prove clearance for a parallel affine piece without visiting billions
    /// of representable times. Corner derivatives certify that the directional
    /// derivative is constant throughout the rectangle: the canonical sampler
    /// consists of clamped planes and bilinear surfaces. For clamped planes a
    /// nonzero matching derivative at every corner puts the entire convex
    /// rectangle inside the same affine piece.
    /// Constant continuous relative height cannot cross from above. Surface
    /// sampling is still used to place a real contact; isolated integer
    /// rounding oscillation on this affine path does not create an impact.
    fn parallel_clear(&mut self, a: Point, b: Point) -> Result<bool, SupportExhausted> {
        if a.distance() <= 0
            || b.distance() <= 0
            || self.relative_derivative(a) != 0
            || self.relative_derivative(b) != 0
        {
            return Ok(false);
        }
        let (ax, ay) = self.local(a.x, a.y)?;
        let (bx, by) = self.local(b.x, b.y)?;
        for x in [ax.min(bx), ax.max(bx)] {
            for y in [ay.min(by), ay.max(by)] {
                self.charge()?;
                let sample = sample_ramp(
                    self.terrain.height,
                    self.terrain.ramp,
                    x,
                    y,
                    engine_math::TERRAIN_LEVEL_Q32,
                )
                .ok_or(SupportExhausted)?;
                let p = Point {
                    gx: sample.gradient_x,
                    gy: sample.gradient_y,
                    ..a
                };
                if self.relative_derivative(p) != 0 {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    fn search(
        &mut self,
        a: Point,
        b: Point,
        above: &mut bool,
    ) -> Result<Option<Point>, SupportExhausted> {
        if (a.x, a.y, a.z) == (b.x, b.y, b.z) {
            *above = a.distance() > 0;
            return Ok(None);
        }
        if self.tangent(a, b)? {
            return Ok(None);
        }
        if self.parallel_clear(a, b)? {
            *above = true;
            return Ok(None);
        }
        let (low, high) = self.bounds(a, b)?;
        if a.z.min(b.z) > high {
            *above = true;
            return Ok(None);
        }
        if !*above && a.z.max(b.z) < low {
            return Ok(None);
        }
        if b.t - a.t <= 1 {
            let distance = b.distance();
            if *above && (distance < 0 || (distance == 0 && self.relative_derivative(b) < 0)) {
                return Ok(Some(b));
            }
            if distance > 0 {
                *above = true;
            } else if distance < 0 {
                *above = false;
            }
            // The local Q32 time grid has no representable point between two
            // adjacent ticks. Two points above therefore have no contact in
            // this model, even if the continuous bounding box overlaps.
            return Ok(None);
        }
        let midpoint = self.sample(a.t + (b.t - a.t) / 2)?;
        if let Some(hit) = self.search(a, midpoint, above)? {
            return Ok(Some(hit));
        }
        self.search(midpoint, b, above)
    }
}

/// Find the earliest downward top contact in a single DDA interval. Times are
/// Q32 fractions of this DDA interval; every probe is mapped to the original
/// exact frame segment before sampling, and its z is clamped to the map sample.
/// Cells/surfaces must be visited in deterministic DDA order.
pub(super) fn crossing(
    from: SpatialPose,
    to: SpatialPose,
    node: SurfaceNode,
    terrain: TerrainCell,
    start: Fraction,
    end: Fraction,
    budget: &mut usize,
) -> Result<Option<SupportHit>, SupportExhausted> {
    if to.z >= from.z || start.cmp(end) == Ordering::Greater {
        return Ok(None);
    }
    let mut probe = Probe {
        from,
        to,
        node,
        terrain,
        start,
        end,
        budget,
    };
    let a = probe.sample(0)?;
    let b = probe.sample(END)?;
    if probe.tangent(a, b)? {
        return Ok(None);
    }
    let mut above = a.distance() > 0;
    let hit = if a.distance() == 0 && probe.relative_derivative(a) < 0 {
        Some(a)
    } else if a.t == b.t {
        None
    } else {
        probe.search(a, b, &mut above)?
    };
    let Some(hit) = hit else { return Ok(None) };
    let mut pose = from;
    pose.position.x = SimFixed::from_bits(hit.x);
    pose.position.y = SimFixed::from_bits(hit.y);
    pose.z = SimFixed::from_bits(hit.height);
    // A corner belongs to exactly one floor-addressed cell. In particular,
    // side-cell supercover visits must never produce a lease in another cell.
    if pose.position.cell_floor() != node.cell {
        return Ok(None);
    }
    Ok(Some(SupportHit {
        at: SupportTime {
            start,
            end,
            local: hit.t,
        },
        node,
        pose,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Layer, Position};
    use engine_map::{CellCoord, SurfaceId};

    fn pose(x: i64, y: i64, z: i64) -> SpatialPose {
        SpatialPose {
            position: Position {
                x: SimFixed::from_bits(x),
                y: SimFixed::from_bits(y),
            },
            z: SimFixed::from_bits(z),
            layer: Layer::Air,
            surface_id: 0,
        }
    }

    fn terrain(ramp: u8) -> TerrainCell {
        TerrainCell {
            ramp,
            height: 0,
            edges: 15,
            land_type: 0,
            blocked: false,
        }
    }

    fn node() -> SurfaceNode {
        SurfaceNode {
            surface: SurfaceId(7),
            cell: CellCoord { x: 0, y: 0 },
        }
    }

    #[test]
    fn flat_descent_clamps_exactly_and_orders_against_fraction() {
        let from = pose(1 << 31, 1 << 31, 1 << 32);
        let to = pose(1 << 31, 1 << 31, -(1 << 32));
        let mut budget = 4096;
        let hit = crossing(
            from,
            to,
            node(),
            terrain(0),
            Fraction::ZERO,
            Fraction::ONE,
            &mut budget,
        )
        .unwrap()
        .expect("flat top crossing");
        assert_eq!(hit.pose.z.to_bits(), 0);
        assert_eq!(hit.node, node());
        assert_eq!(
            hit.at.cmp_fraction(Fraction { n: 1, d: 2 }).unwrap(),
            Ordering::Equal
        );
        assert!(budget > 0);
    }

    #[test]
    fn a_tangent_on_a_descending_ramp_does_not_exhaust_budget() {
        let level = engine_math::TERRAIN_LEVEL_Q32;
        let from = pose(0, 1 << 31, level);
        let to = pose(1 << 32, 1 << 31, 0);
        let mut budget = 12;
        assert!(
            crossing(
                from,
                to,
                node(),
                terrain(3),
                Fraction::ZERO,
                Fraction::ONE,
                &mut budget
            )
            .unwrap()
            .is_none()
        );
        assert!(budget > 0);
    }

    #[test]
    fn near_parallel_clearance_does_not_starve_the_shared_budget() {
        let level = engine_math::TERRAIN_LEVEL_Q32;
        let from = pose(1 << 29, 1 << 31, level * 7 / 8 + 1);
        let to = pose(7 << 29, 1 << 31, level / 8 + 1);
        let mut budget = 65_536;
        assert!(
            crossing(
                from,
                to,
                node(),
                terrain(3),
                Fraction::ZERO,
                Fraction::ONE,
                &mut budget
            )
            .unwrap()
            .is_none()
        );
        assert!(budget > 0);
    }

    #[test]
    fn bilinear_ramp_finds_an_interior_hit_with_both_endpoints_above() {
        let level = engine_math::TERRAIN_LEVEL_Q32;
        let from = pose(0, 0, level / 3);
        let to = pose(1_i64 << 32, 1_i64 << 32, level / 6);
        let mut budget = 65_536;
        let hit = crossing(
            from,
            to,
            node(),
            terrain(17),
            Fraction::ZERO,
            Fraction::ONE,
            &mut budget,
        )
        .unwrap()
        .expect("bilinear interior crossing");
        assert!(hit.at.local() < END / 2);
        assert_eq!(hit.pose.position.cell_floor(), node().cell);
    }

    #[test]
    fn fraction_interval_narrower_than_global_q32_still_finds_contact() {
        let from = pose(1 << 31, 1 << 31, 1_i64 << 40);
        let to = pose(1 << 31, 1 << 31, -(1_i64 << 40));
        let den = 1_u128 << 40;
        let start = Fraction {
            n: den / 2 - 1,
            d: den,
        };
        let end = Fraction {
            n: den / 2 + 1,
            d: den,
        };
        let hit = crossing(from, to, node(), terrain(0), start, end, &mut 4096)
            .unwrap()
            .expect("narrow interval crossing");
        assert_eq!(hit.pose.z.to_bits(), 0);
        assert_eq!(
            hit.at.cmp_fraction(Fraction { n: 1, d: 2 }).unwrap(),
            Ordering::Equal
        );
    }

    #[test]
    fn exact_grid_boundary_is_owned_by_its_floor_cell() {
        let from = pose(0, 1 << 31, 1 << 32);
        let to = pose(2_i64 << 32, 1 << 31, -(1 << 32));
        let half = Fraction { n: 1, d: 2 };
        assert!(
            crossing(
                from,
                to,
                node(),
                terrain(0),
                Fraction::ZERO,
                half,
                &mut 4096
            )
            .unwrap()
            .is_none()
        );
        let adjacent = SurfaceNode {
            surface: SurfaceId(7),
            cell: CellCoord { x: 1, y: 0 },
        };
        let hit = crossing(
            from,
            to,
            adjacent,
            terrain(0),
            half,
            Fraction::ONE,
            &mut 4096,
        )
        .unwrap()
        .expect("boundary is owned by the adjacent cell");
        assert_eq!(hit.pose.position.cell_floor(), adjacent.cell);
        assert_eq!(hit.at.cmp_fraction(half).unwrap(), Ordering::Equal);
    }

    #[test]
    fn negative_cell_coordinates_use_the_correct_local_corners() {
        let from = pose(-(1 << 31), -(1 << 31), 1 << 32);
        let to = pose(-(1 << 31), -(1 << 31), -(1 << 32));
        let negative = SurfaceNode {
            surface: SurfaceId(7),
            cell: CellCoord { x: -1, y: -1 },
        };
        let hit = crossing(
            from,
            to,
            negative,
            terrain(0),
            Fraction::ZERO,
            Fraction::ONE,
            &mut 4096,
        )
        .unwrap()
        .expect("negative cell contact");
        assert_eq!(hit.pose.position.cell_floor(), negative.cell);
        assert_eq!(hit.pose.z.to_bits(), 0);
    }

    #[test]
    fn support_time_order_works_near_maximum_input_range() {
        let d = u128::from(u64::MAX);
        let start = Fraction { n: d - 3, d };
        let end = Fraction { n: d - 1, d };
        let midpoint = SupportTime {
            start,
            end,
            local: END / 2,
        };
        assert_eq!(
            midpoint.cmp_fraction(Fraction { n: d - 2, d }).unwrap(),
            Ordering::Equal
        );
        assert_eq!(midpoint.cmp_fraction(start).unwrap(), Ordering::Greater);
        assert_eq!(midpoint.cmp_fraction(end).unwrap(), Ordering::Less);
    }

    #[test]
    fn blocked_budget_never_returns_a_partial_contact() {
        let result = crossing(
            pose(0, 0, 1 << 32),
            pose(0, 0, -(1 << 32)),
            node(),
            terrain(0),
            Fraction::ZERO,
            Fraction::ONE,
            &mut 0,
        );
        assert!(matches!(result, Err(SupportExhausted)));
    }

    #[test]
    fn adjacent_positive_samples_finish_even_when_rectangle_bounds_overlap() {
        let level = engine_math::TERRAIN_LEVEL_Q32;
        let mut budget = 100;
        let mut probe = Probe {
            from: pose(0, 1 << 31, level),
            to: pose(1 << 32, 1 << 31, 0),
            node: node(),
            terrain: terrain(3),
            start: Fraction::ZERO,
            end: Fraction::ONE,
            budget: &mut budget,
        };
        let a = probe.sample(2).unwrap();
        let b = probe.sample(3).unwrap();
        let (_, upper) = probe.bounds(a, b).unwrap();
        assert!(a.distance() > 0 && b.distance() > 0);
        assert!(a.z.min(b.z) <= upper);
        let mut above = true;
        assert!(probe.search(a, b, &mut above).unwrap().is_none());
        assert!(above);
    }
}
