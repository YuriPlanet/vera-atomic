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
record!(super::super::PathfindingDef {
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
    crushable_cost,
    idle_ally_cost,
    blocked_neighbor_penalty,
    jam_lookahead_hops,
    replan_urgency_steps
});
