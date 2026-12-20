// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#[path = "test_support/mod.rs"]
mod test_support;

#[path = "status_and_events"]
mod suite {
    mod cell_contact;
    mod cell_fields;
    mod cell_placement;
    mod cell_query;
    mod eca_trigger;
    mod event_enqueue;
    mod events;
    mod named_effects;
    mod owner_changed;
    mod search_area_events;
    mod sequence_root_isolation;
    mod sequences;
    mod status;
    mod status_budget;
    mod status_duration_chance;
    mod status_presets;
    mod status_pulses;
    mod status_response_index;
    mod tile_effects;
    mod trigger_authority;
    mod value_budget_rename;
    mod value_condition_limits;
    mod value_exprs;
    mod weighted_effect;
}
