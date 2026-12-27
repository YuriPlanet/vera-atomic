// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    fn order_target_visible(
        &mut self,
        observer: HouseId,
        shooters: &[SlotHandle],
        target: SlotHandle,
    ) -> bool {
        let mut budget = self.area_work_remaining;
        let allowed = if self.entities.appearances.get(target.slot).is_none() {
            self.visible_to_slot(observer, target, &mut budget)
                .unwrap_or(false)
        } else {
            shooters.iter().all(|&shooter| {
                self.identity_permits_attack(observer, shooter, target, true, &mut budget)
                    == Ok(true)
            })
        };
        self.area_work_remaining = budget;
        allowed
    }

    /// Applies only when the weapon did not author an explicit relation.
    pub(crate) fn automatic_relation(
        &self,
        shooter: SlotHandle,
    ) -> Option<engine_schema::Relation> {
        use engine_schema::{AutoTargets, Relation};
        match self
            .entities
            .statuses
            .active(shooter)
            .filter_map(|id| self.rules.statuses[id.0 as usize].policy.auto_targets)
            .max()
        {
            None => Some(Relation::Enemy),
            Some(AutoTargets::Ally) => Some(Relation::Ally),
            Some(AutoTargets::Any) => None,
        }
    }

    pub(crate) fn automatic_attack_pair(&self, shooter: SlotHandle, target: SlotHandle) -> bool {
        shooter != target
            && self.automatic_relation(shooter).is_none_or(|relation| {
                self.hostile_attack_pair(shooter, target)
                    == (relation == engine_schema::Relation::Enemy)
            })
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
        if self.weapon_pose(shooter).is_none() && !self.is_parked_service_client(shooter) {
            return Ok(false);
        }
        let Some(house) = self.owner_slot(shooter) else {
            return Ok(false);
        };
        match target {
            ForceTarget::Entity(target) => Ok(self
                .identity_permits_attack(house, shooter, target, true, budget)?
                && self.spatial_pose_slot(target).is_some()),
            ForceTarget::HostileEntity(target) => Ok(self
                .identity_permits_attack(house, shooter, target, true, budget)?
                && self.spatial_pose_slot(target).is_some()
                && self.hostile_attack_pair(shooter, target)),
            ForceTarget::Cell(cell) => Ok(self.ground_pose_at_cell(cell).is_some()),
            ForceTarget::Surface(target) => Ok(self.authorized_surface(house, target).is_some()),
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
                || self.is_attachment(shooter)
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
        if !self.order_target_visible(house, shooters, target)
            || !self.hostile_attack_pair(shooters[0], target)
        {
            self.weapons.diagnostics.push(WeaponDiagnostic {
                entity: None,
                kind: WeaponDiagnosticKind::InvalidTarget,
            });
            return;
        }
        let mut budget = self.area_work_remaining;
        for &shooter in shooters {
            if self.service_only_host(shooter) {
                match self.service_target_valid(
                    shooter,
                    ForceTarget::HostileEntity(target),
                    &mut budget,
                ) {
                    Ok(true) => {}
                    Ok(false) => {
                        self.area_work_remaining = budget;
                        self.weapons.diagnostics.push(WeaponDiagnostic {
                            entity: self.registry.id(shooter),
                            kind: WeaponDiagnosticKind::InvalidTarget,
                        });
                        return;
                    }
                    Err(()) => {
                        self.area_work_remaining = budget;
                        return;
                    }
                }
            }
        }
        self.area_work_remaining = budget;
        for &shooter in shooters {
            if self.accepts_weapon_order(shooter) {
                self.note_orders(&[shooter]);
                self.cancel_gather(&[shooter]);
                self.assign_weapon_target(shooter, ForceTarget::HostileEntity(target));
            }
        }
    }
    pub(crate) fn accepts_weapon_order(&self, shooter: SlotHandle) -> bool {
        if self.awaiting_delivery(shooter) {
            return false;
        }
        self.weapons.active.contains(shooter.slot as usize)
            || self
                .controlled_service(shooter)
                .is_some_and(|(_, rule)| rule.dispatch > 0)
    }
    fn service_only_host(&self, shooter: SlotHandle) -> bool {
        self.controlled_service(shooter)
            .is_some_and(|(_, rule)| rule.dispatch > 0)
            && self
                .template_slot(shooter)
                .is_some_and(|template| !self.template_has_weapon(template))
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

    pub(super) fn resolve_attack_target(
        &self,
        house: HouseId,
        target: AbilityTarget,
    ) -> Option<ForceTarget> {
        match target {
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
            AbilityTarget::Surface(target) => self
                .authorized_surface(house, target)
                .map(|_| ForceTarget::Surface(target)),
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
                || self.is_attachment(shooter)
                || !self.accepts_weapon_order(shooter)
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
        let target = self.resolve_attack_target(house, target);
        let Some(target) = target else {
            self.weapons.diagnostics.push(WeaponDiagnostic {
                entity: None,
                kind: WeaponDiagnosticKind::InvalidTarget,
            });
            return;
        };
        if let ForceTarget::Entity(entity) = target
            && !self.order_target_visible(house, shooters, entity)
        {
            self.weapons.diagnostics.push(WeaponDiagnostic {
                entity: None,
                kind: WeaponDiagnosticKind::InvalidTarget,
            });
            return;
        }
        let mut budget = self.area_work_remaining;
        for &shooter in shooters {
            if !self.service_only_host(shooter) {
                continue;
            }
            match self.service_target_valid(shooter, target, &mut budget) {
                Ok(true) => {}
                Ok(false) => {
                    self.area_work_remaining = budget;
                    self.weapons.diagnostics.push(WeaponDiagnostic {
                        entity: self.registry.id(shooter),
                        kind: WeaponDiagnosticKind::InvalidTarget,
                    });
                    return;
                }
                Err(()) => {
                    self.area_work_remaining = budget;
                    return;
                }
            }
        }
        self.area_work_remaining = budget;
        self.note_orders(shooters);
        self.cancel_gather(shooters);
        for &shooter in shooters {
            self.assign_weapon_target(shooter, target);
        }
    }

    fn assign_weapon_target(&mut self, shooter: SlotHandle, target: ForceTarget) {
        // Reaffirming a validated order still emits OrderAccepted, but must not
        // restart its pursuit, prepaid windup or burst. The order kind and the
        // target generation are part of ForceTarget equality.
        if self.force_attack_target(shooter) == Some(target) {
            return;
        }
        self.cancel_weapon_operations(shooter);
        self.entities.force_attack.insert(shooter.slot, target);
        self.force_movement_start(shooter);
    }

    pub(crate) fn hash_force_attacks(&self, h: &mut Fnv) {
        let order_count = self.entities.force_attack.slots.len();
        h.u64(order_count as u64);
        if order_count == 0 {
            return;
        }
        for (slot, live) in self.entities.live.iter().copied().enumerate() {
            if !live {
                continue;
            }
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
                ForceTarget::Surface(target) => {
                    h.u8(3);
                    h.u32(u32::from(target.node.surface.0));
                    h.u32(target.node.cell.x as u32);
                    h.u32(target.node.cell.y as u32);
                    h.u64(target.position.x.to_bits() as u64);
                    h.u64(target.position.y.to_bits() as u64);
                }
            }
        }
    }
    pub fn weapon_diagnostics(&self) -> &[WeaponDiagnostic] {
        &self.weapons.diagnostics
    }
}
