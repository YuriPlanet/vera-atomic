// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Compact read-only UI observations for a single trusted House.
use crate::{EntityMeter, Gauge, Handle};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CounterValue {
    pub counter: u32,
    pub value: i64,
    pub min: i64,
    pub max: i64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub whole: u64,
    pub fraction_q32: u32,
    pub total: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueKey {
    Entity { entity: Handle, manager: u32 },
    House { manager: u32 },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// WaitingExit means a previous output attempt failed and is awaiting retry.
pub enum ProductionPhase {
    Queued,
    Charging,
    Paused,
    Ready,
    WaitingExit,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProductionOrder {
    pub held: bool,
    pub waiting_for_funds: bool,
    pub id: u64,
    pub ability: u32,
    pub progress: Option<Progress>,
    pub phase: ProductionPhase,
    pub assigned: Option<bool>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProductionQueue {
    pub key: QueueKey,
    pub capacity: u16,
    pub orders: Vec<ProductionOrder>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbilityPhase {
    Idle,
    Cooldown,
    Charging,
    WaitingTarget,
    Ready,
    Resolving,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbilityTarget {
    Entity(Handle),
    Cell {
        x: i32,
        y: i32,
    },
    Surface {
        cell_x: i32,
        cell_y: i32,
        surface_id: u16,
        x: i64,
        y: i64,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ability {
    pub ability: u32,
    pub upfront_affordable: bool,
    pub cast: Option<u64>,
    pub phase: AbilityPhase,
    pub progress: Option<Progress>,
    pub stage: Option<u16>,
    pub attempt: Option<u16>,
    pub selected: Option<AbilityTarget>,
    pub cooldown_until: Option<u64>,
    pub waiting_for_funds: bool,
    pub suspended: bool,
    /// Explicit hold when the caster is spatial; None means hold is unknown.
    pub held: Option<bool>,
    pub zero_speed: bool,
    pub busy: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BindingError {
    pub binding: u32,
    pub invalid_reference: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusRemaining {
    pub status: u32,
    pub remaining: u64,
    pub total: u64,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectedEntity {
    pub entity: Handle,
    pub template: u32,
    pub health: Option<Gauge>,
    pub bindings: Vec<EntityMeter>,
    pub binding_errors: Vec<BindingError>,
    pub abilities: Vec<Ability>,
    pub statuses: Vec<StatusRemaining>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonValue {
    Known { visible: bool, enabled: bool },
    Unsupported,
    BudgetExceeded,
    InvalidReference,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Button {
    pub id: u32,
    pub sort_weight: Option<i64>,
    pub value: ButtonValue,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiBindingPacket {
    pub frame: u64,
    pub observer: u32,
    pub resources: Vec<CounterValue>,
    pub selected: Vec<SelectedEntity>,
    pub queues: Vec<ProductionQueue>,
    pub buttons: Vec<Button>,
    pub binding_budget_exhausted: bool,
}
