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
    origin: [i64; 3],
}

#[derive(Clone, Default)]
pub(super) struct Exits {
    units: BTreeMap<Handle, Exit>,
    open: BTreeSet<Handle>,
}

impl Exits {
    pub(super) fn observe(
        &mut self,
        config: &VisualConfig,
        frame: &RenderFramePacket,
        cues: &[Cue],
    ) {
        if self.units.is_empty()
            && !cues
                .iter()
                .any(|c| matches!(c.kind, CueKind::UnitProduced { .. }))
        {
            return;
        }
        // Only index handles referenced by a visible exit. Neither the producer
        // nor the product may survive a fog transition through this cache.
        let mut visible = BTreeMap::new();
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
                && let Some(producer) = visible[&factory]
                && let Some([x, y, ticks]) = config
                    .definition(producer.template_id)
                    .and_then(|d| d.factory_exit)
            {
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
                        ticks: ticks as u64,
                        origin,
                    },
                );
            }
        }
        self.open.clear();
        self.units.retain(|unit, exit| {
            if frame.frame.saturating_sub(exit.start) < exit.ticks
                && visible[&exit.factory].is_some()
                && visible[unit].is_some_and(|e| e.template_id == exit.product)
            {
                self.open.insert(exit.factory);
                true
            } else {
                false
            }
        });
    }

    pub(super) fn unloading(&self, factory: Handle) -> bool {
        self.open.contains(&factory)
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
}
