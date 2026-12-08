// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

pub(crate) mod combat;
pub(crate) mod movement_lifecycle;
pub(crate) mod scale;

fn set_workers(sim: &mut engine_sim::Sim, workers: Option<usize>) {
    if let Some(workers) = workers {
        assert!(sim.set_pathfinding_workers(workers));
    }
}
