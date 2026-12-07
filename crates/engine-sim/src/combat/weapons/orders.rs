// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    /// Keep legacy explicit-target behavior with fog disabled. When enabled,
    /// use the same bounded cloak and current visibility check as observation.
    pub(crate) fn fog_target_visible(
        &self,
        observer: HouseId,
        target: SlotHandle,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        if self.fog.is_none() {
            Ok(true)
        } else {
            self.visible_to_slot(observer, target, budget)
        }
    }

    pub(crate) fn fog_order_visible(&mut self, observer: HouseId, target: SlotHandle) -> bool {
        let mut budget = self.area_work_remaining;
        let visible = self
            .fog_target_visible(observer, target, &mut budget)
            .unwrap_or(false);
        self.area_work_remaining = budget;
        visible
    }

    pub(crate) fn hostile_attack_pair(&self, shooter: SlotHandle, target: SlotHandle) -> bool {
        let (Some(source), Some(target)) = (self.owner_slot(shooter), self.owner_slot(target))
        else {
            return false;
        };
        self.house_setup[source.0 as usize].alliance != self.house_setup[target.0 as usize].alliance
    }

    /// Validity independent of range, cooldown and bounded authored weapon checks.
    pub(crate) fn ordered_attack_target_valid(
        &self,
        shooter: SlotHandle,
        target: ForceTarget,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        if self.spatial_pose_slot(shooter).is_none() {
            return Ok(false);
        }
        let Some(house) = self.owner_slot(shooter) else {
            return Ok(false);
        };
        match target {
            ForceTarget::Entity(target) => Ok(self.fog_target_visible(house, target, budget)?
                && self.spatial_pose_slot(target).is_some()),
            ForceTarget::HostileEntity(target) => Ok(self
                .fog_target_visible(house, target, budget)?
                && self.spatial_pose_slot(target).is_some()
                && self.hostile_attack_pair(shooter, target)),
            ForceTarget::Cell(cell) => Ok(self.ground_pose_at_cell(cell).is_some()),
        }
    }

    pub(crate) fn issue_attack_order(
        &mut self,
        house: HouseId,
        shooters: &[SlotHandle],
        target: EntityId,
    ) {
        if house.0 as usize >= self.house_setup.len()
            || shooters.is_empty()
            || shooters.len() > MAX_ENTITIES
        {
            self.weapons.diagnostics.push(WeaponDiagnostic {
                entity: None,
                kind: WeaponDiagnosticKind::InvalidShooter,
            });
            return;
        }
        for &shooter in shooters {
            let kind = if self.owner_slot(shooter).is_none()
                || self.spatial_pose_slot(shooter).is_none()
            {
                Some(WeaponDiagnosticKind::InvalidShooter)
            } else if self.owner_slot(shooter) != Some(house) {
                Some(WeaponDiagnosticKind::NotOwner)
            } else {
                None
            };
            if let Some(kind) = kind {
                self.weapons.diagnostics.push(WeaponDiagnostic {
                    entity: self.registry.id(shooter),
                    kind,
                });
                return;
            }
        }
        let Some(target) = self
            .registry
            .get(target)
            .filter(|&target| self.spatial_pose_slot(target).is_some())
        else {
            self.weapons.diagnostics.push(WeaponDiagnostic {
                entity: None,
                kind: WeaponDiagnosticKind::InvalidTarget,
            });
            return;
        };
        if !self.fog_order_visible(house, target) || !self.hostile_attack_pair(shooters[0], target)
        {
            self.weapons.diagnostics.push(WeaponDiagnostic {
                entity: None,
                kind: WeaponDiagnosticKind::InvalidTarget,
            });
            return;
        }
        for &shooter in shooters {
            if self.weapons.active.contains(shooter.slot as usize) {
                self.cancel_gather(&[shooter]);
                self.cancel_weapon_operations(shooter);
                self.entities
                    .force_attack
                    .insert(shooter.slot, ForceTarget::HostileEntity(target));
                self.force_movement_start(shooter);
            }
        }
    }
    pub(crate) fn force_attack_target(&self, shooter: SlotHandle) -> Option<ForceTarget> {
        self.is_alive_slot(shooter)
            .then(|| self.entities.force_attack.get(shooter.slot).copied())
            .flatten()
    }
    /// Clears only the weapon order; movement and its reservations are untouched.
    pub(crate) fn clear_force_attack(&mut self, shooter: SlotHandle) {
        if self.entities.force_attack.remove(shooter.slot).is_some() {
            self.force_movement_end(shooter);
        }
    }

    pub(crate) fn issue_force_attack(
        &mut self,
        house: HouseId,
        shooters: &[SlotHandle],
        target: AbilityTarget,
    ) {
        if house.0 as usize >= self.house_setup.len()
            || shooters.is_empty()
            || shooters.len() > MAX_ENTITIES
        {
            self.weapons.diagnostics.push(WeaponDiagnostic {
                entity: None,
                kind: WeaponDiagnosticKind::InvalidShooter,
            });
            return;
        }
        for &shooter in shooters {
            let kind = if self.owner_slot(shooter).is_none()
                || self.spatial_pose_slot(shooter).is_none()
                || !self.weapons.active.contains(shooter.slot as usize)
            {
                Some(WeaponDiagnosticKind::InvalidShooter)
            } else if self.owner_slot(shooter) != Some(house) {
                Some(WeaponDiagnosticKind::NotOwner)
            } else {
                None
            };
            if let Some(kind) = kind {
                self.weapons.diagnostics.push(WeaponDiagnostic {
                    entity: self.registry.id(shooter),
                    kind,
                });
                return;
            }
        }
        let target = match target {
            AbilityTarget::Entity(id) => self
                .registry
                .get(id)
                .filter(|&target| self.spatial_pose_slot(target).is_some())
                .map(ForceTarget::Entity),
            AbilityTarget::Cell(cell) => self
                .map
                .as_ref()
                .and_then(|map| map.cell(cell))
                .map(|_| ForceTarget::Cell(cell)),
        };
        let Some(target) = target else {
            self.weapons.diagnostics.push(WeaponDiagnostic {
                entity: None,
                kind: WeaponDiagnosticKind::InvalidTarget,
            });
            return;
        };
        if let ForceTarget::Entity(entity) = target
            && !self.fog_order_visible(house, entity)
        {
            self.weapons.diagnostics.push(WeaponDiagnostic {
                entity: None,
                kind: WeaponDiagnosticKind::InvalidTarget,
            });
            return;
        }
        self.cancel_gather(shooters);
        for &shooter in shooters {
            self.cancel_weapon_operations(shooter);
            self.entities.force_attack.insert(shooter.slot, target);
            self.force_movement_start(shooter);
        }
    }

    pub(crate) fn hash_force_attacks(&self, h: &mut Fnv) {
        let order_count = self.entities.force_attack.slots.len();
        h.u64(order_count as u64);
        if order_count == 0 {
            return;
        }
        for slot in self.weapons.active.iter_from(0) {
            let Some(target) = self.entities.force_attack.get(slot as u32) else {
                continue;
            };
            h.u32(slot as u32);
            match target {
                ForceTarget::Entity(target) => {
                    h.u8(0);
                    h.u32(target.slot);
                    h.u32(target.generation);
                }
                ForceTarget::Cell(cell) => {
                    h.u8(1);
                    h.u32(cell.x as u32);
                    h.u32(cell.y as u32);
                }
                ForceTarget::HostileEntity(target) => {
                    h.u8(2);
                    h.u32(target.slot);
                    h.u32(target.generation);
                }
            }
        }
    }
    pub fn weapon_diagnostics(&self) -> &[WeaponDiagnostic] {
        &self.weapons.diagnostics
    }
}
