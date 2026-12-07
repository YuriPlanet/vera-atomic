// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Derived weapon-slot index into the authoritative operation store.
use super::*;
use crate::operation_store::OperationHandle;

pub(crate) struct WeaponCommit {
    rate: i64,
    observation: Option<PresentationEvent>,
}

#[derive(Clone, Copy)]
pub(super) enum WeaponFinish {
    Immediate(FireIntent, Event),
    Operation(OperationHandle),
}

#[derive(Default)]
pub(super) struct WeaponOperations {
    entries: DenseSparseSet<(u32, Vec<(u32, OperationHandle)>)>,
    active: BitSet,
    cursor: Option<(u32, u32)>,
}

impl WeaponOperations {
    pub(super) fn retire_shooter(&mut self, shooter: SlotHandle) {
        if self
            .entries
            .get(shooter.slot)
            .is_some_and(|row| row.0 == shooter.generation)
        {
            self.entries.remove(shooter.slot);
            self.active.set(shooter.slot as usize, false);
            if self.entries.slots.is_empty() {
                self.cursor = None;
            }
        }
    }
    pub(super) fn get(&self, shooter: SlotHandle, slot: u32) -> Option<OperationHandle> {
        let row = self.entries.get(shooter.slot)?;
        if row.0 != shooter.generation {
            return None;
        }
        let index = row.1.binary_search_by_key(&slot, |entry| entry.0).ok()?;
        Some(row.1[index].1)
    }

    pub(super) fn for_shooter(
        &self,
        shooter: SlotHandle,
    ) -> impl Iterator<Item = OperationHandle> + '_ {
        self.entries
            .get(shooter.slot)
            .filter(move |row| row.0 == shooter.generation)
            .into_iter()
            .flat_map(|row| row.1.iter().map(|entry| entry.1))
    }

    pub(super) fn insert(
        &mut self,
        shooter: SlotHandle,
        slot: u32,
        operation: OperationHandle,
    ) -> bool {
        if self
            .entries
            .get(shooter.slot)
            .is_some_and(|row| row.0 != shooter.generation)
        {
            return false;
        }
        if self.entries.get(shooter.slot).is_none() {
            self.entries
                .insert(shooter.slot, (shooter.generation, Vec::new()));
            self.active.set(shooter.slot as usize, true);
        }
        let row = self
            .entries
            .get_mut(shooter.slot)
            .expect("indexed weapon shooter");
        match row.1.binary_search_by_key(&slot, |entry| entry.0) {
            Ok(_) => false,
            Err(index) => {
                row.1.insert(index, (slot, operation));
                true
            }
        }
    }

    pub(super) fn remove(&mut self, shooter: SlotHandle, slot: u32, operation: OperationHandle) {
        let Some(row) = self
            .entries
            .get_mut(shooter.slot)
            .filter(|row| row.0 == shooter.generation)
        else {
            return;
        };
        if let Ok(index) = row.1.binary_search_by_key(&slot, |entry| entry.0)
            && row.1[index].1 == operation
        {
            row.1.remove(index);
            if row.1.is_empty() {
                self.entries.remove(shooter.slot);
                self.active.set(shooter.slot as usize, false);
                if self.entries.slots.is_empty() {
                    self.cursor = None;
                }
            }
        }
    }

    pub(super) fn hash_schedule(&self, h: &mut Fnv) {
        if let Some((slot, weapon)) = self.cursor {
            h.u8(1);
            h.u32(slot);
            h.u32(weapon);
        } else {
            h.u8(0);
        }
    }

    fn next_after(&self, after: Option<(u32, u32)>) -> Option<(u32, u32, OperationHandle)> {
        let first = after.map_or(0, |(slot, _)| slot as usize);
        self.active.iter_from(first).find_map(|slot| {
            let row = self
                .entries
                .get(slot as u32)
                .expect("indexed weapon operations");
            let index = after
                .filter(|(owner, _)| *owner == slot as u32)
                .map_or(0, |(_, weapon)| {
                    row.1.partition_point(|entry| entry.0 <= weapon)
                });
            row.1
                .get(index)
                .map(|&(weapon, operation)| (slot as u32, weapon, operation))
        })
    }
}

impl Sim {
    /// Suppress this slot only for the remainder of the current frame.
    pub(crate) fn suppress_weapon_retrigger(&mut self, shooter: SlotHandle, slot: u32) {
        if self
            .weapons
            .suppressed_slots
            .get(shooter.slot)
            .is_none_or(|row| row.0 != shooter.generation)
        {
            self.weapons
                .suppressed_slots
                .insert(shooter.slot, (shooter.generation, Vec::new()));
        }
        let row = self
            .weapons
            .suppressed_slots
            .get_mut(shooter.slot)
            .expect("suppressed shooter");
        if let Err(index) = row.1.binary_search(&slot) {
            row.1.insert(index, slot);
        }
    }

