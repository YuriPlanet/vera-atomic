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
    pub dock_offset: Option<(i32, i32)>,
    pub load_ticks: u64,
    pub unload_ticks: u64,
    pub continue_radius: u16,
    pub shared_capacity: Option<u32>,
    pub mix_resources: bool,
    pub return_motion: Option<LocomotorId>,
    pub transfer_range: u16,
}

impl RouteCycleDef {
    pub fn valid_service(&self) -> bool {
        if self
            .dock_offset
            .is_some_and(|(x, y)| x.unsigned_abs() > 64 || y.unsigned_abs() > 64)
            || self.shared_capacity == Some(0)
            || self.return_motion.is_some() != (self.transfer_range > 0)
            || self.return_motion.is_some() && self.dock_offset.is_none()
        {
            return false;
        }
        matches!(self.source, RouteCycleSource::TileResources(_))
            || (self.load_ticks == 0
                && self.unload_ticks == 0
                && self.continue_radius == 0
                && !self.mix_resources
                && self.shared_capacity.is_none()
                && self.dock_offset.is_none())
    }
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
    pub placement: Option<(TagId, u16)>,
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
    pub fn controller_error(&self, controller: &LocomotorDef) -> Option<&'static str> {
        if self.footprint.len() > 1 {
            return Some("multi-cell Footprint requires a stationary entity");
        }
        if self.blueprint
            && matches!(
                controller.mode,
                Some(LocomotorMode::Flight | LocomotorMode::Ballistic)
            )
        {
            return Some("Blueprint requires a ground controller");
        }
        if controller.corner_arc != CornerArc::None
            && (self.occupancy != CellOccupancy::Exclusive
                || self.sub_cell_slots != SubCellSlots::One)
        {
            return Some("CornerArc requires OccupiesCell and conflicts with shared SubCellSlots");
        }
        if controller.mode == Some(LocomotorMode::Flight) && !controller.valid_controlled_flight() {
            return Some("Locomotor is not a controlled Flight profile");
        }
        None
    }
    pub fn permits_controller(&self, controller: &LocomotorDef) -> bool {
        self.controller_error(controller).is_none()
    }
    pub(crate) fn invalid_component(
        &self,
        controllers: &[LocomotorDef],
        statuses: &[StatusDef],
    ) -> Option<&'static str> {
        if self
            .placement
            .is_some_and(|(_, r)| !self.blueprint || !(1..=32).contains(&r))
        {
            return Some("Placement requires Blueprint and Range 1..32");
        }
        if self
            .route_cycle
            .as_ref()
            .and_then(|route| route.return_motion)
            .is_some_and(|id| {
                controllers
                    .get(id.0 as usize)
                    .is_none_or(|m| m.mode != Some(LocomotorMode::Teleport))
            })
        {
            return Some("RouteCycle.ReturnMotion requires a teleport controller");
        }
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
                || self.occupancy != CellOccupancy::Exclusive)
        {
            return Some(
                "shared SubCellSlots require OccupiesCell and a single-cell non-Blueprint footprint",
            );
        }
        for l in self
            .locomotor
            .into_iter()
            .chain(
                self.statuses
                    .iter()
                    .filter_map(|id| statuses.get(id.0 as usize)?.override_locomotor),
            )
            .filter_map(|id| controllers.get(id.0 as usize))
        {
            if let Some(message) = self.controller_error(l) {
                return Some(message);
            }
        }
        None
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ResourceBatch {
    pub interval: u64,
    pub percent: u16,
    pub min: u16,
    pub max: u16,
}
impl ResourceBatch {
    pub(crate) fn valid(self) -> bool {
        self.interval > 0
            && (1..=100).contains(&self.percent)
            && self.min > 0
            && self.min <= self.max
            && self.max <= 256
    }
}

/// A production exit which remains assigned to its occupant during excursions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ServiceDef {
    pub offset: (i64, i64, i64),
    pub facing: Option<u16>,
    pub period: u64,
    pub pulse: EventId,
    pub resource: CounterId,
    pub client_tag: TagId,
}
impl QueueManagerDef {
    pub fn valid_service(&self) -> bool {
        self.service.is_none_or(|s| {
            !self.exit_offsets.is_empty()
                && self.rally_offset.is_none()
                && (0..=(64_i64 << 32)).contains(&s.offset.2)
                && [s.offset.0, s.offset.1]
                    .iter()
                    .all(|v| v.unsigned_abs() < (1 << 31))
                && s.period > 0
        })
    }
}
