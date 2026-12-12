// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Entity templates and their route-cycle configuration.

use super::*;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RouteCycleSource {
    TileResources(Vec<TileResourceId>),
    EntityFilter { filter: FilterId, signal: EventId },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RouteCycleDef {
    pub source: RouteCycleSource,
    pub counters: Vec<CounterId>,
    pub depot_filter: Option<FilterId>,
    pub signal: Option<EventId>,
    pub period: u64,
    pub auto_start: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EntityDef {
    /// Circular sight radius in cells; zero disables this entity's sight.
    pub vision_radius: u16,
    /// Threat contributed to each affected 4x4 region.
    pub threat_strength: u32,
    /// Square radius in map cells (Chebyshev distance).
    pub threat_range: u16,
    /// Additional cost per unit of sampled hostile threat; zero disables it.
    pub threat_avoidance_coefficient: u32,
    pub occupancy: CellOccupancy,
    pub route_cycle: Option<RouteCycleDef>,
    /// Vertical extent above the entity origin, Q32.32 cells.
    pub collision_height: i64,
    /// Hidden while this authored tag is present; detection uses the indexed tag.
    pub visibility_hidden_tag: Option<TagId>,
    pub visibility_detector_tag: Option<TagId>,
    /// A detector's area, whose radius and shape govern exposure.
    pub visibility_detector_area: Option<SearchAreaId>,
    pub container_capacity: Option<u16>,
    /// Offset from attachment host in Q32.32 cells.
    pub attachment_offset: Option<(i64, i64, i64)>,
    pub footprint: Vec<(i32, i32)>,
    /// Optional terrain policy for stationary footprints; absent preserves legacy behavior.
    pub footprint_surfaces: Option<SurfaceMask>,
    pub blueprint: bool,
    pub tags: Vec<TagId>,
    pub max_hp: Option<i64>,
    pub armor: Option<ArmorId>,
    pub locomotor: Option<LocomotorId>,
    /// Ground lease capacity, independent of the active locomotor.
    pub sub_cell_slots: SubCellSlots,
    pub events: Vec<EventId>,
    pub statuses: Vec<StatusId>,
    pub counters: Vec<CounterId>,
    pub abilities: Vec<AbilityId>,
    pub ui_bindings: Vec<UiBindingId>,
}

impl EntityDef {
    pub fn permits_controller(&self, controller: &LocomotorDef) -> bool {
        self.sub_cell_slots == SubCellSlots::One || controller.corner_arc == CornerArc::None
    }
    pub(crate) fn invalid_component(
        &self,
        controllers: &[LocomotorDef],
        statuses: &[StatusDef],
    ) -> Option<&'static str> {
        if self.max_hp.is_some_and(|hp| hp <= 0) {
            return Some("Vitality.MaxHP must be positive");
        }
        if self.armor.is_some() && self.max_hp.is_none() {
            return Some("Vitality.Armor requires Vitality.MaxHP");
        }
        if self.threat_range != 0 && self.threat_strength == 0 {
            return Some("Threat.Range requires positive Threat.Strength");
        }
        if self.sub_cell_slots != SubCellSlots::One
            && (self.blueprint
                || self.footprint.len() > 1
                || self
                    .locomotor
                    .into_iter()
                    .chain(
                        self.statuses
                            .iter()
                            .filter_map(|id| statuses.get(id.0 as usize)?.override_locomotor),
                    )
                    .filter_map(|id| controllers.get(id.0 as usize))
                    .any(|l| !self.permits_controller(l)))
        {
            return Some(
                "shared SubCellSlots conflict with Blueprint, multi-cell Footprint or CornerArc",
            );
        }
        None
    }
}
