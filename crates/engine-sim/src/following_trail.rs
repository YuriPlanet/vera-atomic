// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Request-local samples of preceding actors' future cell transitions.
//!
//! Callers supply the eligible actors and their existing waypoints. This type
//! never reads or modifies world occupancy, and is independent per request.
use crate::{Position, movement::straight};
use engine_map::CellCoord;

/// Sampling could not produce a complete, bounded prefix.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrailError {
    Budget,
    InvalidGeometry,
}

/// Private-to-the-request buffer, mutable only while collecting snapshots.
pub struct TrailBuilder {
    edges: Vec<(u16, CellCoord, CellCoord)>,
    max_hops: u16,
    multiplier: u32,
}

/// Immutable request-local set of sampled directed edges for repeated search lookups.
pub struct TrailCache {
    edges: Vec<(u16, CellCoord, CellCoord)>,
    multiplier: u32,
}

impl TrailBuilder {
    /// Zero disables sampling and returns without allocating a buffer.
    pub fn new(multiplier: u32, max_hops: u16) -> Option<Self> {
        (multiplier != 0).then(|| Self {
            edges: Vec::new(),
            max_hops,
            multiplier,
        })
    }

    /// Collect at most `max_hops` crossed cells from a single actor's path.
    /// Every waypoint visit and crossing consumes one work unit. On failure,
    /// discard this actor's partial samples; the consumed budget stays spent.
    pub fn add_path(
        &mut self,
        from: Position,
        waypoints: impl IntoIterator<Item = CellCoord>,
        remaining: &mut usize,
    ) -> Result<(), TrailError> {
        self.add_path_on_surface(0, from, waypoints, remaining)
    }

    /// Sample a single surface; the caller stops the input at any surface link.
    pub fn add_path_on_surface(
        &mut self,
        surface: u16,
        from: Position,
        waypoints: impl IntoIterator<Item = CellCoord>,
        remaining: &mut usize,
    ) -> Result<(), TrailError> {
        if self.max_hops == 0 {
            return Ok(());
        }
        let original_len = self.edges.len();
        let mut from = from;
        let mut hops = usize::from(self.max_hops);
        for waypoint in waypoints {
            if hops == 0 {
                break;
            }
            let Some(after_waypoint) = remaining.checked_sub(1) else {
                self.edges.truncate(original_len);
                return Err(TrailError::Budget);
            };
            *remaining = after_waypoint;
            let target = straight::center(waypoint);
            let limit = hops.min(*remaining);
            let mut trace_budget = limit;
            let completed = straight::trace(from, target, &mut trace_budget, |from, to| {
                self.edges.push((surface, from, to));
                true
            });
            let spent = limit - trace_budget;
            *remaining -= spent;
            hops -= spent;
            if !completed {
                if hops == 0 {
                    break;
                }
                self.edges.truncate(original_len);
                return Err(if *remaining == 0 {
                    TrailError::Budget
                } else {
                    TrailError::InvalidGeometry
                });
            }
            from = target;
            if hops == 0 {
                break;
            }
        }
        Ok(())
    }

    /// Sorting once makes lookup deterministic; overlapping paths apply once.
    pub fn finish(mut self) -> TrailCache {
        self.edges.sort_unstable();
        self.edges.dedup();
        TrailCache {
            edges: self.edges,
            multiplier: self.multiplier,
        }
    }
}

impl TrailCache {
    /// Return the configured edge-cost multiplier only for a sampled directed edge.
    pub fn multiplier_for(&self, from: CellCoord, to: CellCoord) -> Option<u32> {
        self.multiplier_on_surface(0, from, to)
    }

