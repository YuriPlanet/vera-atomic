// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Derived grouping of live operations. Each attempt, charge, payment,
//! trigger, target generation, and next deadline still belongs to the cast.
use super::*;
use crate::operation_store::OperationHandle;
use engine_schema::SustainDef;

const MAX_CHANNELS_PER_SLOT: usize = 256;

impl ForceTarget {
    pub(crate) fn entity(self) -> Option<SlotHandle> {
        match self {
            Self::Entity(e) | Self::HostileEntity(e) => Some(e),
            Self::Cell(_) | Self::Surface(_) => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Channels {
    // Capacity includes operations still charging. Validation and the
    // primary election below compare the complete generational handle.
    by_target: DenseSparseSet<Vec<(AbilityId, OperationHandle)>>,
}

impl Channels {
    pub(super) fn reserve(
        &mut self,
        target: SlotHandle,
        key: AbilityId,
        handle: OperationHandle,
    ) -> bool {
        if self.by_target.get(target.slot).is_none() {
            self.by_target.insert(target.slot, Vec::new());
        }
        let row = self.by_target.get_mut(target.slot).unwrap();
        if row.len() >= MAX_CHANNELS_PER_SLOT {
            return false;
        }
        row.push((key, handle));
        true
    }

    pub(super) fn remove(&mut self, target: SlotHandle, handle: OperationHandle) {
        let Some(row) = self.by_target.get_mut(target.slot) else {
            return;
        };
        if let Some(index) = row.iter().position(|&(_, id)| id == handle) {
            row.swap_remove(index);
        }
        if row.is_empty() {
            self.by_target.remove(target.slot);
        }
    }
}

impl Sim {
    pub(crate) fn channel_for(&self, op: OperationHandle) -> Option<SustainDef> {
        let record = self.operation_store.get(op)?;
        let def = self.rules.abilities[record.ability.0 as usize]
            .activation
            .sustain?;
        (record.trigger.weapon().is_some() && self.cast_effectful(op)).then_some(def)
    }

    /// Cheap broad phase (includes channels still winding up).
    pub fn has_sustained(&self) -> bool {
        !self.weapons.operations.channels.by_target.slots.is_empty()
    }
    /// Authorised endpoints only. None is reserved for the trusted world view.
    pub fn sustained_target(
        &self,
        viewer: Option<HouseId>,
        shooter: EntityId,
    ) -> Option<(AbilityId, EntityId)> {
        if !self.has_sustained() {
            return None;
        }
        let shooter = self.registry.get(shooter)?;
        let mut budget = PER_SHOOTER;
        for op in self.weapon_operations(shooter) {
            spend(&mut budget).ok()?;
            if self.channel_for(op).is_none() {
                continue;
            }
            let record = self.operation_store.get(op)?;
            let trigger = record.trigger.weapon()?;
            let target = trigger.target.entity()?;
            if !self.validate_weapon_operation(op, &mut budget).ok()? {
                continue;
            }
            if let Some(h) = viewer {
                for actor in [shooter, trigger.origin, target] {
                    if !self.access_for_slot(h, actor, &mut budget).ok()?.identified {
                        return None;
                    }
                }
            }
            return Some((record.ability, self.registry.id(target)?));
        }
        None
    }

    pub(crate) fn channel_pulse(
        &self,
        op: OperationHandle,
        channel: SustainDef,
        budget: &mut usize,
    ) -> Result<Option<Event>, ()> {
        if !self.validate_weapon_operation(op, budget)? {
            return Ok(None);
        }
        let record = self.operation_store.record(op);
        let trigger = record.trigger.weapon().unwrap();
        let target = trigger.target.entity().unwrap();
        let Some(pose) = self.spatial_pose_slot(target) else {
            return Ok(None);
        };
        let group = channel.key.unwrap_or(record.ability);
        let Some(row) = self.weapons.operations.channels.by_target.get(target.slot) else {
            return Ok(None);
        };
        // The earliest live contributor gets credit. Invalidated operations
        // and candidates not yet committed cannot receive a finishing effect.
        let mut primary = (
            self.operation_store.casts.get(op).unwrap().id.0,
            trigger.shooter,
        );
        for &(key, other) in row {
            spend(budget)?;
            if key != group || other == op {
                continue;
            }
            let Some(other_cast) = self.operation_store.casts.get(other) else {
                continue;
            };
            if other_cast.id.0 >= primary.0 || !self.cast_effectful(other) {
                continue;
            }
            let peer = self.operation_store.record(other).trigger.weapon().unwrap();
            if peer.target.entity() == Some(target)
                && self.validate_weapon_operation(other, budget)?
            {
                primary = (other_cast.id.0, peer.shooter);
            }
        }
        let cell = pose.position.cell_floor();
        let mut event = trigger
            .target
            .event(trigger.shooter, Some(record.initiator_house));
        event.bucket = Some(events::Bucket::Sustain(record.ability));
        event.source = Some(primary.1);
        event.target_cell = Some(cell);
        event.target_surface =
            (pose.layer == crate::Layer::Ground).then_some(crate::SurfaceTarget {
                node: engine_map::SurfaceNode {
                    surface: engine_map::SurfaceId(pose.surface_id),
                    cell,
                },
                position: pose.position,
            });
        Ok(Some(event))
    }
}
