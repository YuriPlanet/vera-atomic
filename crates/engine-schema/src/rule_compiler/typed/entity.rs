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
    /// End an empty search by returning to the bound depot.
    pub return_empty: bool,
    pub recall_tag: Option<TagId>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DockDef {
    pub offset: (i32, i32),
    pub reverse: Option<(i32, i32)>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RouteStarts {
    pub on_spawn: bool,
    pub on_idle_guard: bool,
    /// Reacquire a source at the handoff rather than preserving the last one.
    pub rescan_after_unload: bool,
    /// Empty outbound search only. Explicit orders identify their own cell.
    pub search_radius: Option<u16>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RouteCycleDef {
    pub source: RouteCycleSource,
    pub counters: Vec<CounterId>,
    pub depot: DepotSelector,
    pub signal: Option<EventId>,
    pub period: u64,
    pub starts: RouteStarts,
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
    /// Shared by the INI compiler, packed rules decoder and simulation setup.
    pub fn validate_service(&self) -> Result<(), &'static str> {
        if let Some(dock) = &self.dock {
            let (x, y) = dock.offset;
            if x.unsigned_abs() > 64 || y.unsigned_abs() > 64 {
                return Err("RouteCycle.DockOffset axes must be in -64..=64");
            }
            if dock
                .reverse
                .is_some_and(|(a, b)| a.unsigned_abs().max(b.unsigned_abs()) != 1)
            {
                return Err("RouteCycle.ReverseApproach must point to a nonzero neighboring cell");
            }
        }
        if self.shared_capacity == Some(0) {
            return Err("RouteCycle.SharedCapacity must be positive");
        }
        if self.starts.search_radius == Some(0) {
            return Err("RouteCycle.SearchRadius must be positive");
        }
        if self.depot.return_empty {
            if self.starts.search_radius.is_none() || self.depot.link.is_none() {
                return Err("RouteCycle.ReturnEmpty requires DepotLink and SearchRadius");
            }
            if self.starts.rescan_after_unload {
                return Err("RouteCycle.ReturnEmpty conflicts with RescanAfterUnload");
            }
        } else if self.depot.recall_tag.is_some() {
            return Err("RouteCycle.RecallTag requires ReturnEmpty");
        }
        if self.return_motion.is_some() != (self.transfer_range > 0)
            || self.return_motion.is_some() && self.dock.is_none()
        {
            return Err("RouteCycle.ReturnMotion requires DockOffset and a positive TransferRange");
        }
        if matches!(self.source, RouteCycleSource::EntityFilter { .. }) {
            if self.starts.search_radius.is_some() || self.starts.rescan_after_unload {
                return Err("RouteCycle.SearchRadius and RescanAfterUnload require Resources");
            }
            if self.load_ticks != 0
                || self.unload_ticks != 0
                || self.continue_radius != 0
                || self.mix_resources
                || self.shared_capacity.is_some()
                || self.dock.is_some()
            {
                return Err("RouteCycle tile service options require Resources");
            }
        }
        Ok(())
    }
}

/// One independently turning gameplay axis in 1/256 turns. Shared by mounted
/// target acquisitions. A zero return rate holds the last direction indefinitely.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AimAxis {
    /// Initial independent heading, in 256ths of a turn from the positive X axis.
    pub initial_facing: u8,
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

/// When an uncommanded weapon may start a new search. Direct orders
/// and already committed salvos do not depend on passive acquisition.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Acquisition {
    #[default]
    Always,
    Stationary,
    CombatOrder,
}