    pub(super) fn weapon_retrigger_suppressed(&self, shooter: SlotHandle, slot: u32) -> bool {
        self.weapons
            .suppressed_slots
            .get(shooter.slot)
            .is_some_and(|row| row.0 == shooter.generation && row.1.binary_search(&slot).is_ok())
    }
    pub(crate) fn capture_weapon_commit(&self, operation: OperationHandle) -> Option<WeaponCommit> {
        let record = self.operation_store.get(operation)?;
        let trigger = record.trigger.weapon()?;
        Some(WeaponCommit {
            rate: self.combined_modifier(trigger.shooter, ModifierKind::AttackSpeed),
            observation: self.capture_weapon_observation(
                trigger.shooter,
                trigger.weapon_index,
                record.ability,
                trigger.target,
                None,
            ),
        })
    }

    pub(super) fn capture_immediate_weapon_commit(
        &self,
        shot: FireIntent,
        source_pose: SpatialPose,
        aim: SpatialPose,
    ) -> WeaponCommit {
        WeaponCommit {
            rate: 0,
            observation: self.capture_weapon_observation(
                shot.source,
                shot.weapon_index,
                shot.ability,
                shot.target,
                Some((source_pose, aim)),
            ),
        }
    }

    pub(crate) fn forget_weapon_operations(&mut self, shooter: SlotHandle) {
        self.weapons.operations.retire_shooter(shooter);
    }
    pub(crate) fn validate_live_weapon_operations(&mut self) {
        let start = self.weapons.operations.cursor;
        let mut cursor = start;
        let mut wrapped = false;
        let mut budget = PER_FRAME;
        while budget > 0 {
            let next = self.weapons.operations.next_after(cursor);
            let Some((slot, weapon, operation)) = next else {
                if !wrapped && start.is_some() {
                    wrapped = true;
                    cursor = None;
                    continue;
                }
                break;
            };
            if wrapped && start.is_some_and(|start| (slot, weapon) > start) {
                break;
            }
            budget -= 1;
            cursor = Some((slot, weapon));
            if self.operation_store.get(operation).is_none() {
                continue;
            }
            let allowance = budget.min(PER_SHOOTER);
            let mut work = allowance;
            let valid = self.validate_weapon_operation(operation, &mut work);
            budget -= allowance - work;
            self.weapons.operations.cursor = Some((slot, weapon));
            if matches!(valid, Ok(false)) {
                self.cancel_weapon_operation(operation);
            } else if valid.is_err() {
                let shooter = self
                    .operation_store
                    .get(operation)
                    .and_then(|record| record.trigger.weapon())
                    .and_then(|trigger| self.registry.id(trigger.shooter));
                self.weapons.diagnostics.push(WeaponDiagnostic {
                    entity: shooter,
                    kind: if budget == 0 {
                        WeaponDiagnosticKind::FrameBudget
                    } else {
                        WeaponDiagnosticKind::ShooterBudget
                    },
                });
            }
        }
        if self.weapons.operations.entries.slots.is_empty() {
            self.weapons.operations.cursor = None;
        }
    }

    pub(crate) fn validate_weapon_operation(
        &self,
        operation: OperationHandle,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let Some(record) = self.operation_store.get(operation) else {
            return Ok(false);
        };
        let Some(trigger) = record.trigger.weapon() else {
            return Ok(false);
        };
        self.validate_weapon_trigger(trigger, record.ability, record.initiator_house, budget)
    }

    fn capture_weapon_observation(
        &self,
        source: SlotHandle,
        weapon_index: u32,
        ability: AbilityId,
        target: ForceTarget,
        poses: Option<(SpatialPose, SpatialPose)>,
    ) -> Option<PresentationEvent> {
        self.presentation.as_ref()?;
        let source_template = self.template_slot(source)?;
        let weapon_slot = *self.rules.templates()[source_template.0 as usize]
            .weapon_slots
            .get(weapon_index as usize)?;
        let target_id = match target {
            ForceTarget::Entity(entity) | ForceTarget::HostileEntity(entity) => {
                Some(self.registry.id(entity)?)
            }
            ForceTarget::Cell(_) => None,
        };
        let (source_pose, aim) = match poses {
            Some(poses) => poses,
            None => (
                self.spatial_pose_slot(source)?,
                match target {
                    ForceTarget::Entity(entity) | ForceTarget::HostileEntity(entity) => {
                        self.spatial_pose_slot(entity)?
                    }
                    ForceTarget::Cell(cell) => self.ground_pose_at_cell(cell)?,
                },
            ),
        };
        Some(PresentationEvent::WeaponFired {
            source: self.registry.id(source)?,
            source_template,
            weapon_slot,
            weapon_index,
            ability,
            source_pose,
            facing: self.facing_slot(source)?,
            target: target_id,
            aim,
        })
    }

