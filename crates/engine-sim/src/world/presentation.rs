// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Optional presentation observations; never authoritative simulation state.
mod feedback;
mod notices;
use super::{EntityId, Position, Sim, SimFixed, SlotHandle, SpatialPose};
use engine_schema::{AbilityId, TemplateId, WarheadId};
pub use feedback::{OperationFeedback, OperationPhase};
pub use notices::Notice;

/// Minimal location notice for a newly placed source of shared sight.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SiteAnnouncement {
    pub template: TemplateId,
    pub position: Position,
    pub z: SimFixed,
    pub allied: bool,
}

impl Sim {
    /// Only a committed and still live public site is disclosed. Do not publish
    /// its factory, handle, stock, owner or any other fields from the event.
    pub fn site_announcements(
        &self,
        observer: crate::HouseId,
    ) -> impl Iterator<Item = SiteAnnouncement> + '_ {
        self.presentation_events().iter().filter_map(move |event| {
            let &PresentationEvent::BlueprintPlaced {
                entity,
                template,
                pose,
                ..
            } = event
            else {
                return None;
            };
            if !self.rules.templates()[template.0 as usize].public_sight {
                return None;
            }
            let owner = self.owner(entity)?;
            (observer != owner).then_some(SiteAnnouncement {
                template,
                position: pose.position,
                z: pose.z,
                allied: self.houses_are_allied(observer, owner)?,
            })
        })
    }
}

/// Maximum observations retained for one frame; later observations are counted.
pub const MAX_PRESENTATION_EVENTS_PER_FRAME: usize = 65_536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChargePhase {
    Started,
    Ready,
    Interrupted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresentationEvent {
    /// Direct cast only. Never discloses a selected target, even on cancellation.
    Charge {
        source: EntityId,
        source_template: TemplateId,
        source_pose: SpatialPose,
        ability: AbilityId,
        phase: ChargePhase,
    },
    Assisted {
        facing: u16,
        source: EntityId,
        source_template: TemplateId,
        source_pose: SpatialPose,
        ability: AbilityId,
        receiver: EntityId,
        destination: SpatialPose,
    },
    Distributed {
        source: EntityId,
        source_template: TemplateId,
        ability: AbilityId,
        origin: Option<EntityId>,
        source_pose: SpatialPose,
        target: Option<EntityId>,
        aim: SpatialPose,
    },
    WeaponFired {
        /// Zero-based index of this committed shot in its operation.
        burst_index: u16,
        port: Option<u8>,
        source: EntityId,
        source_template: TemplateId,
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
        /// Land code at confirmed contact, independent of the flight pose.
        contact_land: Option<u8>,
        projectile: EntityId,
        template: TemplateId,
        pose: SpatialPose,
        target: Option<EntityId>,
    },
    EntityDestroyed {
        /// The generation that committed a direct contact removal, if any.
        contact_source: Option<EntityId>,
        ability: Option<AbilityId>,
        entity: EntityId,
        template: TemplateId,
        pose: Option<SpatialPose>,
        warhead: Option<WarheadId>,
    },
    DamageApplied {
        environmental: bool,
        /// A victim of a hostile hit. A permitted ally gets no attacker identity.
        alert_owner: Option<crate::HouseId>,
        entity: EntityId,
        template: TemplateId,
        pose: Option<SpatialPose>,
        warhead: Option<WarheadId>,
        previous: i64,
        current: i64,
        maximum: i64,
    },
    /// A committed non-projectile point emission. Carries no creator or intended target.
    Emitted {
        entity: EntityId,
        template: TemplateId,
        pose: SpatialPose,
    },
    UnitProduced {
        entity: EntityId,
        template: TemplateId,
        pose: SpatialPose,
        factory: EntityId,
    },
    BlueprintPlaced {
        factory: Option<EntityId>,
        entity: EntityId,
        template: TemplateId,
        pose: SpatialPose,
    },
    EntityTransformed {
        old_entity: EntityId,
        old_template: TemplateId,
        old_pose: SpatialPose,
        new_entity: EntityId,
        new_template: TemplateId,
        new_pose: SpatialPose,
    },
}

/// Observed at commit, after arbitration, capacity checks and derived budget checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CounterReceipt {
    pub source: EntityId,
    pub pose: SpatialPose,
    pub house: crate::HouseId,
    pub counter: engine_schema::CounterId,
    pub event: engine_schema::EventId,
    pub delta: i64,
}

#[derive(Default)]
pub(crate) struct PresentationCapture {
    signals: [Option<engine_schema::UiSlotId>; crate::MAX_PLAYERS as usize],
    receipts: Vec<CounterReceipt>,
    notices: Vec<(Option<crate::HouseId>, Notice)>,
    releases: Vec<(EntityId, EntityId)>,
    operations: feedback::Observations,
    events: Vec<PresentationEvent>,
    dropped: usize,
    teleports: Vec<Option<TeleportStamp>>,
    // A transfer keeps the handle alive. Invalidate its issued links lazily,
    // including transfers away and back before a blueprint is placed.
    producer_epoch: Vec<u64>,
    producers: Vec<Option<(SlotHandle, SlotHandle, u64)>>,
    lethal_hit: Option<(SlotHandle, WarheadId)>,
}

