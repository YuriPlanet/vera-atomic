// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve an authorized channel through the same snapshot index as live aim.
//! A hidden target never falls back to its old position or an in-world pose.
use super::*;
use crate::session::SessionHost;
use engine_sim::{EntityId, HouseId};

use crate::visuals::BeamStyle;

pub(super) struct Channel {
    source: usize,
    ability: u32,
    target: Handle,
    center: [i64; 2],
    actions: Option<[Option<u8>; 2]>,
    style: BeamStyle,
}

impl Animation {
    pub(super) fn index_aims(
        &mut self,
        frame: &RenderFramePacket,
        host: Option<&SessionHost>,
        config: Option<&VisualConfig>,
    ) -> usize {
        self.targets.clear();
        self.aims.clear();
        let dropped = self.index_channels(frame, host, config);
        // Resolve only live entity orders, keyed by generation. Shots already
        // carry a committed bearing and cell orders need no entity lookup.
        for intent in frame.aim_intents.iter() {
            if let engine_render_proto::AimTarget::Entity(handle) = intent.target {
                self.targets.insert(handle, None);
            }
        }
        if !self.targets.is_empty() {
            for (index, entity) in frame.entities.iter().enumerate() {
                if let Some(target) = self.targets.get_mut(&entity.handle) {
                    *target = Some(index);
                }
            }
        }
        for intent in frame.aim_intents.iter() {
            let point = match intent.target {
                engine_render_proto::AimTarget::Entity(handle) => self
                    .targets
                    .get(&handle)
                    .copied()
                    .flatten()
                    .map(|i| [frame.entities[i].x, frame.entities[i].y]),
                engine_render_proto::AimTarget::Cell { x, y } => Some([
                    (i64::from(x) << 32) + (1_i64 << 31),
                    (i64::from(y) << 32) + (1_i64 << 31),
                ]),
                engine_render_proto::AimTarget::Surface { x, y, .. } => Some([x, y]),
            };
            if let Some(point) = point {
                self.aims.insert(intent.source, point);
            }
        }
        self.index_linked_poses(frame);
        dropped
    }

    fn index_channels(
        &mut self,
        frame: &RenderFramePacket,
        host: Option<&SessionHost>,
        config: Option<&VisualConfig>,
    ) -> usize {
        self.channels.clear();
        let (Some(host), Some(config)) = (host, config) else {
            return 0;
        };
        let sim = host.sim();
        if !(sim.has_sustained() || sim.has_link_sources())
            || sim.frame() != frame.frame
            || frame
                .fog
                .as_ref()
                .is_some_and(|f| Some(f.observer) != frame.observer)
        {
            return 0;
        }
        let mut dropped = 0;
        let viewer = frame.observer.map(HouseId);
        let mut budget = engine_sim::MAX_UI_BUTTON_CONDITION_WORK;
        let mut push = |item: Channel| {
            if self.channels.len() >= super::super::MAX_ACTIVE_EFFECTS {
                dropped += 1;
            } else {
                self.targets.insert(item.target, None);
                self.channels.push(item);
            }
        };
        for (i, e) in frame.entities.iter().enumerate() {
            if !e.identity.identified()
                || e.blueprint_pending
                || config
                    .beam_bindings
                    .get(e.template_id as usize)
                    .is_none_or(|b| b.is_empty())
            {
                continue;
            }
            let Some(id) = EntityId::from_wire(e.handle.0) else {
                continue;
            };
            if let Some((skill, target)) = sim.sustained_target(viewer, id)
                && let Some(style) = config.fire_style(e.template_id, skill.0)
            {
                push(Channel {
                    source: i,
                    ability: skill.0,
                    target: Handle(target.to_wire()),
                    center: [0; 2],
                    actions: None,
                    style,
                });
            }
            for (ability, link, actions, style) in config.linked_styles(e.template_id) {
                let Some(target) = sim.shared_aim_target(viewer, id, link, &mut budget) else {
                    continue;
                };
                let Some((at, mid)) = sim
                    .position(target)
                    .zip(sim.footprint_center_position(target))
                else {
                    continue;
                };
                let center = [
                    mid.x.to_bits() - at.x.to_bits(),
                    mid.y.to_bits() - at.y.to_bits(),
                ];
                push(Channel {
                    source: i,
                    ability,
                    target: Handle(target.to_wire()),
                    center,
                    actions: Some(actions),
                    style,
                });
            }
        }
        dropped
    }
    /// Resolve display-only facing and optional held pose after the authorized
    /// frame index has checked both endpoints. Dropping a link leaves no timer.
    fn index_linked_poses(&mut self, frame: &RenderFramePacket) {
        self.linked_poses.clear();
        for item in &self.channels {
            let Some(actions) = item.actions else {
                continue;
            };
            let Some(index) = self.targets.get(&item.target).copied().flatten() else {
                continue;
            };
            let to = frame.entities[index];
            if !to.identity.identified() || to.blueprint_pending {
                continue;
            }
            let source = frame.entities[item.source].handle;
            self.aims
                .insert(source, [to.x + item.center[0], to.y + item.center[1]]);
            self.linked_poses.insert(source, actions);
        }
    }
    pub(in super::super) fn active_channels<'a>(
        &'a self,
        frame: &'a RenderFramePacket,
    ) -> impl Iterator<Item = (Entity, u32, Entity, BeamStyle)> + 'a {
        self.channels.iter().filter_map(|item| {
            let from = *frame.entities.get(item.source)?;
            let to = *frame
                .entities
                .get(self.targets.get(&item.target).copied().flatten()?)?;
            if !to.identity.identified() || to.blueprint_pending {
                return None;
            }
            let observed = |e: Entity| {
                self.visible(e.handle)
                    .filter(|p| p.observed_key() == e.observed_key())
                    .unwrap_or(e)
            };
            let mut to = observed(to);
            to.x += item.center[0];
            to.y += item.center[1];
            Some((observed(from), item.ability, to, item.style))
        })
    }
}
