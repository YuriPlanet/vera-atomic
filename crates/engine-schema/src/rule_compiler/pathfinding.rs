// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Singleton configuration for ground path-search costs and escalation.
use super::parse::{Index, Parse, Reader, list};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlockedGoal {
    Adjacent,
    Fail,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnreachableGoal {
    Stop,
    Project,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CornerMode {
    Loose,
    TerrainOnly,
    Strict,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Heuristic {
    #[default]
    Euclidean,
    Octile,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SearchClosure {
    #[default]
    WriteOnce,
    Exact,
    ExpandOnce,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PathSmoothing {
    #[default]
    Octile,
    DirectRay,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum GroupFormation {
    #[default]
    Gather,
    PreserveOffset,
}

macro_rules! parse_policy {
    ($name:ty { $($value:literal => $variant:path),+ $(,)? }) => {
        impl Parse for $name {
            fn parse(text: &str, _: &mut Index) -> Result<Self, String> {
                match text.trim() {
                    $($value => Ok($variant),)+
                    _ => Err(format!("invalid {} {text}", stringify!($name))),
                }
            }
        }
    };
}
parse_policy!(BlockedGoal { "Adjacent" => BlockedGoal::Adjacent, "Fail" => BlockedGoal::Fail });
parse_policy!(UnreachableGoal { "Stop" => UnreachableGoal::Stop, "Project" => UnreachableGoal::Project });
parse_policy!(CornerMode { "Loose" => CornerMode::Loose, "TerrainOnly" => CornerMode::TerrainOnly, "Strict" => CornerMode::Strict });
parse_policy!(Heuristic { "Euclidean" => Heuristic::Euclidean, "Octile" => Heuristic::Octile });
parse_policy!(SearchClosure { "WriteOnce" => SearchClosure::WriteOnce, "Exact" => SearchClosure::Exact, "ExpandOnce" => SearchClosure::ExpandOnce });
parse_policy!(PathSmoothing { "Octile" => PathSmoothing::Octile, "DirectRay" => PathSmoothing::DirectRay });
parse_policy!(GroupFormation { "Gather" => GroupFormation::Gather, "PreserveOffset" => GroupFormation::PreserveOffset });

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PathfindingDef {
    pub heuristic: Heuristic,
    pub search_closure: SearchClosure,
    pub path_smoothing: PathSmoothing,
    pub group_formation: GroupFormation,
    pub direction_tiebreak: bool,
    pub turn_cost: u32,
    pub gather_ray_steps: u16,
    pub close_enough_radius: u16,
    /// Only entities bearing this tag may enter authored cells outside the playable boundary.
    pub outside_playable_tag: Option<crate::TagId>,
    /// Retry a failed corridor with search-local edge exclusions.
    pub corridor_retry: bool,
    /// Ordered per-occupant rules; empty preserves existing behavior.
    pub passage_rules: Vec<super::passage::PassageRule>,
    /// Multiplier on a sampled edge; zero disables and one preserves its cost.
    pub following_trail_multiplier: u32,
    pub orthogonal_step_cost: u32,
    pub diagonal_step_cost: u32,
    pub target_cell_cost: bool,
    pub blocked_goal: BlockedGoal,
    pub unreachable_goal: UnreachableGoal,
    pub corner_mode: CornerMode,
    pub path_delay: u16,
    pub enemy_occupied_cost: u32,
    /// Additional costs measured in integer multiples of the orthogonal step.
    pub moving_ally_cost: u32,
    pub jammed_ally_cost: u32,
    pub route_around_ally_cost: u32,
    /// Percentage of the search budget reserved for the highest-cost detour.
    pub route_around_search_budget: u16,
    pub idle_ally_cost: u32,
    /// Added once for a qualifying hard-blocked ground-unit neighbor.
    pub blocked_neighbor_penalty: u32,
    pub jam_lookahead_hops: u16,
    /// Replan-count thresholds for urgency levels 0, 1, and 2.
    pub replan_urgency_steps: [u8; 3],
    /// Maximum number of adjacent idle blockers to consider beyond the first.
    pub scatter_chain_depth: u8,
    /// Dispatch a yield to each eligible occupant sharing the blocking cell.
    pub scatter_all_subcells: bool,
    /// Allow a qualifying prospective contact to trigger an early sidestep.
    pub pre_scatter_on_contact: bool,
}

impl Default for PathfindingDef {
    fn default() -> Self {
        Self {
            heuristic: Heuristic::Euclidean,
            search_closure: SearchClosure::WriteOnce,
            path_smoothing: PathSmoothing::Octile,
            group_formation: GroupFormation::Gather,
            direction_tiebreak: true,
            turn_cost: 0,
            gather_ray_steps: 6,
            close_enough_radius: 3,
            outside_playable_tag: None,
            corridor_retry: false,
            passage_rules: Vec::new(),
            following_trail_multiplier: 0,
            orthogonal_step_cost: 1000,
            diagonal_step_cost: 1004,
            target_cell_cost: true,
            blocked_goal: BlockedGoal::Adjacent,
            unreachable_goal: UnreachableGoal::Stop,
            corner_mode: CornerMode::Loose,
            path_delay: 8,
            enemy_occupied_cost: 20,
            moving_ally_cost: 0,
            jammed_ally_cost: 3,
            route_around_ally_cost: 999,
            route_around_search_budget: 25,
            idle_ally_cost: 7,
            blocked_neighbor_penalty: 0,
            jam_lookahead_hops: 10,
            replan_urgency_steps: [0, 1, 2],
            scatter_chain_depth: 2,
            scatter_all_subcells: true,
            pre_scatter_on_contact: true,
        }
    }
}

fn valid_urgency_steps(steps: [u8; 3]) -> bool {
    steps[0] == 0 && steps[0] < steps[1] && steps[1] < steps[2]
}

fn valid_step_ratio(orthogonal: u32, diagonal: u32) -> bool {
    u64::from(diagonal) >= u64::from(orthogonal) && u64::from(diagonal) <= u64::from(orthogonal) * 2
}

impl PathfindingDef {
    fn positive_costs(&self) -> [(&'static str, u32); 6] {
        [
            ("OrthogonalStepCost", self.orthogonal_step_cost),
            ("DiagonalStepCost", self.diagonal_step_cost),
            ("EnemyOccupiedCost", self.enemy_occupied_cost),
            ("JammedAllyCost", self.jammed_ally_cost),
            ("RouteAroundAllyCost", self.route_around_ally_cost),
            ("IdleAllyCost", self.idle_ally_cost),
        ]
    }

    /// Validate fields relied on by ground search after direct rule mutation.
    pub fn invalid_runtime_field(&self) -> Option<&'static str> {
        if let Some((key, _)) = self
            .positive_costs()
            .into_iter()
            .find(|(_, value)| *value == 0)
        {
            return Some(key);
        }
        if !valid_step_ratio(self.orthogonal_step_cost, self.diagonal_step_cost) {
            return Some("DiagonalStepCost");
        }
        if !valid_urgency_steps(self.replan_urgency_steps) {
            return Some("ReplanUrgencySteps");
        }
        if self.route_around_search_budget > 100 {
            return Some("RouteAroundSearchBudget");
        }
        None
    }
}

struct UrgencySteps([u8; 3]);
struct ScatterDepth(u8);

impl Parse for ScatterDepth {
    fn parse(text: &str, _: &mut Index) -> Result<Self, String> {
        text.trim()
            .parse::<u8>()
            .map(Self)
            .map_err(|_| "ScatterChainDepth must be between 0 and 255".to_string())
    }
}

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
        if !valid_urgency_steps(steps) {
            return Err("ReplanUrgencySteps must start at 0 and increase strictly".into());
        }
        Ok(Self(steps))
    }
}

pub(super) fn compile(reader: &mut Reader<'_>) -> PathfindingDef {
    let defaults = PathfindingDef::default();
    let result = PathfindingDef {
        heuristic: reader.optional("Heuristic").unwrap_or(defaults.heuristic),
        search_closure: reader
            .optional("SearchClosure")
            .unwrap_or(defaults.search_closure),
        path_smoothing: reader
            .optional("PathSmoothing")
            .unwrap_or(defaults.path_smoothing),
        group_formation: reader
            .optional("GroupFormation")
            .unwrap_or(defaults.group_formation),
        direction_tiebreak: reader
            .optional("DirectionTiebreak")
            .unwrap_or(defaults.direction_tiebreak),
        turn_cost: reader.optional("TurnCost").unwrap_or(defaults.turn_cost),
        gather_ray_steps: reader
            .optional("GatherRaySteps")
            .unwrap_or(defaults.gather_ray_steps),
        close_enough_radius: reader
            .optional("CloseEnoughRadius")
            .unwrap_or(defaults.close_enough_radius),
        outside_playable_tag: reader.optional("OutsidePlayableTag"),
        corridor_retry: reader.optional("CorridorRetry").unwrap_or(false),
        passage_rules: reader.optional("PassageRules").unwrap_or_default(),
        following_trail_multiplier: reader
            .optional("FollowingTrailMultiplier")
            .unwrap_or_default(),
        orthogonal_step_cost: reader
            .optional("OrthogonalStepCost")
            .unwrap_or(defaults.orthogonal_step_cost),
        diagonal_step_cost: reader
            .optional("DiagonalStepCost")
            .unwrap_or(defaults.diagonal_step_cost),
        target_cell_cost: reader
            .optional("TargetCellCost")
            .unwrap_or(defaults.target_cell_cost),
        blocked_goal: reader
            .optional("BlockedGoal")
            .unwrap_or(defaults.blocked_goal),
        unreachable_goal: reader
            .optional("UnreachableGoal")
            .unwrap_or(defaults.unreachable_goal),
        corner_mode: reader
            .optional("CornerMode")
            .unwrap_or(defaults.corner_mode),
        path_delay: reader.optional("PathDelay").unwrap_or(defaults.path_delay),
        enemy_occupied_cost: reader
            .optional("EnemyOccupiedCost")
            .unwrap_or(defaults.enemy_occupied_cost),
        moving_ally_cost: reader
            .optional("MovingAllyCost")
            .unwrap_or(defaults.moving_ally_cost),
        jammed_ally_cost: reader
            .optional("JammedAllyCost")
            .unwrap_or(defaults.jammed_ally_cost),
        route_around_ally_cost: reader
            .optional("RouteAroundAllyCost")
            .unwrap_or(defaults.route_around_ally_cost),
        route_around_search_budget: reader
            .optional("RouteAroundSearchBudget")
            .unwrap_or(defaults.route_around_search_budget),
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
        scatter_chain_depth: reader
            .optional::<ScatterDepth>("ScatterChainDepth")
            .map_or(defaults.scatter_chain_depth, |depth| depth.0),
        scatter_all_subcells: reader
            .optional("ScatterAllSubCells")
            .unwrap_or(defaults.scatter_all_subcells),
        pre_scatter_on_contact: reader
            .optional("PreScatterOnContact")
            .unwrap_or(defaults.pre_scatter_on_contact),
    };
    for (key, value) in result.positive_costs() {
        if value == 0
            && let Some(field) = reader.section.fields.get(key)
        {
            reader.report(field, format!("{key} must be positive"));
        }
    }
    if result.route_around_search_budget > 100
        && let Some(field) = reader.section.fields.get("RouteAroundSearchBudget")
    {
        reader.report(field, "RouteAroundSearchBudget must be between 0 and 100");
    }
    if !valid_step_ratio(result.orthogonal_step_cost, result.diagonal_step_cost) {
        for key in ["OrthogonalStepCost", "DiagonalStepCost"] {
            if let Some(field) = reader.section.fields.get(key) {
                reader.report(field, "DiagonalStepCost must be between OrthogonalStepCost and twice OrthogonalStepCost");
            }
        }
    }
    result
}