impl PresentationCapture {
    pub(crate) fn begin_frame(&mut self) {
        self.events.clear();
        self.receipts.clear();
        self.notices.clear();
        self.releases.clear();
        self.operations.begin_frame();
        self.signals.fill(None);
        self.dropped = 0;
        self.lethal_hit = None;
    }

    fn record(&mut self, event: PresentationEvent) {
        if self.events.len() < MAX_PRESENTATION_EVENTS_PER_FRAME {
            self.events.push(event);
        } else {
            self.dropped = self.dropped.saturating_add(1);
        }
    }

    fn teleport(&mut self, entity: SlotHandle, frame: u64) {
        let index = entity.slot as usize;
        if self.teleports.len() <= index {
            self.teleports.resize(index + 1, None);
        }
        let value = &mut self.teleports[index];
        let sequence = value
            .filter(|stamp| stamp.generation == entity.generation)
            .map_or(1, |stamp| stamp.sequence.saturating_add(1));
        *value = Some(TeleportStamp {
            generation: entity.generation,
            sequence,
            frame,
        });
    }
}

#[derive(Clone, Copy)]
struct TeleportStamp {
    generation: u32,
    sequence: u64,
    frame: u64,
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

    /// The first valid broadcast per house in this frame. Only the slot is
    /// public. Which actors can respond must be sampled from authorized views.
    pub fn ui_signal(&self, house: crate::HouseId) -> Option<engine_schema::UiSlotId> {
        *self.presentation.as_ref()?.signals.get(house.0 as usize)?
    }

    pub(crate) fn record_ui_signal(
        &mut self,
        house: crate::HouseId,
        slot: engine_schema::UiSlotId,
    ) {
        if self.house_outcome(house) == Some(crate::HouseOutcome::Active)
            && (slot.0 as usize) < self.rules.ui_slots.len()
            && let Some(capture) = &mut self.presentation
        {
            capture.signals[house.0 as usize].get_or_insert(slot);
        }
    }

    /// Read-only admission for a visible idle action. Do not expose orders,
    /// intent targets or cargo to the caller.
    pub fn presentation_idle(&self, entity: EntityId) -> bool {
        self.registry.get(entity).is_some_and(|actor| {
            self.idle_at_post(actor)
                && !self.contributing(actor)
                && self
                    .operation_store
                    .casts
                    .iter_caster(actor)
                    .next()
                    .is_none()
                && self.weapon_operations(actor).next().is_none()
                && self.route_activity(entity).is_none()
        })
    }

    /// Actual airborne exits this frame, in commit order. Observers must
    /// identify both handles in their frame before disclosing an exit.
    pub fn airborne_exits(&self) -> &[(EntityId, EntityId)] {
        self.presentation
            .as_ref()
            .map_or(&[], |c| c.releases.as_slice())
    }

    pub(crate) fn record_airborne_exit(&mut self, host: SlotHandle, passenger: SlotHandle) {
        let Some(capture) = &mut self.presentation else {
            return;
        };
        if capture.releases.len() >= MAX_PRESENTATION_EVENTS_PER_FRAME {
            capture.dropped = capture.dropped.saturating_add(1);
        } else if let (Some(h), Some(p)) = (self.registry.id(host), self.registry.id(passenger)) {
            capture.releases.push((h, p))
        }
    }

    pub fn counter_receipts(&self) -> &[CounterReceipt] {
        self.presentation
            .as_ref()
            .map_or(&[], |c| c.receipts.as_slice())
    }

    pub(crate) fn observe_counter_commit(
        &mut self,
        source: SlotHandle,
        house: crate::HouseId,
        counter: engine_schema::CounterId,
        event: engine_schema::EventId,
        delta: i64,
    ) {
        let Some(id) = self.registry.id(source) else {
            return;
        };
        let Some(pose) = self.spatial_pose_slot(source) else {
            return;
        };
        if let Some(capture) = &mut self.presentation {
            if capture.receipts.len() >= MAX_PRESENTATION_EVENTS_PER_FRAME {
                capture.dropped = capture.dropped.saturating_add(1);
            } else {
                capture.receipts.push(CounterReceipt {
                    source: id,
                    pose,
                    house,
                    counter,
                    event,
                    delta,
                });
            }
        }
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
        self.teleport_snapshot(entity).0
    }

    pub(crate) fn teleport_snapshot(&self, entity: SlotHandle) -> (Option<u64>, bool) {
        let Some(capture) = &self.presentation else {
            return (None, false);
        };
        capture
            .teleports
            .get(entity.slot as usize)
            .copied()
            .flatten()
            .filter(|stamp| stamp.generation == entity.generation)
            .map_or((Some(0), false), |stamp| {
                (Some(stamp.sequence), stamp.frame == self.frame)
            })
    }

    pub(crate) fn record_presentation(&mut self, event: PresentationEvent) {
        if let Some(capture) = &mut self.presentation {
            capture.record(event);
        }
    }

