// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Continuous attachments and finite pulses use one observed actor and clip pool.
use super::*;
use engine_sim::{EntityId, Sim};

/// Occupancy is private. Even an identified enemy may only emit from public
/// anchors. A stale frame or replacement passenger cannot inherit an old pulse.
pub(super) fn member(
    frame: &RenderFramePacket,
    sim: Option<&Sim>,
    e: &Entity,
    index: usize,
) -> Option<EntityId> {
    let sim = sim?;
    let id = EntityId::from_wire(e.handle.0)?;
    if !e.identity.identified()
        || frame.frame != sim.frame()
        || frame.observer.is_some_and(|who| {
            e.identity.known_house() != Some(who) || sim.owner(id) != Some(engine_sim::HouseId(who))
        })
    {
        return None;
    }
    sim.seat_handle(id, index)
}

pub(super) fn current<'a>(frame: &RenderFramePacket, sim: Option<&'a Sim>) -> Option<&'a Sim> {
    sim.filter(|s| {
        s.frame() == frame.frame
            && frame
                .fog
                .as_ref()
                .is_none_or(|fog| Some(fog.observer) == frame.observer)
    })
}

pub(super) fn active(
    config: &VisualConfig,
    frame: &RenderFramePacket,
    sim: Option<&Sim>,
    binding: usize,
    entity: &Entity,
) -> bool {
    config.animations.bindings[binding]
        .status
        .is_none_or(|status| {
            entity.identity.identified()
                && !entity.blueprint_pending
                && sim
                    .zip(engine_sim::EntityId::from_wire(entity.handle.0))
                    .is_some_and(|(s, id)| {
                        s.status_visible_to(frame.observer.map(engine_sim::HouseId), id, status)
                    })
        })
}

impl Pool {
    pub(super) fn attach(
        &mut self,
        frame: &RenderFramePacket,
        sim: Option<&Sim>,
        config: &VisualConfig,
        advance: bool,
    ) -> usize {
        let defs = &config.animations;
        let has_named = defs
            .by_key
            .range((AnimationTrigger::Attached, 0)..=(AnimationTrigger::Attached, u32::MAX))
            .next()
            .is_some();
        if !has_named && defs.attached_status.is_empty() {
            return 0;
        }
        let mut attached: BTreeSet<_> = self
            .instances
            .iter()
            .filter_map(|item| {
                let key = item.attached?.binding;
                defs.bindings[key]
                    .pulse
                    .is_none()
                    .then_some((key, item.owner?.handle))
            })
            .collect();
        let now = frame.frame;
        let current = current(frame, sim);
        let mut dropped = 0;
        for entity in &frame.entities {
            let id = EntityId::from_wire(entity.handle.0);
            let named = defs
                .by_key
                .get(&(AnimationTrigger::Attached, entity.template_id))
                .into_iter()
                .flatten()
                .copied()
                .filter(|&key| active(config, frame, current, key, entity));
            let statuses = current
                .zip(id)
                .filter(|_| {
                    !defs.attached_status.is_empty()
                        && entity.identity.identified()
                        && !entity.blueprint_pending
                })
                .into_iter()
                .flat_map(|(s, id)| {
                    s.active_statuses(id).filter(move |&status| {
                        defs.attached_status.contains_key(&status)
                            && s.status_visible_to(
                                frame.observer.map(engine_sim::HouseId),
                                id,
                                status,
                            )
                    })
                })
                .filter_map(|status| defs.attached_status.get(&status))
                .flatten()
                .copied();
            for key in named.chain(statuses) {
                let binding = &defs.bindings[key];
                let base = [entity.x, entity.y, entity.z].map(|v| (v as f64 / CELL) as f32);
                let mut emit =
                    |offset: [f32; 3], seat: Option<(usize, EntityId)>, sequence: u64| {
                        if self.instances.len() >= MAX_ANIMATIONS {
                            dropped += 1;
                            return;
                        }
                        let clip = binding.clips[(entity.handle.0.wrapping_add(sequence)
                            % binding.clips.len() as u64)
                            as usize];
                        self.instances.push(Instance {
                            #[cfg(test)]
                            observed_binding: Some((key, entity.template_id)),
                            #[cfg(test)]
                            drawn: None,
                            phase: Default::default(),
                            clip,
                            start: now,
                            position: std::array::from_fn(|i| base[i] + offset[i]),
                            owner: Some(entity.observed_key()),
                            offset,
                            attached: Some(Attachment {
                                binding: key,
                                facing: entity.facing,
                                seat,
                            }),
                            until_healed: 0,
                            started: false,
                            marked: false,
                            sequence: sequence as u32,
                        });
                    };
                let Some(pulse) = binding.pulse else {
                    if attached.insert((key, entity.handle)) {
                        emit([0.; 3], None, 0);
                    }
                    continue;
                };
                if !advance {
                    continue;
                }
                let interval = u64::from(pulse.interval);
                let cycle = now / interval;
                if pulse.center
                    && now.is_multiple_of(interval)
                    && let Some(center) = current
                        .zip(id)
                        .and_then(|(s, id)| s.footprint_center_position(id))
                {
                    let xy =
                        [center.x.to_bits(), center.y.to_bits()].map(|q| (q as f64 / CELL) as f32);
                    emit([xy[0] - base[0], xy[1] - base[1], 0.], None, cycle);
                }
                if pulse.ports
                    && let Some(def) = config.definition(entity.template_id)
                {
                    for (index, &[x, y]) in def.fire_ports.iter().enumerate() {
                        if !now.wrapping_add(index as u64).is_multiple_of(interval) {
                            continue;
                        }
                        let Some(member) = member(frame, current, entity, index) else {
                            continue;
                        };
                        // Art offsets are relative to the corner of the first
                        // footprint cell, not to its center or the sprite crop.
                        let dx = x as f32 / (2. * crate::HALF_WIDTH);
                        let dy = y as f32 / (2. * crate::HALF_HEIGHT) - 0.5;
                        emit(
                            [dy + dx, dy - dx, 0.],
                            Some((index, member)),
                            cycle.wrapping_add(index as u64 + 1),
                        );
                    }
                }
            }
        }
        dropped
    }
}
