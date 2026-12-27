// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Revalidate the same target after a paid action. A channel has no payment,
//! target acquisition, or cooldown clock of its own.
use super::super::{Section, parse::Reader};
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SustainDef {
    pub area: SearchAreaId,
    pub key: Option<AbilityId>,
    pub period: u32,
}

impl SustainDef {
    pub(crate) fn read(r: &mut Reader<'_>, s: &Section) -> Option<Self> {
        let area = r.optional("Sustain.Area");
        let key = r.optional("Sustain.Key");
        let period = r.optional("Sustain.Period");
        if !s.fields.contains_key("Sustain.Area") {
            for k in ["Sustain.Period", "Sustain.Key"] {
                if let Some(field) = s.fields.get(k) {
                    r.report(field, "Sustain.Period and Sustain.Key require Sustain.Area");
                }
            }
        }
        Some(Self {
            area: area?,
            key,
            period: period.unwrap_or(1),
        })
    }
}

impl TypedTables {
    pub(crate) fn validate_sustains(&self) -> Result<(), (&'static str, usize, &'static str)> {
        let mut listeners = vec![false; self.abilities.len()];
        for (i, event) in self.events.iter().enumerate() {
            let EventOp::Sustain(id) = event.event else {
                continue;
            };
            let index = id.0 as usize;
            if self
                .abilities
                .get(index)
                .and_then(|a| a.activation.sustain)
                .is_none()
            {
                return Err(("Event", i, "OnSustain requires a sustained ability"));
            }
            if !event.global && event.templates.is_empty() {
                return Err(("Event", i, "OnSustain must be subscribed"));
            }
            event
                .validate_event_bindings(self, None)
                .map_err(|msg| ("Event", i, msg))?;
            listeners[index] = true;
        }
        for (i, ability) in self.abilities.iter().enumerate() {
            let Some(channel) = ability.activation.sustain else {
                continue;
            };
            if ability.search_area.is_none()
                || ability.activation.subject != AbilitySubject::Entity
                || ability.queue_manager.is_some()
                || ability.produce_entity.is_some()
                || !ability.cast_steps.is_empty()
                || ability.burst != 1
                || ability.effects.is_empty()
            {
                return Err((
                    "Ability",
                    i,
                    "Sustain.Area requires one entity-targeted shot with Effects, without a queue, product or CastSteps",
                ));
            }
            if channel.period == 0 || self.search_areas.get(channel.area.0 as usize).is_none() {
                return Err((
                    "Ability",
                    i,
                    "Sustain needs a valid area and positive period",
                ));
            }
            if channel.key.is_some_and(|key| {
                self.abilities
                    .get(key.0 as usize)
                    .and_then(|d| d.activation.sustain)
                    .is_none_or(|other| other.key.is_some())
            }) {
                return Err((
                    "Ability",
                    i,
                    "Sustain.Key requires a sustained ability without another key",
                ));
            }
            if !listeners[i] {
                return Err((
                    "Ability",
                    i,
                    "Sustain.Area requires a matching OnSustain subscription",
                ));
            }
        }
        Ok(())
    }
}
