// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only presentation data. Positions, including absolute world z, are signed
//! Q32.32 world-cell coordinates; one terrain height level is 13/32 of a cell.
#![forbid(unsafe_code)]

pub mod fog;
pub mod fx;
pub mod inspection;
pub mod terrain_art;
pub mod ui;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub x: i32,
    pub y: i32,
    pub height: i16,
    pub blocked: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TerrainPacket {
    pub cells: Vec<Cell>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Handle(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Ground,
    Air,
    Subterranean,
}

/// Health in the visible template's units. Disguises expose only a ratio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gauge {
    pub current: i64,
    pub maximum: i64,
}

/// One authored counter binding for an entity visible to the application.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntityMeter {
    pub entity: Handle,
    pub binding: u32,
    pub slot: u32,
    pub counter: u32,
    pub value: i64,
    pub min: i64,
    pub max: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MeterError {
    pub entity: Handle,
    /// None indicates failure before a particular binding could be inspected.
    pub binding: Option<u32>,
}

/// The identity disclosed by this observation. Display colour never implies
/// ownership. A substitute carries no logical owner or hidden template.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Identity {
    Known {
        house: u32,
        controllable: bool,
        manual_attack: bool,
    },
    Appearance {
        house: Option<u32>,
        manual_attack: bool,
    },
}

impl Identity {
    /// Unfiltered inspection and synthetic scenes. Input must additionally
    /// verify that the packet was produced for its observer.
    pub const fn trusted(house: u32) -> Self {
        Self::Known {
            house,
            controllable: true,
            manual_attack: true,
        }
    }

    pub const fn display_house(self) -> Option<u32> {
        match self {
            Self::Known { house, .. } => Some(house),
            Self::Appearance { house, .. } => house,
        }
    }

    pub const fn known_house(self) -> Option<u32> {
        match self {
            Self::Known { house, .. } => Some(house),
            Self::Appearance { .. } => None,
        }
    }

    pub const fn controlled_by(self, observer: u32) -> bool {
        matches!(self, Self::Known { house, controllable: true, .. } if house == observer)
    }

    pub const fn identified(self) -> bool {
        matches!(self, Self::Known { .. })
    }

    pub const fn manual_attack(self) -> bool {
        match self {
            Self::Known { manual_attack, .. } | Self::Appearance { manual_attack, .. } => {
                manual_attack
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entity {
    pub handle: Handle,
    pub x: i64,
    pub y: i64,
    pub z: i64,
    pub layer: Layer,
    pub surface_id: u16,
    pub facing: u16,
    pub identity: Identity,
    /// Authorized template for display. Never the concealed template.
    pub template_id: u32,
    /// True while this blueprint awaits placement.
    pub blueprint_pending: bool,
    pub health: Option<Gauge>,
    /// Only disclosed when the independent aiming axis can be observed.
    pub turret_facing: Option<u16>,
    /// Observation-local discontinuity counter, scoped to the complete handle.
    pub teleport_seq: Option<u64>,
}

/// Stable within one observation stream. Pose caches and attached effects
/// must not follow the same handle into a different disclosed identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObservedKey {
    pub handle: Handle,
    pub template_id: u32,
    pub identity: Identity,
}

impl Entity {
    pub const fn observed_key(&self) -> ObservedKey {
        ObservedKey {
            handle: self.handle,
            template_id: self.template_id,
            identity: self.identity,
        }
    }
}

/// Live resource amount on a map cell, shared by display and cell queries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResourceCell {
    pub x: i32,
    pub y: i32,
    pub height: i16,
    pub resource: u32,
    pub amount: i64,
    pub capacity: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AimTarget {
    Entity(Handle),
    Cell {
        x: i32,
        y: i32,
    },
    /// Exact layered surface point, with fixed-point world coordinates and height.
    Surface {
        x: i64,
        y: i64,
        z: i64,
        surface_id: u16,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AimIntent {
    pub source: Handle,
    pub target: AimTarget,
}

/// A separate sensor grant. Contains no identity, selectable handle,
/// internal route, launch platform or destination handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SensorContact {
    Line {
        from: fx::Point,
        to: fx::Point,
        house: u32,
    },
    Impact(fx::Point),
}

/// A visible cell sample. No site location, owner, lifetime or hidden contributions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldCell {
    pub x: i32,
    pub y: i32,
    pub field: u32,
    pub level: u16,
    pub maximum: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderFramePacket {
    pub frame: u64,
    /// Observer whose disclosure policy produced this packet, if filtered.
    pub observer: Option<u32>,
    /// Observer-local immutable cell observations; absent when fog is disabled.
    pub fog: Option<fog::FogView>,
    /// Whether this observer can use radar; defaults to enabled.
    pub radar_enabled: bool,
    pub entities: Vec<Entity>,
    pub resources: std::sync::Arc<[ResourceCell]>,
    pub fields: std::sync::Arc<[FieldCell]>,
    pub aim_intents: std::sync::Arc<[AimIntent]>,
    pub sensor_contacts: std::sync::Arc<[SensorContact]>,
    pub sensor_budget_exhausted: bool,
    pub meters: Vec<EntityMeter>,
    /// Handles whose configured meter bindings could not be observed.
    pub meter_errors: Vec<MeterError>,
    pub meter_budget_exhausted: bool,
    /// Immutable observations for this frame; applications move them to a handoff.
    pub transient_fx: fx::CueFrame,
}

impl Default for RenderFramePacket {
    fn default() -> Self {
        Self {
            frame: 0,
            observer: None,
            fog: None,
            radar_enabled: true,
            entities: Vec::new(),
            resources: Default::default(),
            fields: Default::default(),
            aim_intents: Default::default(),
            sensor_contacts: Default::default(),
            sensor_budget_exhausted: false,
            meters: Vec::new(),
            meter_errors: Vec::new(),
            meter_budget_exhausted: false,
            transient_fx: Default::default(),
        }
    }
}
