// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#[path = "test_support/mod.rs"]
mod test_support;

#[path = "combat"]
mod suite {
    mod area_impact;
    mod area_weapons;
    mod auto_splash;
    mod automatic_diagnostics;
    mod automatic_filters;
    mod automatic_pipeline;
    mod automatic_verses;
    mod cast_projectile;
    mod damage;
    mod damage_sources;
    mod damage_values;
    mod directional_area;
    mod footprint_weapon_range;
    mod force_attack;
    mod golden_weapons;
    mod heal_attribution;
    mod m4b_weapons;
    mod tactical_ground;
    mod weapon_budget;
    mod weapon_burst_order;
    mod weapon_commit;
    mod weapon_costs;
    mod weapon_ground;
    mod weapon_ground_effects;
    mod weapon_interrupt;
    mod weapon_noop;
    mod weapon_queue;
    mod weapon_slots;
    mod weapons;
}
