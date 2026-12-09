// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#[path = "vector_flight"]
mod suite {
    mod air_commands;
    mod air_flight;
    mod flight_lifetime;
    mod projectile_combinations;
    mod projectile_firepower;
    mod vector_flight_composition;
    #[path = "../fixtures/vector-surface-bridge.rs"]
    mod vector_surface_bridge;
}
