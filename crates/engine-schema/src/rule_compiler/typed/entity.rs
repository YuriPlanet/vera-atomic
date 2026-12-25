// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Entity templates and their route-cycle configuration.

use super::*;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RouteCycleSource {
    TileResources(Vec<TileResourceId>),
    EntityFilter { filter: FilterId, signal: EventId },
}

/// A return trip always checks a depot filter. A bound trip additionally
/// requires an active source of this exact data link.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DepotSelector {
    pub filter: FilterId,
    pub link: Option<DataLinkId>,
    /// A short outbound search ends at home even without a payload.
    pub sortie_radius: Option<u16>,
    pub recall_tag: Option<TagId>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DockDef {
    pub offset: (i32, i32),
    pub reverse: Option<(i32, i32)>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RouteCycleDef {
    pub source: RouteCycleSource,
    pub counters: Vec<CounterId>,
    pub depot: DepotSelector,
    pub signal: Option<EventId>,
    pub period: u64,
    pub auto_start: bool,
    pub dock: Option<DockDef>,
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
        if self.dock.as_ref().is_some_and(|dock| {
            let (x, y) = dock.offset;
            x.unsigned_abs() > 64
                || y.unsigned_abs() > 64
                || dock
                    .reverse
                    .is_some_and(|(a, b)| a.unsigned_abs().max(b.unsigned_abs()) != 1)
        }) || self.shared_capacity == Some(0)
            || self
                .depot
                .sortie_radius
                .is_some_and(|r| r == 0 || self.depot.link.is_none())
            || self.depot.recall_tag.is_some() && self.depot.sortie_radius.is_none()
            || self.return_motion.is_some() != (self.transfer_range > 0)
            || self.return_motion.is_some() && self.dock.is_none()
        {
            return false;
        }
        matches!(self.source, RouteCycleSource::TileResources(_))
            || (self.load_ticks == 0
                && self.unload_ticks == 0
                && self.depot.sortie_radius.is_none()
                && self.continue_radius == 0
                && !self.mix_resources
                && self.shared_capacity.is_none()
                && self.dock.is_none())
    }
}

/// One independently turning gameplay axis in 1/256 turns. Shared by mounted
/// target acquisitions. A zero return rate holds the last direction indefinitely.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AimAxis {
    pub turn_rate: u8,
    pub tolerance: u8,
    pub hold_frames: u16,
    pub return_rate: u8,
}

