// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Short, observer-local handoff between the producer and the live unit.
use super::*;
use crate::window::visuals::transfer_phase;

#[derive(Clone)]
struct Exit {
    factory: Handle,
    product: u32,
    start: u64,
    ticks: u64,
    bias: i16,
    origin: [i64; 3],
    facing: Option<u16>,
}

#[derive(Clone, Default)]
pub(super) struct Exits {
    units: BTreeMap<Handle, Exit>,
    seated: BTreeMap<Handle, Exit>,
    open: BTreeMap<Handle, u32>,
    observed: BTreeMap<Handle, u32>,
    // Closed hosts hide their occupant. Once open they draw the occupant
    // in their own depth band until handoff, even across altitude thresholds.
    pub(super) occupants: BTreeMap<Handle, Option<crate::sprite::DisplayBand>>,
}

impl Exits {
    pub(super) fn observe(
        &mut self,
        config: &VisualConfig,
        frame: &RenderFramePacket,
        cues: &[Cue],
    ) {
        self.open.clear();
        if self.units.is_empty()
            && self.seated.is_empty()
            && !cues
                .iter()
                .any(|c| matches!(c.kind, CueKind::UnitProduced { .. }))
        {
            return;
        }
        // Only index handles referenced by a visible exit. Neither the producer
        // nor the product may survive a fog transition through this cache.
        let mut visible = BTreeMap::new();
        for (&unit, exit) in self.units.iter().chain(&self.seated) {
            visible.insert(unit, None);
            visible.insert(exit.factory, None);
        }
        for cue in cues {
            if let CueKind::UnitProduced {
                entity, factory, ..
            } = cue.kind
            {
                visible.insert(entity, None);
                visible.insert(factory, None);
            }
        }
        for entity in &frame.entities {
            if !entity.blueprint_pending
                && entity.identity.identified()
                && let Some(slot) = visible.get_mut(&entity.handle)
            {
                *slot = Some(entity);
            }
        }
        // A release is visible only when both handles survive and the guest
        // returns to world space under the same observer on the next frame.
        for (unit, mut exit) in std::mem::take(&mut self.seated) {
            if frame.frame == exit.start.saturating_add(1)
                && let (Some(host), Some(guest)) = (visible[&exit.factory], visible[&unit])
                && host.identity.known_house() == guest.identity.known_house()
                && guest.template_id == exit.product
            {
                exit.start = frame.frame;
                self.units.insert(unit, exit);
            }
        }
        for cue in cues {
            if let CueKind::UnitProduced {
                entity,
                template,
                factory,
                ..
            } = cue.kind
                && cue.frame == frame.frame
                && visible[&entity].is_some_and(|child| child.template_id == template)
                && let Some(producer) = visible[&factory]
                && let Some(def) = config.definition(producer.template_id)
                && let Some(exit) = def.factory_exit
            {
                let [x, y] = exit.offset;
                let ticks = u64::from(exit.ticks);
                let origin = [
                    producer.x.saturating_add(i64::from(x) << 24),
                    producer.y.saturating_add(i64::from(y) << 24),
                    producer.z,
                ];
                self.units.insert(
                    entity,
                    Exit {
                        factory,
                        product: template,
                        start: cue.frame,
                        ticks,
                        origin,
                        bias: exit.depth_bias,
                        facing: None,
                    },
                );
            }
        }
        self.units.retain(|unit, exit| {
            if frame.frame.saturating_sub(exit.start) < exit.ticks
                && visible[&exit.factory].is_some()
                && visible[unit].is_some_and(|e| e.template_id == exit.product)
            {
                self.open.entry(exit.factory).or_insert(exit.product);
                true
            } else {
                false
            }
        });
    }

    pub(super) fn unloading(&self, factory: Handle) -> Option<u32> {
        self.open.get(&factory).copied()
    }