    pub(crate) fn record_producer(&mut self, child: SlotHandle, factory: SlotHandle) {
        if self.presentation.is_none() || !self.topology_blueprint_pending(child) {
            return;
        }
        if let Some(capture) = &mut self.presentation {
            let i = child.slot as usize;
            if i >= capture.producers.len() {
                capture.producers.resize(i + 1, None);
            }
            let host = factory.slot as usize;
            if host >= capture.producer_epoch.len() {
                capture.producer_epoch.resize(host + 1, 0);
            }
            capture.producers[i] = Some((child, factory, capture.producer_epoch[host]));
        }
    }
    pub(crate) fn forget_producer(&mut self, entity: SlotHandle, transferred: bool) {
        if let Some(capture) = &mut self.presentation {
            if let Some(link) = capture.producers.get_mut(entity.slot as usize) {
                *link = None;
            }
            if transferred && let Some(epoch) = capture.producer_epoch.get_mut(entity.slot as usize)
            {
                *epoch = epoch.wrapping_add(1);
            }
        }
    }
    pub(crate) fn presentation_placed(&mut self, entity: SlotHandle, pose: SpatialPose) {
        let Some(capture) = &mut self.presentation else {
            return;
        };
        let factory = capture
            .producers
            .get_mut(entity.slot as usize)
            .and_then(Option::take)
            .filter(|&(child, factory, epoch)| {
                child == entity && capture.producer_epoch[factory.slot as usize] == epoch
            })
            .and_then(|(_, factory, _)| self.registry.id(factory));
        capture.record(PresentationEvent::BlueprintPlaced {
            entity: self.registry.id(entity).expect("placed entity"),
            factory,
            template: self.entities.templates[entity.slot as usize],
            pose,
        });
    }

    pub(crate) fn presentation_damage_applied(
        &mut self,
        hit: crate::combat::damage::Hit,
        previous: i64,
        current: i64,
        maximum: i64,
    ) {
        let Some(capture) = self.presentation.as_mut() else {
            return;
        };
        let entity = hit.target;
        let warhead = hit.warhead;
        capture.lethal_hit = warhead.filter(|_| current == 0).map(|id| (entity, id));
        let environmental = hit.source.is_none() && hit.caster_house.is_none();
        let alert_owner = hit
            .source
            .and_then(|s| self.owner_slot(s))
            .or(hit.caster_house)
            .and_then(|source| {
                self.owner_slot(entity)
                    .filter(|&recipient| self.houses_are_allied(source, recipient) == Some(false))
            });
        self.record_presentation(PresentationEvent::DamageApplied {
            environmental,
            alert_owner,
            entity: self.registry.id(entity).expect("live observed entity"),
            template: self.entities.templates[entity.slot as usize],
            pose: self.spatial_pose_slot(entity),
            warhead,
            previous,
            current,
            maximum,
        });
    }

    pub(crate) fn finish_presentation_hit(&mut self) {
        if let Some(capture) = &mut self.presentation {
            capture.lethal_hit = None;
        }
    }

    /// A callback can end a member at the attempted landing without giving
    /// that member a ground lease. Only relabel lethal observations emitted
    /// by this cast. Survivors and previous events keep their source poses.
    pub(crate) fn present_terminal_landings(
        &mut self,
        start: usize,
        landings: &mut [(EntityId, SpatialPose)],
    ) {
        let Some(capture) = self.presentation.as_mut() else {
            return;
        };
        landings.sort_unstable_by_key(|item| item.0);
        for event in &mut capture.events[start..] {
            let (id, place) = match event {
                PresentationEvent::EntityDestroyed { entity, pose, .. }
                | PresentationEvent::DamageApplied {
                    entity,
                    pose,
                    current: 0,
                    ..
                } => (*entity, pose),
                _ => continue,
            };
            if let Ok(i) = landings.binary_search_by_key(&id, |entry| entry.0) {
                *place = Some(landings[i].1);
            }
        }
    }

    /// Capture before topology teardown; emission can follow recursive cleanup.
    pub(crate) fn capture_presentation_destruction(
        &self,
        entity: SlotHandle,
        ability: Option<AbilityId>,
        contact_source: Option<SlotHandle>,
    ) -> Option<PresentationEvent> {
        let capture = self.presentation.as_ref()?;
        let entity_id = self.registry.id(entity).expect("live observed entity");
        let template = self.entities.templates[entity.slot as usize];
        let pose = self.spatial_pose_slot(entity);
        Some(PresentationEvent::EntityDestroyed {
            contact_source: contact_source.and_then(|source| self.registry.id(source)),
            ability,
            entity: entity_id,
            template,
            pose,
            warhead: capture.lethal_hit.and_then(|(target, warhead)| {
                (entity == target && self.entities.health.get(entity.slot) == Some(&0))
                    .then_some(warhead)
            }),
        })
    }

    pub(crate) fn presentation_teleport(&mut self, entity: SlotHandle) {
        if let Some(capture) = &mut self.presentation {
            capture.teleport(entity, self.frame);
        }
    }
}

#[cfg(test)]
mod tests;