    pub(crate) fn finish_weapon_operation<const TRACE: bool>(
        &mut self,
        operation: OperationHandle,
        commit: Option<WeaponCommit>,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        let Some(commit) = commit else { return };
        self.finish_weapon_shot::<TRACE>(
            commit,
            WeaponFinish::Operation(operation),
            derived,
            fused,
        );
    }

    pub(super) fn finish_weapon_shot<const TRACE: bool>(
        &mut self,
        commit: WeaponCommit,
        finish: WeaponFinish,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        if let Some(observation) = commit.observation {
            self.record_presentation(observation);
        }
        let (shooter, weapon_index, event, operation) = match finish {
            WeaponFinish::Immediate(shot, event) => (shot.source, shot.weapon_index, event, None),
            WeaponFinish::Operation(operation) => {
                let Some(record) = self.operation_store.get(operation).copied() else {
                    return;
                };
                let Some(trigger) = record.trigger.weapon() else {
                    return;
                };
                let event = Event {
                    bucket: None,
                    subject: SlotTarget::Entity(trigger.shooter),
                    source: Some(trigger.shooter),
                    caster_house: Some(record.initiator_house),
                    target: match trigger.target {
                        ForceTarget::Entity(target) | ForceTarget::HostileEntity(target) => {
                            Some(target)
                        }
                        ForceTarget::Cell(_) => None,
                    },
                    target_cell: match trigger.target {
                        ForceTarget::Cell(cell) => Some(cell),
                        _ => None,
                    },
                    depth: 0,
                    sequence_parent: None,
                };
                (
                    trigger.shooter,
                    trigger.weapon_index,
                    event,
                    Some((record, trigger)),
                )
            }
        };
        if !self.is_alive_slot(shooter) {
            return;
        }
        let template = self.entities.templates[shooter.slot as usize];
        let cooldown = match finish {
            WeaponFinish::Immediate(shot, _) => {
                let slot_id =
                    self.rules.templates()[template.0 as usize].weapon_slots[weapon_index as usize];
                let slot = &self.rules.weapon_slots[slot_id.0 as usize];
                let remaining = slot.burst.saturating_sub(1);
                if remaining > 0 {
                    let trigger = crate::operation_store::WeaponTrigger {
                        shooter,
                        weapon_index,
                        target: shot.target,
                        target_owner: shot.target_owner,
                        automatic: shot.automatic,
                        burst_remaining: remaining,
                        next_shot_due: Some(self.frame.saturating_add(u64::from(slot.burst_delay))),
                    };
                    self.start_weapon_operation(shot.ability, trigger);
                    None
                } else {
                    Some(shot.cooldown)
                }
            }
            WeaponFinish::Operation(_) => {
                let (record, trigger) = operation.expect("weapon operation checked");
                if trigger.burst_remaining == 1 && commit.rate > 0 {
                    let base = self.rules.abilities[record.ability.0 as usize]
                        .cooldown
                        .unwrap_or(0) as u128;
                    Some(
                        (base << 32)
                            .div_ceil(commit.rate as u128)
                            .min(u128::from(u64::MAX)) as u64,
                    )
                } else {
                    None
                }
            }
        };
        if let Some(delay) = cooldown {
            self.set_weapon_cooldown(shooter, weapon_index, self.frame.saturating_add(delay));
        }
        if self.event_rules.accepts_fire(template) {
            self.drain::<TRACE>(
                Event {
                    bucket: Some(events::Bucket::Fire),
                    ..event
                },
                &[],
                derived,
                fused,
            );
        }
    }

    pub(crate) fn interrupt_weapon_operations(&mut self, shooter: SlotHandle) {
        if self.cancel_weapon_operations(shooter) {
            self.weapons
                .interrupted
                .insert(shooter.slot, shooter.generation);
        }
    }
    pub(crate) fn weapon_operation(
        &self,
        shooter: SlotHandle,
        slot: u32,
    ) -> Option<OperationHandle> {
        self.weapons.operations.get(shooter, slot)
    }

    pub(crate) fn weapon_operations(
        &self,
        shooter: SlotHandle,
    ) -> impl Iterator<Item = OperationHandle> + '_ {
        self.weapons.operations.for_shooter(shooter)
    }

    pub(crate) fn register_weapon_operation(
        &mut self,
        shooter: SlotHandle,
        slot: u32,
        operation: OperationHandle,
    ) -> bool {
        self.weapons.operations.insert(shooter, slot, operation)
    }

    pub(crate) fn unregister_weapon_operation(
        &mut self,
        shooter: SlotHandle,
        slot: u32,
        operation: OperationHandle,
    ) {
        self.weapons.operations.remove(shooter, slot, operation);
    }
}
