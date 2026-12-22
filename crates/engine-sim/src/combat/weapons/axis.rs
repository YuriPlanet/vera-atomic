// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! One shared turn budget per entity, regardless of selection source, burst or queue.
use super::*;
use crate::movement::straight;
use crate::operation_store::WeaponTrigger;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct AxisState {
    pub(crate) facing: u16,
    pub(crate) return_at: u64,
    // Only the last committed trigger can steer during its cooldown. Never
    // used as an acquisition, hit or payment intent.
    pub(super) tracking: Option<(AbilityId, WeaponTrigger)>,
    // Scratch within the current tick only. Always cleared by finish_axes.
    turned: bool,
}

impl AxisState {
    pub(crate) fn hash(&self, h: &mut Fnv) {
        h.u16(self.facing);
        h.u64(self.return_at);
        if let Some((ability, trigger)) = self.tracking {
            h.u8(1);
            h.u32(ability.0);
            crate::operation_store::TriggerContext::Weapon(trigger).hash(h);
        } else {
            h.u8(0);
        }
    }
}

fn turn(current: u16, desired: u16, rate: u8) -> u16 {
    let limit = i32::from(rate) << 8;
    let delta = i32::from(desired.wrapping_sub(current) as i16);
    current.wrapping_add(delta.clamp(-limit, limit) as u16)
}

impl Sim {
    pub fn aim_facing(&self, entity: EntityId) -> Option<u16> {
        Some(
            self.entities
                .aim_axes
                .get(self.registry.get(entity)?.slot)?
                .facing,
        )
    }

    pub(super) fn steer_axis(&mut self, shooter: SlotHandle, from: Position, to: Position) -> bool {
        let Some(state) = self.entities.aim_axes.get_mut(shooter.slot) else {
            return true;
        };
        let template = self.entities.templates[shooter.slot as usize];
        let axis = self.rules.templates()[template.0 as usize]
            .aim
            .expect("mounted axis");
        let goal = if from == to {
            state.facing
        } else {
            straight::facing(from, to)
        };
        if !state.turned {
            state.facing = turn(state.facing, goal, axis.turn_rate);
            state.turned = true;
        }
        (goal.wrapping_sub(state.facing) as i16).unsigned_abs() <= u16::from(axis.tolerance) << 8
    }

    pub(crate) fn follow_aim(&mut self, trigger: WeaponTrigger) -> bool {
        if self.entities.aim_axes.get(trigger.shooter.slot).is_none() {
            return true;
        }
        self.weapon_bearing_points(trigger)
            .is_some_and(|(from, to)| self.steer_axis(trigger.shooter, from, to))
    }

    pub(crate) fn weapon_bearing_points(
        &self,
        trigger: WeaponTrigger,
    ) -> Option<(Position, Position)> {
        let from = self.weapon_pose(trigger.shooter)?.position;
        let to = match trigger.target {
            ForceTarget::Cell(cell) => self.ground_pose_at_cell(cell),
            ForceTarget::Surface(target) => self.surface_target_pose(target),
            ForceTarget::Entity(id) | ForceTarget::HostileEntity(id) => self.spatial_pose_slot(id),
        }?
        .position;
        Some((from, to))
    }

    pub(crate) fn release_aim(&mut self, shooter: SlotHandle) {
        if let Some(state) = self.entities.aim_axes.get_mut(shooter.slot) {
            state.tracking = None;
        }
    }

    /// Validate one existing contact against the selection snapshot. A ready
    /// intent or a live cast always owns the turn budget ahead of this lock.
    pub(super) fn observe_lock(
        &self,
        trigger: WeaponTrigger,
        ability: AbilityId,
        forced: Option<ForceTarget>,
        budget: &mut usize,
    ) -> Result<WeaponObservation, ()> {
        let shooter = trigger.shooter;
        let owner = self.entities.owners[shooter.slot as usize];
        if forced == (!trigger.automatic).then_some(trigger.target)
            && self.ability_cooldown_due(shooter, ability).is_some()
            && self.validate_mounted_weapon_trigger(trigger, ability, owner, budget)?
            && self.weapon_trigger_start_allowed(trigger, ability, owner, budget)?
        {
            Ok(WeaponObservation::Track(trigger))
        } else {
            Ok(WeaponObservation::Release(shooter))
        }
    }

    pub(crate) fn finish_axes(&mut self) {
        // Each write only reads its own chassis. No interactions depend on swap order.
        for i in 0..self.entities.aim_axes.slots.len() {
            let slot = self.entities.aim_axes.slots[i];
            let state = &mut self.entities.aim_axes.values[i];
            if std::mem::take(&mut state.turned) || self.frame < state.return_at {
                continue;
            }
            let index = slot as usize;
            let template = self.entities.templates[index];
            let axis = self.rules.templates()[template.0 as usize]
                .aim
                .expect("mounted axis");
            if axis.return_rate == 0 {
                continue;
            }
            let entity = SlotHandle {
                slot,
                generation: self.entities.generations[index],
            };
            if let Some(chassis) = self.facing_slot(entity) {
                let a = &mut self.entities.aim_axes.values[i];
                a.facing = turn(a.facing, chassis, axis.return_rate);
                a.return_at = 0;
            }
        }
    }
}