    pub(super) fn pose(&self, entity: &Entity, now: u64) -> Option<Entity> {
        let exit = self.units.get(&entity.handle)?;
        let mut elapsed = now.saturating_sub(exit.start).min(exit.ticks);
        let mut result = *entity;
        if let Some(yaw) = exit.facing {
            let (travel, facing) = transfer_phase(
                exit.origin,
                [entity.x, entity.y, entity.z],
                yaw,
                entity.facing,
                elapsed as f32 / exit.ticks as f32,
            );
            result.facing = facing;
            elapsed = (travel * exit.ticks as f32).round() as u64;
        }
        for (part, origin) in [&mut result.x, &mut result.y, &mut result.z]
            .into_iter()
            .zip(exit.origin)
        {
            *part = ((i128::from(origin) * i128::from(exit.ticks - elapsed)
                + i128::from(*part) * i128::from(elapsed))
                / i128::from(exit.ticks)) as i64;
        }
        Some(result)
    }
    pub(super) fn exit_depth(&self, handle: Handle, now: u64) -> f32 {
        let Some(exit) = self.units.get(&handle) else {
            return 0.;
        };
        let remaining = exit.ticks.saturating_sub(now.saturating_sub(exit.start));
        // A seated hull traverses the raised pad before clearing the host.
        // Keep its seat depth through the drive, unwind while aligned outside.
        let remaining = if exit.facing.is_some() {
            (remaining * 4).min(exit.ticks)
        } else {
            remaining
        };
        f32::from(exit.bias) * remaining as f32 / exit.ticks as f32
    }

    // The host draws the product only once the unloading mission begins.
    pub(super) fn opening(
        &mut self,
        host: Option<&SessionHost>,
        frame: &RenderFramePacket,
        config: Option<&VisualConfig>,
    ) {
        self.occupants.clear();
        let previous = std::mem::take(&mut self.observed);
        let mut pending = BTreeMap::new();
        let (Some(host), Some(config)) = (host, config) else {
            return;
        };
        for factory in &frame.entities {
            if factory.blueprint_pending || !factory.identity.identified() {
                continue;
            }
            let controlled = frame
                .observer
                .is_none_or(|owner| factory.identity.controlled_by(owner));
            if config
                .layers(factory.template_id)
                .iter()
                .any(|layer| layer.state.unloading.is_some())
                && let Some(id) = engine_sim::EntityId::from_wire(factory.handle.0)
            {
                let child = host.sim().exit_product(id);
                let band = config
                    .definition(factory.template_id)
                    .and_then(|def| def.display_layer)
                    .unwrap_or_default();
                if let Some(template) = host.sim().releasing_product(id) {
                    if controlled || previous.get(&factory.handle) == Some(&template.0) {
                        if let Some(child) = child {
                            self.occupants.insert(Handle(child.to_wire()), Some(band));
                        }
                        self.observed.insert(factory.handle, template.0);
                        self.open.insert(factory.handle, template.0);
                    } else if let Some(child) = child {
                        pending.insert(Handle(child.to_wire()), (factory.handle, template.0, band));
                    }
                } else if let Some(child) = child {
                    self.occupants.insert(Handle(child.to_wire()), None);
                }
            }
            if !controlled {
                continue;
            }
            if let Some(seat) = config
                .definition(factory.template_id)
                .and_then(|def| def.seat)
                && seat.exit_ticks > 0
                && let Some(id) = engine_sim::EntityId::from_wire(factory.handle.0)
                && let Some(child) = host.sim().seat_handle(id, 0)
                && let Some((template, heading, _)) = host.sim().seat_pose(id, 0)
            {
                let xyz = [factory.x, factory.y, factory.z];
                self.seated.insert(
                    Handle(child.to_wire()),
                    Exit {
                        factory: factory.handle,
                        product: template.0,
                        start: frame.frame,
                        ticks: u64::from(seat.exit_ticks),
                        bias: seat.offset[3] as i16,
                        origin: std::array::from_fn(|i| {
                            xyz[i].saturating_add(i64::from(seat.offset[i]) << 24)
                        }),
                        facing: Some(seat.facing.unwrap_or(heading)),
                    },
                );
            }
        }
        // Remote observers must see both identified entities. Retain only
        // the authorized layer while this same visible door stays open.
        if !pending.is_empty() {
            for unit in &frame.entities {
                if let Some(&(host, template, band)) = pending.get(&unit.handle)
                    && unit.identity.identified()
                    && unit.template_id == template
                {
                    self.occupants.insert(unit.handle, Some(band));
                    self.observed.insert(host, template);
                    self.open.insert(host, template);
                }
            }
        }
    }
}