    /// Look up one directed transition without conflating overlapping surfaces.
    pub fn multiplier_on_surface(
        &self,
        surface: u16,
        from: CellCoord,
        to: CellCoord,
    ) -> Option<u32> {
        self.edges
            .binary_search(&(surface, from, to))
            .ok()
            .map(|_| self.multiplier)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_schema::compile_ini;

    fn cell(x: i32, y: i32) -> CellCoord {
        CellCoord { x, y }
    }
    fn pos(x: i32, y: i32) -> Position {
        straight::center(cell(x, y))
    }

    #[test]
    fn ini_multiplier_samples_exact_directed_crossings_without_stacking() {
        let ini = "[Pathfinding]\nFollowingTrailMultiplier=4\nJamLookaheadHops=2\n";
        let rules = compile_ini("trail", ini).unwrap().rules;
        let mut builder = TrailBuilder::new(
            rules.pathfinding.following_trail_multiplier,
            rules.pathfinding.jam_lookahead_hops,
        )
        .unwrap();
        let mut budget = 30;
        for _ in 0..2 {
            builder
                .add_path(pos(0, 0), [cell(3, 1)], &mut budget)
                .unwrap();
        }
        let cache = builder.finish();
        assert_eq!(cache.multiplier_for(cell(0, 0), cell(1, 0)), Some(4));
        assert_eq!(cache.multiplier_for(cell(1, 0), cell(2, 1)), Some(4));
        assert_eq!(cache.multiplier_for(cell(2, 1), cell(3, 1)), None);
        assert_eq!(cache.multiplier_for(cell(1, 0), cell(0, 0)), None);
        assert_eq!(budget, 24); // waypoint and two crossings for each actor
    }

    #[test]
    fn waypoint_segments_negative_coordinates_and_bounded_failure() {
        let mut builder = TrailBuilder::new(1, 8).unwrap();
        let mut budget = 30;
        builder
            .add_path(pos(-1, -1), [cell(-2, -2), cell(-2, 0)], &mut budget)
            .unwrap();
        let saved = budget;
        assert_eq!(
            builder.add_path(pos(5, 5), [cell(8, 5)], &mut 2),
            Err(TrailError::Budget)
        );
        let cache = builder.finish();
        assert_eq!(cache.multiplier_for(cell(-1, -1), cell(-2, -2)), Some(1));
        assert_eq!(cache.multiplier_for(cell(-2, -2), cell(-2, -1)), Some(1));
        assert_eq!(cache.multiplier_for(cell(-2, -1), cell(-2, 0)), Some(1));
        assert_eq!(cache.multiplier_for(cell(5, 5), cell(6, 5)), None);
        assert_eq!(saved, 25); // two waypoints and three crossings
    }

    #[test]
    fn overlapping_surface_edges_remain_independent() {
        let mut builder = TrailBuilder::new(4, 8).unwrap();
        let mut budget = 100;
        builder
            .add_path_on_surface(7, pos(0, 0), [cell(2, 0)], &mut budget)
            .unwrap();
        let cache = builder.finish();
        assert_eq!(
            cache.multiplier_on_surface(7, cell(0, 0), cell(1, 0)),
            Some(4)
        );
        assert_eq!(cache.multiplier_on_surface(0, cell(0, 0), cell(1, 0)), None);
        assert_eq!(cache.multiplier_on_surface(7, cell(1, 0), cell(0, 0)), None);
    }

    #[test]
    fn disabled_and_zero_hop_cases_never_consume_waypoints() {
        assert!(TrailBuilder::new(0, 20).is_none());
        let mut builder = TrailBuilder::new(8, 0).unwrap();
        let waypoints = std::iter::from_fn(|| -> Option<CellCoord> { panic!("unexpected read") });
        let mut budget = 0;
        assert_eq!(builder.add_path(pos(0, 0), waypoints, &mut budget), Ok(()));
        assert_eq!(
            builder.finish().multiplier_for(cell(0, 0), cell(1, 0)),
            None
        );
    }
}

#[cfg(test)]
mod runtime_gate_test {
    use crate::Sim;

    #[test]
    fn nonzero_ini_is_rejected_until_search_execution_exists() {
        let rules =
            engine_schema::compile_ini("trail", "[Pathfinding]\nFollowingTrailMultiplier=2\n")
                .unwrap()
                .rules;
        assert!(Sim::try_new(rules, 1).is_err());
    }
}
