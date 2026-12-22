// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Forced and ordered attack pursuit.

use super::*;

impl Sim {
    pub(super) fn update_force_movement(&mut self, entity: SlotHandle, remaining: &mut usize) {
        let Some(target) = self.force_attack_target(entity) else {
            self.force_movement_end(entity);
            return;
        };
        if matches!(target, crate::weapons::ForceTarget::HostileEntity(_))
            || self.fog.is_some() && matches!(target, crate::weapons::ForceTarget::Entity(_))
        {
            let allowance = (*remaining).min(COMBAT_WORK_PER_ENTITY);
            let mut budget = allowance;
            let visible = self.ordered_attack_target_valid(entity, target, &mut budget);
            *remaining -= allowance - budget;
            match visible {
                Ok(true) => {}
                Ok(false) => {
                    self.clear_force_attack(entity);
                    return;
                }
                Err(()) => {
                    self.set_combat_paused(entity, false);
                    self.set_temporary_destination(entity, None);
                    self.movement.diagnostics.push(MovementDiagnostic {
                        frame: self.frame,
                        entity: self.registry.id(entity),
                        kind: MovementDiagnosticKind::CombatBudget,
                    });
                    return;
                }
            }
        }
        let target_cell = match target {
            crate::weapons::ForceTarget::Entity(target)
            | crate::weapons::ForceTarget::HostileEntity(target) => {
                if !self.is_alive_slot(target) || self.spatial_pose_slot(target).is_none() {
                    self.clear_force_attack(entity);
                    return;
                }
                let Some(origin) = self.spatial_pose_slot(entity) else {
                    return;
                };
                let allowance = (*remaining).min(COMBAT_WORK_PER_ENTITY);
                let mut budget = allowance;
                let result = self.weapon_contact_pose(origin, target, &mut budget);
                *remaining -= allowance - budget;
                match result {
                    Ok(Some((_, cell))) => cell,
                    Ok(None) => {
                        self.clear_force_attack(entity);
                        return;
                    }
                    Err(()) => {
                        self.movement.diagnostics.push(MovementDiagnostic {
                            frame: self.frame,
                            entity: self.registry.id(entity),
                            kind: MovementDiagnosticKind::CombatBudget,
                        });
                        return;
                    }
                }
            }
            crate::weapons::ForceTarget::Cell(cell) => cell,
            crate::weapons::ForceTarget::Surface(target) => target.node.cell,
        };
        let allowance = (*remaining).min(COMBAT_WORK_PER_ENTITY);
        let mut budget = allowance;
        let valid = self.force_target_valid(entity, target, &mut budget, false);
        *remaining -= allowance - budget;
        match valid {
            Ok(false) => {
                // An authored condition may become valid later; retain the order,
                // but do not pursue a target that is currently ineligible.
                self.set_combat_paused(entity, false);
                self.set_temporary_destination(entity, None);
                return;
            }
            Err(()) => {
                self.movement.diagnostics.push(MovementDiagnostic {
                    frame: self.frame,
                    entity: self.registry.id(entity),
                    kind: MovementDiagnosticKind::CombatBudget,
                });
                return;
            }
            Ok(true) => {}
        }
        let allowance = (*remaining).min(COMBAT_WORK_PER_ENTITY);
        let mut budget = allowance;
        let in_range = self.force_target_valid(entity, target, &mut budget, true);
        *remaining -= allowance - budget;
        match in_range {
            Ok(true) => self.set_combat_paused(entity, true),
            Ok(false) => {
                self.set_combat_paused(entity, false);
                let destination = self.chase_cell(
                    entity,
                    target_cell,
                    matches!(
                        target,
                        crate::weapons::ForceTarget::Cell(_)
                            | crate::weapons::ForceTarget::Surface(_)
                    ),
                );
                if let Some(cell) = destination {
                    self.set_temporary_destination(entity, Some(cell));
                    self.retry_combat_path(entity);
                } else {
                    self.set_combat_paused(entity, true);
                }
            }
            Err(()) => self.movement.diagnostics.push(MovementDiagnostic {
                frame: self.frame,
                entity: self.registry.id(entity),
                kind: MovementDiagnosticKind::CombatBudget,
            }),
        }
    }

    fn force_target_valid(
        &self,
        entity: SlotHandle,
        target: crate::weapons::ForceTarget,
        budget: &mut usize,
        require_range: bool,
    ) -> Result<bool, ()> {
        match target {
            crate::weapons::ForceTarget::Entity(target) => {
                self.force_attack_entity_valid(entity, target, budget, require_range)
            }
            crate::weapons::ForceTarget::HostileEntity(target) => {
                self.combat_move_target_valid(entity, target, budget, require_range)
            }
            crate::weapons::ForceTarget::Cell(cell) => {
                self.force_attack_cell_valid(entity, cell, budget, require_range)
            }
            crate::weapons::ForceTarget::Surface(target) => {
                self.force_attack_surface_valid(entity, target, budget, require_range)
            }
        }
    }
}
