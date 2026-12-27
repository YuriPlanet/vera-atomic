// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Derived per-ability index into the authoritative operation store.
use super::*;
use crate::operation_store::OperationHandle;

pub(crate) struct WeaponCommit {
    target_owner: Option<HouseId>,
    rate: i64,
    observation: Option<PresentationEvent>,
}

#[derive(Clone, Copy)]
pub(super) enum WeaponFinish {
    Immediate(FireIntent, Event),
    Operation(OperationHandle, Event),
}

#[derive(Default)]
pub(super) struct WeaponOperations {
    pub(super) channels: super::sustain::Channels,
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
    /// Suppress this ability only for the remainder of the current frame.
    pub(crate) fn suppress_weapon_retrigger(&mut self, shooter: SlotHandle, ability: AbilityId) {
        let key = ability.0;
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
        if let Err(index) = row.1.binary_search(&key) {
            row.1.insert(index, key);
        }
    }

    pub(super) fn weapon_retrigger_suppressed(
        &self,
        shooter: SlotHandle,
        ability: AbilityId,
    ) -> bool {
        self.weapons
            .suppressed_slots
            .get(shooter.slot)
            .is_some_and(|row| {
                row.0 == shooter.generation && row.1.binary_search(&ability.0).is_ok()
            })
    }
    pub(crate) fn capture_weapon_commit(
        &self,
        operation: OperationHandle,
        event: Event,
        burst_index: u16,
    ) -> Option<WeaponCommit> {
        let record = self.operation_store.get(operation)?;
        let shooter = self.operation_store.casts.get(operation)?.caster.entity()?;
        let target = event
            .target
            .map(ForceTarget::Entity)
            .or_else(|| event.target_surface.map(ForceTarget::Surface))
            .or_else(|| event.target_cell.map(ForceTarget::Cell));
        Some(WeaponCommit {
            target_owner: event.target.and_then(|id| self.owner_slot(id)),
            rate: self.combined_modifier(shooter, ModifierKind::AttackSpeed),
            observation: if let Some(target) = target {
                self.capture_weapon_observation(shooter, record.ability, burst_index, target, None)
            } else {
                self.presentation.as_ref().and_then(|_| {
                    let pose = self.weapon_muzzle_pose(shooter)?;
                    let (shooter, port) = self.weapon_origin_and_port(shooter);
                    Some(PresentationEvent::WeaponFired {
                        burst_index,
                        port,
                        source: self.registry.id(shooter)?,
                        source_template: self.template_slot(shooter)?,
                        ability: record.ability,
                        source_pose: pose,
                        facing: self.weapon_facing(shooter)?,
                        target: None,
                        aim: pose,
                    })
                })
            },
        })
    }

