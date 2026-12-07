// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#[path = "movement"]
mod suite {
    mod combat_movement;
    mod congestion_pathfinding;
    mod corridor_retry;
    mod following_trail_movement;
    mod local_yield;
    mod movement;
    mod movement_projected_override;
    mod movement_slope;
    mod movement_turn_attachment;
    mod nav_clearance;
    mod navigation_fingerprints;
    mod passage_budget;
    mod passage_rules;
    mod pathfinding_feel;
    mod pathfinding_m5a;
    mod pathfinding_parity;
    mod subcell_occupancy;
    mod surface_formation;
    mod surface_goal_policy;
    mod threat_avoidance;
    mod zone_budget;
}
