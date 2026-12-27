// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::*;

pub(crate) mod air_flight;
pub(crate) mod airborne;
pub(crate) mod cell_iteration;
pub(crate) mod movement;
pub(crate) mod nonexclusive;
pub(crate) mod path_queue;
pub(crate) mod search;
pub(crate) mod service;
pub(crate) mod vector_body;
pub(crate) mod vector_collision;
pub(crate) mod vector_motion;

#[cfg(test)]
#[path = "../../tests/m10_3_trajectory_tests/mod.rs"]
mod m10_3_trajectory_tests;

/// Use the caller's direct ground-cell index, or resolve an upper surface.
#[inline]
fn node_index(
    node: engine_map::SurfaceNode,
    map: Option<&engine_map::StaticMap>,
    ground: impl FnOnce() -> Option<usize>,
) -> Option<usize> {
    if node.surface.0 == 0 {
        ground()
    } else {
        map?.node_index(node).map(|index| index.as_usize())
    }
}