    pub(super) fn capture_immediate_weapon_commit(
        &self,
        shot: FireIntent,
        source_pose: SpatialPose,
        aim: SpatialPose,
    ) -> WeaponCommit {
        WeaponCommit {
            target_owner: shot.target_owner,
            rate: 0,
            observation: self.capture_weapon_observation(
                shot.source,
                shot.ability,
                0,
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
            if matches!(valid, Ok(true)) {
                if let Some(trigger) = self
                    .operation_store
                    .get(operation)
                    .and_then(|r| r.trigger.weapon())
                {
                    self.follow_aim(trigger);
                }
            } else if matches!(valid, Ok(false)) {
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
        self.validate_weapon_trigger(
            trigger,
            record.ability,
            record.initiator_house,
            self.channel_for(operation),
            budget,
        )
    }

    fn capture_weapon_observation(
        &self,
        source: SlotHandle,
        ability: AbilityId,
        burst_index: u16,
        target: ForceTarget,
        poses: Option<(SpatialPose, SpatialPose)>,
    ) -> Option<PresentationEvent> {
        self.presentation.as_ref()?;
        let (origin, port) = self.weapon_origin_and_port(source);
        let source_template = self.template_slot(origin)?;
        let target_id = match target {
            ForceTarget::Entity(entity) | ForceTarget::HostileEntity(entity) => {
                Some(self.registry.id(entity)?)
            }
            ForceTarget::Cell(_) | ForceTarget::Surface(_) => None,
        };
        let (source_pose, aim) = match poses {
            Some(poses) => poses,
            None => (
                self.weapon_muzzle_pose(source)?,
                match target {
                    ForceTarget::Entity(entity) | ForceTarget::HostileEntity(entity) => {
                        self.spatial_pose_slot(entity)?
                    }
                    ForceTarget::Cell(cell) => self.ground_pose_at_cell(cell)?,
                    ForceTarget::Surface(target) => self.surface_target_pose(target)?,
                },
            ),
        };
        Some(PresentationEvent::WeaponFired {
            burst_index,
            port,
            source: self.registry.id(origin)?,
            source_template,
            ability,
            source_pose,
            facing: self.weapon_facing(source)?,
            target: target_id,
            aim,
        })
    }

    pub(crate) fn finish_weapon_operation<const TRACE: bool>(
        &mut self,
        operation: OperationHandle,
        commit: Option<WeaponCommit>,
        event: Event,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        let Some(commit) = commit else { return };
        self.finish_weapon_shot::<TRACE>(
            commit,
            WeaponFinish::Operation(operation, event),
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
        let (shooter, ability, event, operation) = match finish {
            WeaponFinish::Immediate(shot, event) => (shot.source, shot.ability, event, None),
            WeaponFinish::Operation(operation, event) => {
                let Some(record) = self.operation_store.get(operation).copied() else {
                    return;
                };
                let Some(session) = self.operation_store.casts.get(operation) else {
                    return;
                };
                (
                    session.caster.entity().expect("entity weapon"),
                    record.ability,
                    event,
                    Some(record),
                )
            }
        };
        if !self.is_alive_slot(shooter) {
            return;
        }
        let template = self.entities.templates[shooter.slot as usize];
        self.commit_contributors(shooter, ability);
        // The shooter owns its ability cooldown clock; the direct carrier
        // owns the alternate-port clock. An effective intermediate burst shot
        // writes the short inter-shot interval so an interrupted burst still
        // holds the shared key until the next scheduled shot; only the final
        // shot writes the full reload cooldown. Rejected or deferred shots
        // never reach this commit path.
        let (cooldown, port_delay) = match finish {
            WeaponFinish::Immediate(shot, _) => (Some(shot.cooldown), Some(shot.cooldown)),
            WeaponFinish::Operation(_, _) => {
                let record = operation.expect("weapon operation checked");
                let definition = &self.rules.abilities[record.ability.0 as usize];
                if record.burst_remaining == 1 && commit.rate > 0 {
                    let base = definition.cooldown.frames() as u64;
                    let full = scaled_cooldown(base, commit.rate);
                    (full, full)
                } else if record.burst_remaining > 1 {
                    // The schema requires positive BurstDelay for Burst>1.
                    (Some(u64::from(definition.burst_delay)), None)
                } else {
                    (None, None)
                }
            }
        };
        let delay = cooldown.filter(|&delay| delay > 0);
        self.commit_port(shooter, port_delay.unwrap_or(0));
        if let Some(delay) = delay {
            self.set_ability_cooldown(shooter, ability, delay);
        }
        if let Some(state) = self.entities.aim_axes.get_mut(shooter.slot) {
            if let Some(axis) = self.rules.templates()[template.0 as usize].aim {
                state.return_at = self.frame.saturating_add(u64::from(axis.hold_frames));
            }
            let tracks = state.facing.is_some()
                || self.rules.templates()[template.0 as usize]
                    .track_body
                    .contains(&ability);
            state.tracking = delay.filter(|_| tracks).and_then(|_| {
                let trigger = match finish {
                    WeaponFinish::Immediate(shot, _) => shot.trigger(),
                    WeaponFinish::Operation(_, _) => operation?.trigger.weapon()?,
                };
                Some((ability, trigger))
            });
        }
        if self.event_rules.accepts_fire(template) {
            self.drain::<TRACE>(
                Event {
                    bucket: Some(events::Bucket::Fire(commit.target_owner)),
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
        ability: AbilityId,
    ) -> Option<OperationHandle> {
        self.weapons.operations.get(shooter, ability.0)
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
        ability: AbilityId,
        operation: OperationHandle,
    ) -> bool {
        let def = &self.rules.abilities[ability.0 as usize];
        if let Some(channel) = def.activation.sustain {
            let Some(target) = self
                .operation_store
                .get(operation)
                .and_then(|r| r.trigger.weapon())
                .and_then(|w| w.target.entity())
            else {
                return false;
            };
            if !self.weapons.operations.channels.reserve(
                target,
                channel.key.unwrap_or(ability),
                operation,
            ) {
                self.reject_ability(crate::AbilityDiagnosticKind::CaptureBudget);
                return false;
            }
            if !self
                .weapons
                .operations
                .insert(shooter, ability.0, operation)
            {
                self.weapons.operations.channels.remove(target, operation);
                return false;
            }
            return true;
        }
        self.weapons
            .operations
            .insert(shooter, ability.0, operation)
    }

    pub(crate) fn unregister_weapon_operation(
        &mut self,
        shooter: SlotHandle,
        ability: AbilityId,
        operation: OperationHandle,
    ) {
        if self.rules.abilities[ability.0 as usize]
            .activation
            .sustain
            .is_some()
            && let Some(target) = self
                .operation_store
                .get(operation)
                .and_then(|r| r.trigger.weapon())
                .and_then(|w| w.target.entity())
        {
            self.weapons.operations.channels.remove(target, operation);
        }
        if self.weapon_operation(shooter, ability) == Some(operation) {
            self.release_on_charge(shooter, ability);
        }
        self.weapons
            .operations
            .remove(shooter, ability.0, operation);
    }
}