/// A bounded tree of other actors lending a mounted ability to this receiver.
/// SearchArea owns both edge selection and the global source limit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Assistance {
    pub area: SearchAreaId,
    pub source_ability: AbilityId,
    pub while_charging: Option<AbilityId>,
    pub depth: u8,
    pub cooldown: u16,
    pub interval: Option<u16>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EntityDef {
    /// Circular sight radius in cells; zero disables this entity's sight.
    pub vision_radius: u16,
    /// Strict circular sensor radius in cells; zero disables sensor detection.
    pub vision_sensors: u16,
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
    /// Receive contact searches on enabled linked spans at the same cell.
    pub linked_contact: bool,
    /// Hidden while this authored tag is present; detection uses the indexed tag.
    pub visibility_hidden_tag: Option<TagId>,
    pub visibility_detector_tag: Option<TagId>,
    /// A detector's area, whose radius and shape govern exposure.
    pub visibility_detector_area: Option<SearchAreaId>,
    pub container_capacity: Option<u16>,
    /// Count members instead of cargo size, independently of the size limit.
    pub count_members: bool,
    /// Allow directly carried passengers to use the host pose and ports.
    pub fire_from_host: Option<FirePorts>,
    /// Allow nested weapons to fire through this outer carrier position as well.
    pub nested_fire: bool,
    /// Explicit external sling capacity, eligibility, proximity and mount offset.
    pub sling: Option<SlingDef>,
    /// Optional own weapon muzzle offset (FLH in Q32.32 cells).
    pub muzzle_flh: Option<(i64, i64, i64)>,
    /// Up to five open-topped firing-port offsets in host-local FLH space.
    pub alternate_flh: Vec<(i64, i64, i64)>,
    pub cargo_size: u16,
    pub container_size_limit: Option<u16>,
    pub exit_surfaces: Option<SurfaceMask>,
    /// Offset from attachment host in Q32.32 cells.
    pub attachment_offset: Option<(i64, i64, i64)>,
    /// Allow attaching to a host owned by another house (parasite relation).
    pub attachment_foreign: bool,
    /// Host accepts at most one attachment child.
    pub attachment_exclusive: bool,
    pub footprint: Vec<(i32, i32)>,
    /// Optional terrain restriction for stationary footprints.
    pub footprint_surfaces: Option<SurfaceMask>,
    /// Optional surface types required in the ring adjacent to the footprint.
    pub footprint_adjacent: Option<SurfaceMask>,
    pub blueprint: bool,
    pub aim: Option<AimAxis>,
    pub assistance: Option<Assistance>,
    /// Per house, including reservations. Positive counts live instances,
    /// negative counts all successful operation births.
    pub production_limit: Option<i16>,
    pub production_requires_placement: bool,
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
    /// Wire flags in the reserved high bits above the bounded Q32.32 height.
    pub(crate) const LINKED_CONTACT: i64 = 1 << 62;

    pub fn slot_cost(&self, size: u16) -> usize {
        if self.count_members {
            1
        } else {
            usize::from(size)
        }
    }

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
        if self
            .route_cycle
            .as_ref()
            .and_then(|cycle| cycle.dock.as_ref())
            .is_some_and(|dock| dock.reverse.is_some())
            && (controller.mode != Some(LocomotorMode::Ground) || controller.turn_speed == 0)
        {
            return Some("RouteCycle.ReverseApproach requires Ground with positive TurnSpeed");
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
        abilities: &[AbilityDef],
        queues: &[QueueManagerDef],
        areas: &[SearchAreaDef],
    ) -> Option<&'static str> {
        if self.abilities.iter().any(|id| {
            abilities
                .get(id.0 as usize)
                .is_some_and(|a| a.activation.subject == AbilitySubject::House)
        }) {
            return Some("Abilities cannot mount Subject=House on an entity");
        }
        if self
            .abilities
            .iter()
            .filter_map(|id| abilities.get(id.0 as usize))
            .filter(|a| a.controlled_service(queues))
            .nth(1)
            .is_some()
        {
            return Some("a host can mount only one dispatch or vacancy ability");
        }
        if let Some(a) = self.assistance {
            let Some(area) = areas.get(a.area.0 as usize) else {
                return Some("invalid Assist.Area");
            };
            if !(1..=32).contains(&area.max_targets)
                || area.radius <= 0
                || !(1..=8).contains(&a.depth)
                || u16::from(a.depth) > area.max_targets
            {
                return Some(
                    "Assist needs positive radius, 1..32 MaxTargets and Depth 1..8 up to MaxTargets",
                );
            }
            if abilities.get(a.source_ability.0 as usize).is_none() {
                return Some("unknown Assist.SourceAbility");
            }
            if let Some(id) = a.while_charging {
                if !self.abilities.contains(&id)
                    || !abilities.get(id.0 as usize).is_some_and(|d| {
                        d.charge_time.unwrap_or(0) > 0
                            && d.queue_manager.is_none()
                            && d.search_area.is_some()
                            && d.burst == 1
                    })
                {
                    return Some(
                        "Assist.WhileCharging needs a mounted single direct charged search ability",
                    );
                }
                if a.interval.is_some() {
                    return Some("Assist.Interval applies to standing links only");
                }
            } else if a.cooldown != 0 || a.interval == Some(0) {
                return Some("standing links allow a positive Assist.Interval and no cooldown");
            }
        }
        if let Some(axis) = self.aim {
            if !(1..=128).contains(&axis.turn_rate)
                || axis.return_rate > 128
                || axis.tolerance > 128
            {
                return Some("Aim requires TurnRate 1..128, ReturnRate and Tolerance 0..128");
            }
            if axis.return_rate == 0 && axis.hold_frames != 0 {
                return Some("Aim.HoldFrames needs a nonzero Aim.ReturnRate");
            }
            if !self.abilities.iter().any(|id| {
                abilities
                    .get(id.0 as usize)
                    .is_some_and(|a| a.search_area.is_some())
            }) {
                return Some("Aim requires a mounted target-acquiring ability");
            }
        }
        if self.production_requires_placement && !self.blueprint {
            return Some("ProductionRequiresPlacement requires Blueprint");
        }
        if self
            .production_limit
            .is_some_and(|n| !(1..=20_000).contains(&n.unsigned_abs()))
        {
            return Some("absolute ProductionLimit must be in 1..=20000");
        }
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
    pub dispatch: u64,
    pub release: u64,
    pub off_map: bool,
    pub maintain_full: bool,
    pub dependent: bool,
    pub vacancy_delay: Option<u64>,
    pub queue_vacancies: bool,
    pub target_filter: Option<FilterId>,
}
impl ServiceDef {
    pub fn controlled(self) -> bool {
        self.dispatch != 0 || self.vacancy_delay.is_some()
    }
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
                && (!s.controlled() || self.scope == crate::Scope::Entity)
                && (s.dispatch > 0) == (s.release > 0)
                && (s.dispatch > 0 || (s.target_filter.is_none() && !s.off_map))
                && (!s.queue_vacancies || s.vacancy_delay.is_some())
                && s.vacancy_delay
                    .is_none_or(|delay| delay != 0 && delay < u64::MAX)
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FirePorts {
    pub blocked_by: Option<crate::StatusId>,
    pub range_bonus: u8,
    pub alternate: bool,
    pub damage_multiplier: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SlingDef {
    pub capacity: u16,
    pub size_limit: u16,
    pub range: u16,
    pub require_tags: Vec<TagId>,
    pub offset: (i64, i64, i64),
}