/// One offset before a projectile's own launch transform, in Q32.32 cells.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MuzzleOffset {
    #[default]
    Center,
    /// Forward, left and height in the carrier frame.
    Body((i64, i64, i64)),
    /// Displacement along the map's fixed X, Y and Z axes.
    World((i64, i64, i64)),
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct EntityDef {
    /// Circular sight radius in cells; zero disables this entity's sight.
    pub vision_radius: u16,
    /// The sight contribution belongs to every house, including non-allies.
    pub public_sight: bool,
    /// Strict circular sensor radius in cells; zero disables sensor detection.
    pub vision_sensors: u16,
    pub identity: IdentityDef,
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
    pub muzzle: MuzzleOffset,
    /// Up to five open-topped firing-port offsets in host-local FLH space.
    pub alternate_flh: Vec<(i64, i64, i64)>,
    pub cargo_size: u16,
    pub container_size_limit: Option<u16>,
    /// Maximum descendant edges under this host, counting attachments as well.
    pub container_max_depth: Option<u8>,
    pub exit_surfaces: Option<SurfaceMask>,
    /// Offset from attachment host in Q32.32 cells.
    pub attachment_offset: Option<(i64, i64, i64)>,
    /// Allow attaching to a host owned by another house (parasite relation).
    pub attachment_foreign: bool,
    /// Host accepts at most one attachment child.
    pub attachment_exclusive: bool,
    pub footprint: Vec<(i32, i32)>,
    /// Build-reserved foundation cells through which a surface actor may move.
    pub footprint_passable: Vec<(i32, i32)>,
    pub surface_service: Option<SurfaceServiceDef>,
    /// Optional terrain restriction for stationary footprints.
    pub footprint_surfaces: Option<SurfaceMask>,
    /// Optional surface types required in the ring adjacent to the footprint.
    pub footprint_adjacent: Option<SurfaceMask>,
    pub blueprint: bool,
    pub aim: Option<AimAxis>,
    /// Keep following a valid contact that leaves weapon range during attack-move.
    pub pursue_contact: bool,
    pub acquire: Acquisition,
    /// Stationary chassis may face the committed target during reload.
    pub track_body: Vec<AbilityId>,
    pub assistance: Option<Assistance>,
    /// Per house, including reservations. Positive counts live instances,
    /// negative counts all successful operation births.
    pub production_limit: Option<i16>,
    pub production_requires_placement: bool,
    pub placement: Option<(FilterId, u16)>,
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
    pub const MAX_CONTAINER_DEPTH: u8 = 3;

    pub fn nesting_limit(&self) -> usize {
        usize::from(self.container_max_depth.unwrap_or(2))
    }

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
        if self.pursue_contact || !self.track_body.is_empty() || self.acquire != Acquisition::Always
        {
            let Some(motion) = self.locomotor.and_then(|id| controllers.get(id.0 as usize)) else {
                return Some("mobile targeting requires a Locomotor");
            };
            if (self.pursue_contact || self.acquire != Acquisition::Always)
                && !self.abilities.iter().any(|id| {
                    abilities.get(id.0 as usize).is_some_and(|a| {
                        a.search_area.is_some()
                            && a.activation
                                .triggers
                                .is_some_and(crate::TriggerMode::allows_auto)
                    })
                })
            {
                return Some(
                    "AttackMove.Pursue and Targeting.Acquire require a mounted automatic weapon",
                );
            }
            for (n, id) in self.track_body.iter().enumerate() {
                if self.track_body[..n].contains(id)
                    || !self.abilities.contains(id)
                    || !abilities
                        .get(id.0 as usize)
                        .is_some_and(|a| a.search_area.is_some())
                {
                    return Some("Targeting.TrackBody requires distinct mounted weapons");
                }
            }
            if !self.track_body.is_empty()
                && (self.aim.is_some()
                    || motion.mode != Some(LocomotorMode::Ground)
                    || motion.turn_speed == 0)
            {
                return Some(
                    "Targeting.TrackBody requires ground steering without an independent Aim",
                );
            }
            if self.pursue_contact
                && !matches!(
                    motion.mode,
                    Some(LocomotorMode::Ground | LocomotorMode::Flight)
                )
            {
                return Some("AttackMove.Pursue requires ground or flight movement");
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

/// A finite set of real walk-in slots on the host's foundation. Effects and
/// payment remain rules on the visitor; the site owns only admission geometry,
/// cadence and the condition that terminates the visit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SurfaceServiceDef {
    pub slots: Vec<(i32, i32)>,
    pub start_delay: u32,
    pub period: u64,
    pub pulse: EventId,
    pub complete: ConditionId,
}

impl EntityDef {
    pub(crate) fn validate_passages(&self, t: &TypedTables) -> Result<(), &'static str> {
        let valid_subset = |cells: &[(i32, i32)], base: &[(i32, i32)]| {
            !cells.is_empty()
                && cells.len() <= base.len()
                && cells
                    .iter()
                    .enumerate()
                    .all(|(i, offset)| base.contains(offset) && !cells[..i].contains(offset))
        };
        let passable = &self.footprint_passable;
        if !passable.is_empty()
            && (self.occupancy != CellOccupancy::Exclusive
                || passable.contains(&(0, 0))
                || !valid_subset(passable, &self.footprint))
        {
            return Err(
                "Footprint.Passable requires unique non-anchor cells in an exclusive Footprint",
            );
        }
        if let Some(site) = &self.surface_service {
            if !valid_subset(&site.slots, passable) {
                return Err("Service.Slots requires distinct cells within Footprint.Passable");
            }
            if !(1..u64::MAX).contains(&site.period)
                || site.complete.0 as usize >= t.conditions.len()
                || !t.events.get(site.pulse.0 as usize).is_some_and(|event| {
                    event.event == EventOp::CustomSignal(site.pulse)
                        && (event.global
                            || t.entities.iter().any(|e| e.events.contains(&site.pulse)))
                })
            {
                return Err(
                    "surface Service requires a positive Period, subscribed custom Pulse and CompleteCondition",
                );
            }
        }
        Ok(())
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
    /// A live client without a compatible exit may retry after this many frames.
    pub retry_delay: Option<u32>,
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
                && s.retry_delay
                    .is_none_or(|delay| delay > 0 && !s.dependent && !s.controlled())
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
    /// Let a direct passenger use its own weapons even if it can carry others.
    pub platform_fire: bool,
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

/// The template and optional allegiance sampled at bucket evaluation.
/// No live link to another object is retained.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppearanceSource {
    Clear,
    Copy(ActorSelector),
    Template(TemplateId, Option<ActorSelector>),
}

impl AppearanceSource {
    pub fn selector(self) -> Option<ActorSelector> {
        match self {
            Self::Copy(a) => Some(a),
            Self::Template(_, owner) => owner,
            Self::Clear => None,
        }
    }

    pub(crate) fn validate(self, target: ActorSelector) -> Result<(), &'static str> {
        target.entity_subject()?;
        match self {
            Self::Copy(source) => {
                source.entity_subject()?;
            }
            Self::Template(_, Some(owner)) if !owner.resolves_owner() => {
                return Err("appearance requires an entity, House selector or None");
            }
            _ => {}
        }
        Ok(())
    }
}

/// Only the selected geometry may be disclosed to a matching sensor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IntentSignal {
    Orders(TagId),
    Impact(TagId),
}

