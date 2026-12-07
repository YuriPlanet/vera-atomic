// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{
    AbilityId, CastStepId, CellPlacementId, Component, ConditionOp, EffectId, EffectOp, EventId,
    EventOp, StatusId, TileResourceId,
};
use std::fmt;

use crate::{CounterId, TemplateId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeUnsupported {
    Pathfinding,
    FogOfWar,
    Event(EventId),
    Counter(CounterId),
    Entity(TemplateId),
    Status(StatusId),
    TileResource(TileResourceId),
    CellPlacement(CellPlacementId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeUnsupportedReason {
    Field(&'static str),
    Component(Component),
    Ability(AbilityId, &'static str),
    Trigger(EventOp),
    Condition(ConditionOp),
    Effect(RuntimeUnsupportedEffect),
    AbilityEffect(AbilityId, AbilityEffectSite, RuntimeUnsupportedEffect),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbilityEffectSite {
    Effects,
    CastStep(CastStepId),
    EjectEffect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeUnsupportedEffect {
    Operation {
        operation: EffectOp,
        named: Option<EffectId>,
    },
    Graph(EffectId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RuntimeUnsupportedDetail {
    pub subject: RuntimeUnsupported,
    /// The explicit event referenced by a status, when the rejection came from that event.
    pub referenced_event: Option<EventId>,
    pub reason: RuntimeUnsupportedReason,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InitError {
    /// Stable list of affected definitions for callers that group errors by ID.
    pub unsupported_operations: Vec<RuntimeUnsupported>,
    pub details: Vec<RuntimeUnsupportedDetail>,
    pub player_limit_exceeded: bool,
    pub navigation: Option<crate::NavigationInitError>,
}

impl InitError {
    pub(crate) fn reject(
        &mut self,
        subject: RuntimeUnsupported,
        referenced_event: Option<EventId>,
        reason: RuntimeUnsupportedReason,
    ) {
        if referenced_event.is_none() || !self.unsupported_operations.contains(&subject) {
            self.unsupported_operations.push(subject);
        }
        self.details.push(RuntimeUnsupportedDetail {
            subject,
            referenced_event,
            reason,
        });
    }
}

impl fmt::Display for InitError {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.player_limit_exceeded {
            return write!(
                output,
                "simulation supports at most {} player slots",
                crate::MAX_PLAYERS
            );
        }
        if let Some(navigation) = self.navigation {
            return write!(output, "navigation initialization failed: {navigation:?}");
        }
        for (index, detail) in self.details.iter().enumerate() {
            if index != 0 {
                writeln!(output)?;
            }
            write!(output, "{:?}", detail.subject)?;
            if let Some(event) = detail.referenced_event {
                write!(output, " via event {}", event.0)?;
            }
            match detail.reason {
                RuntimeUnsupportedReason::Field(field) => {
                    write!(output, " has unsupported {field}")?
                }
                RuntimeUnsupportedReason::Component(component) => {
                    write!(output, " cannot mount component {component:?}")?
                }
                RuntimeUnsupportedReason::Ability(ability, field) => write!(
                    output,
                    " mounts ability {} with unsupported {field}",
                    ability.0
                )?,
                RuntimeUnsupportedReason::Trigger(event) => {
                    write!(output, " cannot use trigger {event:?}")?
                }
                RuntimeUnsupportedReason::Condition(condition) => {
                    write!(output, " cannot evaluate condition {condition:?}")?
                }
                RuntimeUnsupportedReason::Effect(effect) => write!(output, " {effect}")?,
                RuntimeUnsupportedReason::AbilityEffect(ability, site, effect) => {
                    write!(
                        output,
                        " mounts ability {} whose {site:?} {effect}",
                        ability.0
                    )?;
                }
            }
        }
        Ok(())
    }
}

impl std::error::Error for InitError {}

impl fmt::Display for RuntimeUnsupportedEffect {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Operation { operation, named } => {
                write!(output, "cannot execute {operation:?}")?;
                if let Some(effect) = named {
                    write!(output, " from named effect {}", effect.0)?;
                }
                Ok(())
            }
            Self::Graph(effect) => write!(
                output,
                "has unsupported nesting or reference depth at effect {}",
                effect.0
            ),
        }
    }
}
