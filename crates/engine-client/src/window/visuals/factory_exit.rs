// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Short, observer-local handoff between the producer and the live unit.
use super::*;

#[derive(Clone)]
struct Exit {
    factory: Handle,
    product: u32,
    start: u64,
    ticks: u64,
    bias: i16,
    origin: [i64; 3],
}

#[derive(Clone, Default)]
pub(super) struct Exits {
    units: BTreeMap<Handle, Exit>,
    open: BTreeMap<Handle, u32>,
    closing: BTreeMap<Handle, (u64, u32)>,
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
            && self.closing.is_empty()
            && !cues
                .iter()
                .any(|c| matches!(c.kind, CueKind::UnitProduced { .. }))
        {
            return;
        }
        // Only index handles referenced by a visible exit. Neither the producer
        // nor the product may survive a fog transition through this cache.
        let mut visible = BTreeMap::new();
        for &factory in self.closing.keys() {
            visible.insert(factory, None);
        }
        for (&unit, exit) in &self.units {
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
                && let Some(slot) = visible.get_mut(&entity.handle)
            {
                *slot = Some(entity);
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
                if exit.door_ticks > 0 {
                    self.closing.insert(
                        factory,
                        (
                            frame
                                .frame
                                .saturating_add(ticks + u64::from(exit.door_ticks)),
                            template,
                        ),
                    );
                }
                self.units.insert(
                    entity,
                    Exit {
                        factory,
                        product: template,
                        start: cue.frame,
                        ticks,
                        origin,
                        bias: exit.depth_bias,
                    },
                );
            }
        }
        self.closing
            .retain(|factory, (until, _)| frame.frame < *until && visible[factory].is_some());
        self.open.extend(
            self.closing
                .iter()
                .map(|(&factory, &(_, product))| (factory, product)),
        );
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
        let elapsed = now.saturating_sub(exit.start).min(exit.ticks);
        let mut result = *entity;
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
        f32::from(exit.bias) * remaining as f32 / exit.ticks as f32
    }

    // The cast owns the actual release phase, including blocked exits.
    pub(super) fn opening(
        &mut self,
        host: Option<&SessionHost>,
        frame: &RenderFramePacket,
        config: Option<&VisualConfig>,
    ) {
        let (Some(host), Some(config)) = (host, config) else {
            return;
        };
        for factory in &frame.entities {
            if factory.blueprint_pending
                || frame.observer.is_some_and(|owner| owner != factory.house)
            {
                continue;
            }
            if config
                .definition(factory.template_id)
                .and_then(|def| def.factory_exit)
                .is_some_and(|exit| exit.door_ticks > 0)
                && let Some(id) = engine_sim::EntityId::from_wire(factory.handle.0)
                && let Some(template) = host.sim().releasing_product(id)
            {
                self.open.insert(factory.handle, template.0);
            }
        }
    }
}
