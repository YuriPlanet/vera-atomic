// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Layer clocks start only on an observed shot. The simulation owns the
//! actual ready tick, including modifiers, shared keys and short burst delays.
#[cfg(test)]
mod tests;

use super::{Entity, Handle, SessionHost, Slots, VisualConfig};
use engine_render_proto::Identity;
use engine_schema::AbilityId;

#[derive(Clone, Copy)]
pub(super) struct Release {
    template: u32,
    observed: Option<(Identity, u64)>,
    ability: AbilityId,
    start: u64,
    pub(super) epoch: u64,
}

impl Slots {
    pub(super) fn copy_releases(
        &mut self,
        previous: &Self,
        old: &VisualConfig,
        new: &VisualConfig,
    ) {
        self.rearm
            .extend(previous.rearm.iter().filter_map(|(&handle, &release)| {
                let id = release.template;
                (old.layers(id) == new.layers(id)).then_some((handle, release))
            }));
    }

    pub(super) fn record_release(
        &mut self,
        config: Option<&VisualConfig>,
        handle: Handle,
        template: u32,
        ability: u32,
        start: u64,
    ) {
        let ability = AbilityId(ability);
        let Some(cfg) = config else { return };
        if !cfg.layers(template).iter().any(|layer| {
            layer
                .state
                .rearm
                .as_ref()
                .is_some_and(|s| s.watches(ability))
        }) {
            return;
        }
        self.rearm.insert(
            handle,
            Release {
                template,
                observed: None,
                ability,
                start,
                // A release is kept only if select() sees its identified owner.
                epoch: self.epoch.wrapping_sub(1),
            },
        );
    }

    pub(super) fn release_progress(
        &mut self,
        entity: &Entity,
        host: Option<&SessionHost>,
    ) -> Option<(AbilityId, u64, u64)> {
        let release = self.rearm.get_mut(&entity.handle)?;
        let (now, _) = self.event_frame?;
        let sim = host?.sim();
        if entity.blueprint_pending
            || !entity.identity.identified()
            || release.template != entity.template_id
            || now != sim.frame()
            || now < release.start
        {
            return None;
        }
        let id = engine_sim::EntityId::from_wire(entity.handle.0)?;
        if sim.template(id)?.0 != release.template {
            return None;
        }
        let due = sim.ability_cooldown_until(id, release.ability)?;
        // Never infer a fresh release from an unrelated change to a shared key.
        if release
            .observed
            .is_some_and(|seen| seen != (entity.identity, due))
            || due <= now
        {
            return None;
        }
        release.observed = Some((entity.identity, due));
        release.epoch = self.epoch;
        Some((release.ability, due - now, due - release.start))
    }
}
