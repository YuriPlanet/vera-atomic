// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Derived, immutable coarse threat samples for a single movement snapshot.
//!
//! Sources affect every 4x4 region intersecting their cell-aligned Chebyshev
//! square. A range of zero affects the source region. Different houses in the
//! same alliance are friendly. Each source contributes once to each region.

use engine_map::{CellBounds, CellCoord};

use crate::{HouseId, MAX_ENTITIES, MAX_PLAYERS};

const REGION_CELLS: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ThreatSource {
    pub house: HouseId,
    pub cell: CellCoord,
    pub strength: u32,
    pub range: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ThreatError {
    HouseCount,
    InvalidHouse,
    OutsideMap,
    SourceLimit,
    ArithmeticOverflow,
}

/// Read-only view, derived from a frozen set of source positions and alliances.
pub struct ThreatSnapshot {
    bounds: CellBounds,
    width: usize,
    height: usize,
    house_groups: Vec<usize>,
    groups: Vec<Vec<i64>>,
    total: Vec<u64>,
}

impl ThreatSnapshot {
    /// Disabled when every requested coefficient is zero, without consuming
    /// sources or allocating. `alliances` is indexed by HouseId.
    pub fn prepare(
        bounds: CellBounds,
        alliances: &[u32],
        coefficients: &[u32],
        sources: impl IntoIterator<Item = ThreatSource>,
    ) -> Result<Option<Self>, ThreatError> {
        if !coefficients.iter().any(|&value| value != 0) {
            return Ok(None);
        }
        if alliances.is_empty() || alliances.len() > MAX_PLAYERS as usize {
            return Err(ThreatError::HouseCount);
        }
        let width = bounds.width().div_ceil(REGION_CELLS);
        let height = bounds.height().div_ceil(REGION_CELLS);
        let stride = width + 1;
        let len = stride * (height + 1);
        let mut group_ids = Vec::new();
        let mut house_groups = Vec::with_capacity(alliances.len());
        for &id in alliances {
            let group = match group_ids.iter().position(|&existing| existing == id) {
                Some(group) => group,
                None => {
                    group_ids.push(id);
                    group_ids.len() - 1
                }
            };
            house_groups.push(group);
        }
        let mut groups = vec![vec![0_i64; len]; group_ids.len()];
        for (count, source) in sources.into_iter().enumerate() {
            if count >= MAX_ENTITIES {
                return Err(ThreatError::SourceLimit);
            }
            let group = *house_groups
                .get(source.house.0 as usize)
                .ok_or(ThreatError::InvalidHouse)?;
            if bounds.index(source.cell).is_none() {
                return Err(ThreatError::OutsideMap);
            }
            if source.strength == 0 {
                continue;
            }
            let x = i64::from(source.cell.x) - i64::from(bounds.min().x);
            let y = i64::from(source.cell.y) - i64::from(bounds.min().y);
            let range = i64::from(source.range);
            let x0 = (x - range).max(0) as usize / REGION_CELLS;
            let y0 = (y - range).max(0) as usize / REGION_CELLS;
            let x1 = (x + range).min(bounds.width() as i64 - 1) as usize / REGION_CELLS + 1;
            let y1 = (y + range).min(bounds.height() as i64 - 1) as usize / REGION_CELLS + 1;
            let value = i64::from(source.strength);
            for (index, delta) in [
                (y0 * stride + x0, value),
                (y0 * stride + x1, -value),
                (y1 * stride + x0, -value),
                (y1 * stride + x1, value),
            ] {
                groups[group][index] = groups[group][index]
                    .checked_add(delta)
                    .ok_or(ThreatError::ArithmeticOverflow)?;
            }
        }
        let mut total = vec![0_u64; width * height];
        for group in &mut groups {
            for y in 0..height {
                let mut row = 0_i64;
                for x in 0..width {
                    let index = y * stride + x;
                    row = row
                        .checked_add(group[index])
                        .ok_or(ThreatError::ArithmeticOverflow)?;
                    let above = if y == 0 { 0 } else { group[index - stride] };
                    let value = row
                        .checked_add(above)
                        .ok_or(ThreatError::ArithmeticOverflow)?;
                    group[index] = value;
                    total[y * width + x] = total[y * width + x]
                        .checked_add(
                            u64::try_from(value).map_err(|_| ThreatError::ArithmeticOverflow)?,
                        )
                        .ok_or(ThreatError::ArithmeticOverflow)?;
                }
            }
        }
        Ok(Some(Self {
            bounds,
            width,
            height,
            house_groups,
            groups,
            total,
        }))
    }

    /// Sample hostile threat multiplied by the mover's coefficient.
    pub fn weighted(
        &self,
        house: HouseId,
        cell: CellCoord,
        coefficient: u32,
    ) -> Result<u64, ThreatError> {
        let group = *self
            .house_groups
            .get(house.0 as usize)
            .ok_or(ThreatError::InvalidHouse)?;
        if self.bounds.index(cell).is_none() {
            return Err(ThreatError::OutsideMap);
        }
        let x = (i64::from(cell.x) - i64::from(self.bounds.min().x)) as usize / REGION_CELLS;
        let y = (i64::from(cell.y) - i64::from(self.bounds.min().y)) as usize / REGION_CELLS;
        debug_assert!(x < self.width && y < self.height);
        let friendly = u64::try_from(self.groups[group][y * (self.width + 1) + x])
            .map_err(|_| ThreatError::ArithmeticOverflow)?;
        self.total[y * self.width + x]
            .checked_sub(friendly)
            .and_then(|v| v.checked_mul(u64::from(coefficient)))
            .ok_or(ThreatError::ArithmeticOverflow)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::{StaticMap, TerrainCell};

    fn bounds() -> CellBounds {
        let terrain = TerrainCell {
            ramp: 0,
            height: 0,
            blocked: false,
            edges: 0,
            land_type: 0,
        };
        StaticMap::from_cells(vec![
            (CellCoord { x: -3, y: -3 }, terrain),
            (CellCoord { x: 5, y: 5 }, terrain),
        ])
        .unwrap()
        .bounds()
        .unwrap()
    }

    #[test]
    fn disabled_does_not_consume_sources() {
        let sources =
            std::iter::from_fn(|| -> Option<ThreatSource> { panic!("disabled consumed sources") });
        assert!(
            ThreatSnapshot::prepare(bounds(), &[], &[0, 0], sources)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn regions_clip_sum_and_exclude_allies() {
        let source = |house, x, y, strength, range| ThreatSource {
            house: HouseId(house),
            cell: CellCoord { x, y },
            strength,
            range,
        };
        let snapshot = ThreatSnapshot::prepare(
            bounds(),
            &[4, 9, 4],
            &[1],
            [
                source(0, -3, -3, 100, 8),
                source(1, 0, 0, 7, 2),
                source(1, 5, 5, 11, 0),
                source(2, 0, 0, 5, 8),
            ],
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            snapshot.weighted(HouseId(0), CellCoord { x: -3, y: -3 }, 2),
            Ok(14)
        );
        assert_eq!(
            snapshot.weighted(HouseId(0), CellCoord { x: 5, y: 5 }, 2),
            Ok(22)
        );
        assert_eq!(
            snapshot.weighted(HouseId(1), CellCoord { x: 5, y: 5 }, 1),
            Ok(105)
        );
        assert_eq!(
            snapshot.weighted(HouseId(0), CellCoord { x: 6, y: 5 }, 1),
            Err(ThreatError::OutsideMap)
        );
        assert_eq!(
            snapshot.weighted(HouseId(3), CellCoord { x: 0, y: 0 }, 1),
            Err(ThreatError::InvalidHouse)
        );
    }

    #[test]
    fn validates_limits_and_reports_weight_overflow() {
        let source = ThreatSource {
            house: HouseId(1),
            cell: CellCoord { x: 0, y: 0 },
            strength: u32::MAX,
            range: 0,
        };
        assert!(matches!(
            ThreatSnapshot::prepare(bounds(), &[0], &[1], [source]),
            Err(ThreatError::InvalidHouse)
        ));
        assert!(matches!(
            ThreatSnapshot::prepare(
                bounds(),
                &[0, 1],
                &[1],
                std::iter::repeat_n(source, MAX_ENTITIES + 1)
            ),
            Err(ThreatError::SourceLimit)
        ));
        let snapshot = ThreatSnapshot::prepare(bounds(), &[0, 1], &[1], [source, source])
            .unwrap()
            .unwrap();
        assert_eq!(
            snapshot.weighted(HouseId(0), source.cell, u32::MAX),
            Err(ThreatError::ArithmeticOverflow)
        );
    }

    #[test]
    fn compiled_ini_drives_weighted_samples() {
        let compiled = engine_schema::compile_ini("threat", "[Entity:Mover]\nThreatAvoidanceCoefficient=3\n[Entity:Tower]\nThreat.Strength=7\nThreat.Range=0\n").unwrap();
        let mover =
            &compiled.rules.templates()[compiled.symbols.template("Mover").unwrap().0 as usize];
        let tower =
            &compiled.rules.templates()[compiled.symbols.template("Tower").unwrap().0 as usize];
        let cell = CellCoord { x: 0, y: 0 };
        let source = ThreatSource {
            house: HouseId(1),
            cell,
            strength: tower.threat_strength,
            range: tower.threat_range,
        };
        let snapshot = ThreatSnapshot::prepare(
            bounds(),
            &[0, 1],
            &[mover.threat_avoidance_coefficient],
            [source],
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            snapshot.weighted(HouseId(0), cell, mover.threat_avoidance_coefficient),
            Ok(21)
        );
        assert_eq!(
            snapshot.weighted(HouseId(1), cell, mover.threat_avoidance_coefficient),
            Ok(0)
        );
    }

    #[test]
    fn max_houses_and_sources_are_bounded_and_deterministic() {
        let alliances: Vec<_> = (0..MAX_PLAYERS).collect();
        let terrain = TerrainCell {
            ramp: 0,
            height: 0,
            blocked: false,
            edges: 0,
            land_type: 0,
        };
        let max_bounds = StaticMap::from_cells(vec![
            (CellCoord { x: -3, y: -3 }, terrain),
            (CellCoord { x: 508, y: 508 }, terrain),
        ])
        .unwrap()
        .bounds()
        .unwrap();
        let source = |index: usize| ThreatSource {
            house: HouseId((index % 32) as u32),
            cell: CellCoord { x: 0, y: 0 },
            strength: 1,
            range: u16::MAX,
        };
        let first =
            ThreatSnapshot::prepare(max_bounds, &alliances, &[1], (0..MAX_ENTITIES).map(source))
                .unwrap()
                .unwrap();
        let second = ThreatSnapshot::prepare(
            max_bounds,
            &alliances,
            &[1],
            (0..MAX_ENTITIES).rev().map(source),
        )
        .unwrap()
        .unwrap();
        for house in 0..MAX_PLAYERS {
            assert_eq!(
                first.weighted(HouseId(house), CellCoord { x: 508, y: 508 }, 1),
                Ok(19_375)
            );
            assert_eq!(
                first.weighted(HouseId(house), CellCoord { x: 508, y: 508 }, 1),
                second.weighted(HouseId(house), CellCoord { x: 508, y: 508 }, 1)
            );
        }
    }
}
