// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Observer-local flashes share a deadline, measured in simulation ticks.
//! Never mutate the cached sprite, its depth, shadow, or picking geometry.
use super::SceneVisuals;
use crate::sprite::SpriteScene;
use crate::window::{controls::tactical::disclosed, sidebar::LOCAL_HOUSE};
use engine_render_proto::{Entity, Handle, ObservedKey, RenderFramePacket};
use std::collections::{BTreeSet, HashMap};

struct Flash {
    key: ObservedKey,
    until: u64,
    seen: bool,
}

#[derive(Default)]
pub(super) struct Flashes {
    active: HashMap<Handle, Flash>,
    selection: HashMap<Handle, ObservedKey>,
}

impl Flashes {
    pub(super) fn start(&mut self, e: &Entity, now: u64, duration: u16) {
        if duration == 0 {
            return;
        }
        let until = now.saturating_add(u64::from(duration));
        let existing = self.active.entry(e.handle).or_insert(Flash {
            key: e.observed_key(),
            until,
            seen: true,
        });
        existing.until = existing.until.max(until);
    }

    pub(super) fn observe(&mut self, frame: &RenderFramePacket) {
        if self.active.is_empty() {
            return;
        }
        for item in self.active.values_mut() {
            item.seen = false;
        }
        for e in &frame.entities {
            if let Some(item) = self.active.get_mut(&e.handle) {
                item.seen = e.observed_key() == item.key && !e.blueprint_pending;
            }
        }
        self.active
            .retain(|_, item| item.seen && item.until > frame.frame);
    }
}

impl SceneVisuals {
    pub(in crate::window) fn apply_flashes(
        &mut self,
        frame: &RenderFramePacket,
        selected: &BTreeSet<Handle>,
        enabled: bool,
        sprites: &mut SpriteScene,
    ) {
        let duration = self
            .config()
            .and_then(|c| c.tactical.as_ref())
            .filter(|_| enabled)
            .map_or(0, |s| s.selection_flash_ticks);
        let fx = &mut self.flashes;
        if duration == 0 || selected.is_empty() {
            fx.selection.clear();
        } else {
            fx.selection.retain(|h, _| selected.contains(h));
            if fx.selection.len() < selected.len() {
                for e in &frame.entities {
                    if selected.contains(&e.handle)
                        && e.identity.controlled_by(LOCAL_HOUSE.0)
                        && disclosed(frame, e)
                        && !self.hidden_entities.contains(&e.handle)
                        && fx.selection.insert(e.handle, e.observed_key()) != Some(e.observed_key())
                    {
                        fx.start(e, frame.frame, duration);
                    }
                }
            }
        }
        if fx.active.is_empty() {
            return;
        }
        for part in &mut sprites.instances {
            let Some(item) = fx.active.get(&part.entity) else {
                continue;
            };
            if (item.until.saturating_sub(frame.frame) & 2) == 0
                || part.frame.darken()
                || part.frame.unlit
                || part.frame.depth_only
            {
                continue;
            }
            // BuildingClass offsets the current light. TechnoClass uses fixed end values.
            let building = self
                .assets
                .as_ref()
                .and_then(|(cfg, _)| cfg.definition(item.key.template_id))
                .is_some_and(|def| def.has_building_depth());
            let intensity = &mut part.lighting[3];
            *intensity = match (building, *intensity > 1.5) {
                (true, true) => *intensity - 0.5,
                (true, false) => *intensity + 0.5,
                (false, true) => 0.5,
                (false, false) => 2.,
            };
        }
    }
}
