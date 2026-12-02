// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! On-demand authoring observations outside the normal render frame packet.
use crate::Handle;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceSubject {
    Entity(Handle),
    House(u32),
    Alliance(u32),
    Side(u32),
    Global,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TraceRecord<Event> {
    pub frame: u64,
    pub bucket: Option<u32>,
    pub subject: Option<TraceSubject>,
    pub source: Option<Handle>,
    pub target: Option<Handle>,
    pub event: Event,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntityInspection<Modifier> {
    pub entity: Handle,
    pub template: u32,
    pub house: u32,
    pub tags: Vec<u32>,
    pub counters: Vec<(u32, i64)>,
    pub statuses: Vec<u32>,
    pub modifiers_q32: [(Modifier, i64); 7],
}
