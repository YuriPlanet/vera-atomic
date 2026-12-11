// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Canonical encoding for navigation surfaces and search settings.
use super::*;

impl Encode for super::super::SurfacePoint {
    fn encode(&self, out: &mut Vec<u8>) {
        self.x.encode(out);
        self.y.encode(out);
        self.surface_id.encode(out);
    }
}
impl Encode for super::super::SurfaceSpanDef {
    fn encode(&self, out: &mut Vec<u8>) {
        self.surface_id.encode(out);
        self.from.0.encode(out);
        self.from.1.encode(out);
        self.to.0.encode(out);
        self.to.1.encode(out);
        out.extend_from_slice(&self.height.to_le_bytes());
        (self.land_type as u8).encode(out);
    }
}
record!(super::super::SurfaceLinkDef {
    from,
    to,
    entry_mask
});
plain_enum!(super::super::BlockedGoal { super::super::BlockedGoal::Adjacent => 0, super::super::BlockedGoal::Fail => 1 });
plain_enum!(super::super::UnreachableGoal { super::super::UnreachableGoal::Stop => 0, super::super::UnreachableGoal::Project => 1 });
plain_enum!(super::super::CornerMode { super::super::CornerMode::Loose => 0, super::super::CornerMode::TerrainOnly => 1, super::super::CornerMode::Strict => 2 });
plain_enum!(super::super::Heuristic { super::super::Heuristic::Euclidean => 0, super::super::Heuristic::Octile => 1 });
plain_enum!(super::super::SearchClosure { super::super::SearchClosure::WriteOnce => 0, super::super::SearchClosure::Exact => 1, super::super::SearchClosure::ExpandOnce => 2 });
plain_enum!(super::super::PathSmoothing { super::super::PathSmoothing::Octile => 0, super::super::PathSmoothing::DirectRay => 1 });
plain_enum!(super::super::GroupFormation { super::super::GroupFormation::Gather => 0, super::super::GroupFormation::PreserveOffset => 1 });
record_partial!(super::super::PathfindingDef {
    heuristic,
    search_closure,
    path_smoothing,
    group_formation,
    direction_tiebreak,
    turn_cost,
    gather_ray_steps,
    close_enough_radius,
    orthogonal_step_cost,
    diagonal_step_cost,
    target_cell_cost,
    blocked_goal,
    unreachable_goal,
    corner_mode,
    path_delay,
    enemy_occupied_cost,
    moving_ally_cost,
    jammed_ally_cost,
    route_around_ally_cost,
    route_around_search_budget,
    idle_ally_cost,
    blocked_neighbor_penalty,
    jam_lookahead_hops,
    replan_urgency_steps,
    scatter_chain_depth,
    scatter_all_subcells,
    pre_scatter_on_contact
});