impl IntentSignal {
    pub fn detector(self) -> TagId {
        match self {
            Self::Orders(tag) | Self::Impact(tag) => tag,
        }
    }
}

/// Recipient policy and optional area-sensor gate. Own vision is independent.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct IdentityDef {
    pub detector_tag: Option<TagId>,
    pub exposed_tag: Option<TagId>,
    pub blink_tag: Option<TagId>,
    pub stationary_only: bool,
    pub manual_attack: bool,
    pub radius: u16,
    pub intent_radius: u16,
    pub intent: Option<IntentSignal>,
    pub active_condition: Option<ConditionId>,
}

impl IdentityDef {
    /// Presence bit on the bounded sensor radius record.
    pub(crate) const PRESENT: u16 = 1 << 15;

    pub fn invalid_for_sensors(self, sensors: u16) -> bool {
        self.invalid(sensors).is_some()
    }

    pub(crate) fn invalid(self, sensors: u16) -> Option<(&'static str, &'static str)> {
        if self.radius > 64 {
            return Some(("Vision.IdentityRadius", "must be between 0 and 64"));
        }
        if self.intent_radius > 64 {
            return Some(("Vision.IntentRadius", "must be between 0 and 64"));
        }
        if self.active_condition.is_some()
            && sensors == 0
            && self.radius == 0
            && self.intent_radius == 0
        {
            return Some((
                "Vision.ActiveCondition",
                "requires a positive sensor, identity or intent radius",
            ));
        }
        if self.exposed_tag.is_some() && self.exposed_tag == self.blink_tag {
            return Some((
                "Visibility.BlinkTag",
                "must differ from Visibility.ExposedTag",
            ));
        }
        None
    }
}
