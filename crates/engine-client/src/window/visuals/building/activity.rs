// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! One observed transition starts all the matching health variants.
//! The usual slot priority and pause-aware layer clocks own the actual frames.
use super::*;
use engine_schema::{TagId, UiBindingId};
use engine_sim::ScopeTarget;

#[derive(Clone, Copy)]
pub(super) struct Work {
    pub template: u32,
    pub epoch: u64,
    owner: u32,
    frame: u64,
    active: bool,
    changed: bool,
    continuous: bool,
}

type Reports = [Option<(u64, u64, bool)>; engine_sim::MAX_PLAYERS as usize];

/// Each binding aggregates all its providers. Share that result across visible
/// hosts and health bands for this packet only.
#[derive(Clone, Default)]
pub(super) struct ReportsByBinding(Vec<(UiBindingId, Reports)>);

impl ReportsByBinding {
    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    fn remaining(
        &mut self,
        binding: UiBindingId,
        sim: &engine_sim::Sim,
        owner: u32,
    ) -> Option<u64> {
        let index = self
            .0
            .iter()
            .position(|(id, _)| *id == binding)
            .unwrap_or_else(|| {
                self.0.push((binding, sim.public_timers(binding)));
                self.0.len() - 1
            });
        self.0[index]
            .1
            .get(owner as usize)?
            .map(|(left, _, _)| left)
    }
}

impl Slots {
    fn service_active(
        &self,
        site: &Entity,
        sim: &engine_sim::Sim,
        tag: TagId,
        owned: bool,
    ) -> bool {
        // A single pulse may clear the tag and vacate the bay in the same
        // tick. Its owner already received this notice.
        let notified = owned
            && self.event_starts.contains(&(
                site.handle,
                Placement::Notice(tag),
                Some(site.template_id),
            ));
        notified
            || self
                .deliveries
                .parked
                .get(&site.handle)
                .is_some_and(|visitors| {
                    visitors
                        .iter()
                        .any(|&guest| sim.has_tag(ScopeTarget::Entity(guest), tag))
                })
    }

    /// None hides a layer. True resets its one-shot clock on this transition.
    pub(super) fn activity_trigger(
        &mut self,
        site: &Entity,
        host: Option<&SessionHost>,
        source: ActivitySource,
        edge: Option<bool>,
    ) -> Option<bool> {
        let owner = site.identity.known_house()?;
        let (frame, observer) = self.event_frame?;
        let sim = host?.sim();
        if sim.frame() != frame {
            return None;
        }
        let key = (site.handle, source);
        let previous = self
            .activities
            .get(&key)
            .copied()
            .filter(|s| s.owner == owner && s.template == site.template_id);
        let state = if let Some(current) = previous.filter(|s| s.epoch == self.epoch) {
            current
        } else {
            let active = if let Some(current) = previous.filter(|s| s.frame == frame) {
                current.active
            } else {
                match source {
                    ActivitySource::Service(tag) => {
                        self.service_active(site, sim, tag, observer == Some(owner))
                    }
                    ActivitySource::PublicTimer(binding, threshold) => {
                        self.reports.remaining(binding, sim, owner)? <= threshold
                    }
                }
            };
            let state = Work {
                template: site.template_id,
                epoch: self.epoch,
                owner,
                frame,
                active,
                changed: active != previous.is_some_and(|s| s.active),
                continuous: previous.is_some(),
            };
            self.activities.insert(key, state);
            state
        };
        match edge {
            None => state.active.then_some(false),
            // Seeing an already charged site for the first time does not
            // mean that the public timer just crossed its threshold.
            Some(_) if !state.continuous && matches!(source, ActivitySource::PublicTimer(..)) => {
                None
            }
            Some(true) => state.active.then_some(state.changed),
            Some(false) => (!state.active && state.continuous).then_some(state.changed),
        }
    }
}
