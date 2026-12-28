// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A single observed transition starts all the matching health variants.
//! The usual slot priority and pause-aware layer clocks own the actual frames.
use super::*;
use engine_schema::TagId;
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

impl Slots {
    /// None hides a layer. True resets its one-shot clock on this transition.
    pub(super) fn service_trigger(
        &mut self,
        site: &Entity,
        host: Option<&SessionHost>,
        tag: TagId,
        edge: Option<bool>,
    ) -> Option<bool> {
        let owner = site.identity.known_house()?;
        let (frame, observer) = self.event_frame?;
        let sim = host?.sim();
        if sim.frame() != frame {
            return None;
        }
        let key = (site.handle, tag);
        let previous = self
            .service_work
            .get(&key)
            .copied()
            .filter(|s| s.owner == owner && s.template == site.template_id);
        let state = if let Some(current) = previous.filter(|s| s.epoch == self.epoch) {
            current
        } else {
            let active = previous.filter(|s| s.frame == frame).map_or_else(
                || {
                    // A single pulse may clear the tag and vacate the bay in
                    // the same tick. Its owner already received this notice.
                    let notified = observer == Some(owner)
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
                },
                |s| s.active,
            );
            let state = Work {
                template: site.template_id,
                epoch: self.epoch,
                owner,
                frame,
                active,
                changed: active != previous.is_some_and(|s| s.active),
                continuous: previous.is_some(),
            };
            self.service_work.insert(key, state);
            state
        };
        match edge {
            None => state.active.then_some(false),
            Some(true) => state.active.then_some(state.changed),
            Some(false) => (!state.active && state.continuous).then_some(state.changed),
        }
    }
}
