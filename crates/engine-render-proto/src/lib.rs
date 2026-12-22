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

/// Current and maximum logical health, in the rule's native integer units.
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entity {
    pub handle: Handle,
    pub x: i64,
    pub y: i64,
    pub z: i64,
    pub layer: Layer,
    pub surface_id: u16,
    pub facing: u16,
    pub house: u32,
    /// Logical template ID for client presentation rules.
    pub template_id: u32,
    /// True while this blueprint awaits placement.
    pub blueprint_pending: bool,
    pub health: Option<Gauge>,
    /// None until independent turret facing is supported by the simulation.
    pub turret_facing: Option<u16>,
    /// Observation-local discontinuity counter, scoped to the complete handle.
    pub teleport_seq: Option<u64>,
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
            meters: Vec::new(),
            meter_errors: Vec::new(),
            meter_budget_exhausted: false,
            transient_fx: Default::default(),
        }
    }
}
