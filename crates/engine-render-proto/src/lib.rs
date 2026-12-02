// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only presentation data. Positions, including absolute world z, are signed
//! Q32.32 world-cell coordinates; one terrain height level is 13/32 of a cell.
#![forbid(unsafe_code)]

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
    pub appearance: Option<u32>,
    /// Logical template ID for client presentation rules.
    pub template_id: u32,
    /// True while this blueprint awaits placement.
    pub blueprint_pending: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RenderFramePacket {
    pub frame: u64,
    pub entities: Vec<Entity>,
}
