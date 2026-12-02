// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional presentation observations; never authoritative simulation state.
use super::{EntityId, Position, Sim, SimFixed, SlotHandle, SpatialPose};
use engine_schema::{AbilityId, TemplateId, WeaponSlotId};

/// Maximum observations retained for one frame; later observations are counted.
pub const MAX_PRESENTATION_EVENTS_PER_FRAME: usize = 65_536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresentationEvent {
    WeaponFired {
        source: EntityId,
        source_template: TemplateId,
        weapon_slot: WeaponSlotId,
        weapon_index: u32,
        ability: AbilityId,
        source_pose: SpatialPose,
        facing: u16,
        target: Option<EntityId>,
        aim: SpatialPose,
    },
    ProjectileLaunched {
        projectile: EntityId,
        template: TemplateId,
        source: EntityId,
        source_pose: SpatialPose,
        source_facing: u16,
        target: Option<EntityId>,
        pose: SpatialPose,
        aim: Position,
        aim_z: SimFixed,
    },
    ProjectileArrived {
        projectile: EntityId,
        template: TemplateId,
        pose: SpatialPose,
        target: Option<EntityId>,
    },
    EntityDestroyed {
        entity: EntityId,
        template: TemplateId,
        pose: Option<SpatialPose>,
    },
    DamageApplied {
        entity: EntityId,
        template: TemplateId,
        pose: Option<SpatialPose>,
    },
    UnitProduced {
        entity: EntityId,
        template: TemplateId,
        pose: SpatialPose,
        factory: EntityId,
    },
    BlueprintPlaced {
        entity: EntityId,
        template: TemplateId,
        pose: SpatialPose,
    },
}

#[derive(Default)]
pub(super) struct PresentationCapture {
    events: Vec<PresentationEvent>,
    dropped: usize,
    teleports: Vec<Option<(u32, u64)>>,
}

impl PresentationCapture {
    pub(super) fn begin_frame(&mut self) {
        self.events.clear();
        self.dropped = 0;
    }

    fn record(&mut self, event: PresentationEvent) {
        if self.events.len() < MAX_PRESENTATION_EVENTS_PER_FRAME {
            self.events.push(event);
        } else {
            self.dropped = self.dropped.saturating_add(1);
        }
    }

    fn teleport(&mut self, entity: SlotHandle) {
        let index = entity.slot as usize;
        if self.teleports.len() <= index {
            self.teleports.resize(index + 1, None);
        }
        let value = &mut self.teleports[index];
        let next = match *value {
            Some((generation, sequence)) if generation == entity.generation => {
                sequence.saturating_add(1)
            }
            _ => 1,
        };
        *value = Some((entity.generation, next));
    }
}

impl Sim {
    /// Start a fresh observation epoch, or discard all observation state.
    /// Disabling and reenabling resets teleport sequences and requires clients
    /// to discard their previous interpolation cache.
    pub fn set_presentation_enabled(&mut self, enabled: bool) {
        if !enabled {
            self.presentation = None;
        } else if self.presentation.is_none() {
            self.presentation = Some(PresentationCapture::default());
        }
    }

    /// Observations from the latest successful frame, in stable commit order.
    /// A failed frame clears observations before the simulation halts.
    /// A successful weapon dispatch is recorded after any nested observations.
    pub fn presentation_events(&self) -> &[PresentationEvent] {
        self.presentation
            .as_ref()
            .map_or(&[], |capture| capture.events.as_slice())
    }

    /// Number of observations dropped after the current frame reached its cap.
    pub fn presentation_dropped(&self) -> usize {
        self.presentation
            .as_ref()
            .map_or(0, |capture| capture.dropped)
    }

    /// Observation-only discontinuity counter. Returns None when disabled or
    /// when the opaque entity ID is stale; new live generations start at zero.
    pub fn teleport_seq(&self, entity: EntityId) -> Option<u64> {
        let entity = self.registry.get(entity)?;
        if !self.is_alive_slot(entity) {
            return None;
        }
        self.teleport_seq_slot(entity)
    }

    pub(super) fn teleport_seq_slot(&self, entity: SlotHandle) -> Option<u64> {
        let capture = self.presentation.as_ref()?;
        Some(
            capture
                .teleports
                .get(entity.slot as usize)
                .copied()
                .flatten()
                .filter(|&(generation, _)| generation == entity.generation)
                .map_or(0, |(_, sequence)| sequence),
        )
    }

    pub(super) fn record_presentation(&mut self, event: PresentationEvent) {
        if let Some(capture) = &mut self.presentation {
            capture.record(event);
        }
    }

    /// Called only after a logical destruction or HP loss has committed.
    pub(super) fn presentation_entity_event(&mut self, entity: SlotHandle, destroyed: bool) {
        if let Some(event) = self.capture_presentation_entity_event(entity, destroyed) {
            self.record_presentation(event);
        }
    }

    /// Capture before topology teardown; emission can follow recursive cleanup.
    pub(super) fn capture_presentation_entity_event(
        &self,
        entity: SlotHandle,
        destroyed: bool,
    ) -> Option<PresentationEvent> {
        self.presentation.as_ref()?;
        let entity_id = self.registry.id(entity).expect("live observed entity");
        let template = self.entities.templates[entity.slot as usize];
        let pose = self.spatial_pose_slot(entity);
        Some(if destroyed {
            PresentationEvent::EntityDestroyed {
                entity: entity_id,
                template,
                pose,
            }
        } else {
            PresentationEvent::DamageApplied {
                entity: entity_id,
                template,
                pose,
            }
        })
    }

    pub(super) fn presentation_teleport(&mut self, entity: SlotHandle) {
        if let Some(capture) = &mut self.presentation {
            capture.teleport(entity);
        }
    }
}

#[cfg(test)]
mod tests;
