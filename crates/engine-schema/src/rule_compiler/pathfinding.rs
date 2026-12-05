// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Singleton configuration for ground path-search costs and escalation.
use super::parse::{Index, Parse, Reader, list};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PathfindingDef {
    /// Positive costs added to the 10/14 base edge length.
    pub moving_ally_cost: u32,
    pub jammed_ally_cost: u32,
    pub route_around_ally_cost: u32,
    pub crushable_cost: u32,
    pub idle_ally_cost: u32,
    /// Added once for a qualifying hard-blocked ground-unit neighbor.
    pub blocked_neighbor_penalty: u32,
    pub jam_lookahead_hops: u16,
    /// Replan-count thresholds for urgency levels 0, 1, and 2.
    pub replan_urgency_steps: [u8; 3],
}

impl Default for PathfindingDef {
    fn default() -> Self {
        Self {
            moving_ally_cost: 1,
            jammed_ally_cost: 4,
            route_around_ally_cost: 1000,
            crushable_cost: 8,
            idle_ally_cost: 20,
            blocked_neighbor_penalty: 4,
            jam_lookahead_hops: 10,
            replan_urgency_steps: [0, 1, 2],
        }
    }
}

struct UrgencySteps([u8; 3]);

impl Parse for UrgencySteps {
    fn parse(text: &str, _: &mut Index) -> Result<Self, String> {
        let items = list(text)?;
        let [first, second, third] = items.as_slice() else {
            return Err("ReplanUrgencySteps requires three thresholds".into());
        };
        let parse = |s: &str| {
            s.parse::<u8>()
                .map_err(|_| "invalid urgency threshold".to_string())
        };
        let steps = [parse(first)?, parse(second)?, parse(third)?];
        if steps[0] != 0 || steps[0] >= steps[1] || steps[1] >= steps[2] {
            return Err("ReplanUrgencySteps must start at 0 and increase strictly".into());
        }
        Ok(Self(steps))
    }
}

pub(super) fn compile(reader: &mut Reader<'_>) -> PathfindingDef {
    let defaults = PathfindingDef::default();
    let result = PathfindingDef {
        moving_ally_cost: reader
            .optional("MovingAllyCost")
            .unwrap_or(defaults.moving_ally_cost),
        jammed_ally_cost: reader
            .optional("JammedAllyCost")
            .unwrap_or(defaults.jammed_ally_cost),
        route_around_ally_cost: reader
            .optional("RouteAroundAllyCost")
            .unwrap_or(defaults.route_around_ally_cost),
        crushable_cost: reader
            .optional("CrushableCost")
            .unwrap_or(defaults.crushable_cost),
        idle_ally_cost: reader
            .optional("IdleAllyCost")
            .unwrap_or(defaults.idle_ally_cost),
        blocked_neighbor_penalty: reader
            .optional("BlockedNeighborPenalty")
            .unwrap_or(defaults.blocked_neighbor_penalty),
        jam_lookahead_hops: reader
            .optional("JamLookaheadHops")
            .unwrap_or(defaults.jam_lookahead_hops),
        replan_urgency_steps: reader
            .optional::<UrgencySteps>("ReplanUrgencySteps")
            .map_or(defaults.replan_urgency_steps, |steps| steps.0),
    };
    for (key, value) in [
        ("MovingAllyCost", result.moving_ally_cost),
        ("JammedAllyCost", result.jammed_ally_cost),
        ("RouteAroundAllyCost", result.route_around_ally_cost),
        ("CrushableCost", result.crushable_cost),
        ("IdleAllyCost", result.idle_ally_cost),
    ] {
        if value == 0
            && let Some(field) = reader.section.fields.get(key)
        {
            reader.report(field, format!("{key} must be positive"));
        }
    }
    result
}
