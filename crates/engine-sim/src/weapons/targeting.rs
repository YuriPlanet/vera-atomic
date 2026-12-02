// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared single-target weapon checks for orders and bounded pursuit.
use super::*;
use engine_schema::{AreaShape, SearchAreaDef, WeaponSlotDef};

#[derive(Clone, Copy)]
struct EntityTargetCheck {
    require_range: bool,
    default_relation: Option<Relation>,
}

fn inside_area(area: SearchAreaDef, origin: SpatialPose, target: SpatialPose) -> bool {
    let dx = i128::from(origin.position.x.to_bits()) - i128::from(target.position.x.to_bits());
    let dy = i128::from(origin.position.y.to_bits()) - i128::from(target.position.y.to_bits());
    let Some(mut distance) = dx
        .checked_mul(dx)
        .and_then(|v| dy.checked_mul(dy).and_then(|y| v.checked_add(y)))
    else {
        return false;
    };
    if area.shape == AreaShape::Sphere {
        let dz = i128::from(origin.z.to_bits()) - i128::from(target.z.to_bits());
        let Some(squared) = dz.checked_mul(dz).and_then(|z| distance.checked_add(z)) else {
            return false;
        };
        distance = squared;
    }
    distance <= i128::from(area.radius).pow(2)
}

impl Sim {
    /// Checks the same layer, membership and authored filters as area discovery.
    /// Forced fire passes no default relation; explicit relation filters still apply.
    fn weapon_target_matches(
        &self,
        shooter: SlotHandle,
        target: SlotHandle,
        slot: &WeaponSlotDef,
        area: SearchAreaDef,
        check: EntityTargetCheck,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        spend(budget)?;
        let (Some(origin), Some(target_pose)) = (
            self.spatial_pose_slot(shooter),
            self.spatial_pose_slot(target),
        ) else {
            return Ok(false);
        };
        if area
            .layer
            .is_some_and(|layer| area_effects::layer(layer) != target_pose.layer)
            || area
                .surface_id
                .is_some_and(|surface| surface != target_pose.surface_id)
            || area.index_tag.map_or_else(
                || self.entities.health.get(target.slot).is_none(),
                |tag| !self.has_tag_slot(SlotTarget::Entity(target), tag),
            )
        {
            return Ok(false);
        }
        if check.require_range && !inside_area(area, origin, target_pose) {
            return Ok(false);
        }
        let Some(ability) = slot
            .ability
            .and_then(|id| self.rules.abilities.get(id.0 as usize))
        else {
            return Ok(false);
        };
        let event = Event {
            bucket: None,
            subject: SlotTarget::Entity(shooter),
            source: Some(shooter),
            caster_house: self.owner_slot(shooter),
            target: Some(target),
            target_cell: None,
            depth: 0,
            sequence_parent: None,
        };
        if check.default_relation == Some(Relation::Enemy)
            && area.target_filter.is_none()
            && slot.target_filter.is_none()
            && ability.target_filter.is_none()
            && self.house_setup[self.entities.owners[shooter.slot as usize].0 as usize].alliance
                == self.house_setup[self.entities.owners[target.slot as usize].0 as usize].alliance
        {
            return Ok(false);
        }
        for &condition in &slot.select_conditions {
            if !self.target_condition(event, condition, budget)? {
                return Ok(false);
            }
        }
        for filter in [
            area.target_filter,
            slot.target_filter,
            ability.target_filter,
        ] {
            if !self.target_filter(
                filter.map(|id| &self.rules.filters[id.0 as usize]),
                event,
                shooter,
                target,
                check.default_relation,
                budget,
            )? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub(crate) fn combat_move_target_valid(
        &self,
        shooter: SlotHandle,
        target: SlotHandle,
        budget: &mut usize,
        require_range: bool,
    ) -> Result<bool, ()> {
        self.weapon_entity_valid(
            shooter,
            target,
            budget,
            EntityTargetCheck {
                require_range,
                default_relation: Some(Relation::Enemy),
            },
        )
    }

    pub(crate) fn force_attack_entity_valid(
        &self,
        shooter: SlotHandle,
        target: SlotHandle,
        budget: &mut usize,
        require_range: bool,
    ) -> Result<bool, ()> {
        self.weapon_entity_valid(
            shooter,
            target,
            budget,
            EntityTargetCheck {
                require_range,
                default_relation: None,
            },
        )
    }

    pub(crate) fn force_attack_cell_valid(
        &self,
        shooter: SlotHandle,
        cell: CellCoord,
        budget: &mut usize,
        require_range: bool,
    ) -> Result<bool, ()> {
        let Some(template) = self.template_slot(shooter) else {
            return Ok(false);
        };
        let range = self.combined_modifier_bounded(shooter, ModifierKind::Range, budget)?;
        for &id in &self.rules.templates()[template.0 as usize].weapon_slots {
            spend(budget)?;
            let slot = &self.rules.weapon_slots[id.0 as usize];
            let mut area = slot.search_area.unwrap();
            area.radius = ((i128::from(area.radius) * i128::from(range)) >> 32)
                .clamp(0, i128::from(area_effects::MAX_RADIUS)) as i64;
            if self.weapon_cell_matches(shooter, cell, slot, area, require_range, budget)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn weapon_cell_matches(
        &self,
        shooter: SlotHandle,
        cell: CellCoord,
        slot: &WeaponSlotDef,
        area: SearchAreaDef,
        require_range: bool,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        spend(budget)?;
        let (Some(origin), Some(pose), Some(owner)) = (
            self.spatial_pose_slot(shooter),
            self.ground_pose_at_cell(cell),
            self.owner_slot(shooter),
        ) else {
            return Ok(false);
        };
        let Some(ability) = slot.ability else {
            return Ok(false);
        };
        // IndexTag and target filters select entities. A cell order has no
        // candidate entity; splash applies its own hit rules at commit time.
        if area
            .layer
            .is_some_and(|l| area_effects::layer(l) != Layer::Ground)
            || area.surface_id.is_some_and(|id| id != 0)
            || (require_range && !inside_area(area, origin, pose))
        {
            return Ok(false);
        }
        if !self
            .weapons
            .ground_possible
            .get(ability.0 as usize)
            .copied()
            .unwrap_or(true)
        {
            return Ok(false);
        }
        let event = Event {
            bucket: None,
            subject: SlotTarget::Entity(shooter),
            source: Some(shooter),
            caster_house: Some(owner),
            target: None,
            target_cell: Some(cell),
            depth: 0,
            sequence_parent: None,
        };
        for &condition in &slot.select_conditions {
            if !self.target_condition(event, condition, budget)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn weapon_entity_valid(
        &self,
        shooter: SlotHandle,
        target: SlotHandle,
        budget: &mut usize,
        check: EntityTargetCheck,
    ) -> Result<bool, ()> {
        let Some(template) = self.template_slot(shooter) else {
            return Ok(false);
        };
        let range = self.combined_modifier_bounded(shooter, ModifierKind::Range, budget)?;
        for &id in &self.rules.templates()[template.0 as usize].weapon_slots {
            spend(budget)?;
            let slot = &self.rules.weapon_slots[id.0 as usize];
            let mut area = slot.search_area.unwrap();
            area.radius = ((i128::from(area.radius) * i128::from(range)) >> 32)
                .clamp(0, i128::from(area_effects::MAX_RADIUS)) as i64;
            if self.weapon_target_matches(shooter, target, slot, area, check, budget)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(super) fn select_forced_weapon<const TRACE: bool>(
        &self,
        shooter: SlotHandle,
        target: ForceTarget,
        budget: &mut usize,
        ground_shots: &mut Vec<FireIntent>,
    ) -> Result<Option<FireIntent>, ()> {
        if self.spatial_pose_slot(shooter).is_none() {
            return Ok(None);
        }
        let Some(owner) = self.owner_slot(shooter) else {
            return Ok(None);
        };
        let entity =
            &self.rules.templates()[self.entities.templates[shooter.slot as usize].0 as usize];
        let rate = self.combined_modifier_bounded(shooter, ModifierKind::AttackSpeed, budget)?;
        let target_id = if TRACE {
            match target {
                ForceTarget::Entity(target) | ForceTarget::HostileEntity(target) => {
                    self.registry.id(target)
                }
                ForceTarget::Cell(_) => None,
            }
        } else {
            None
        };
        if rate == 0 {
            spend(budget)?;
            if TRACE {
                self.trace_weapon(
                    self.registry.id(shooter),
                    target_id,
                    None,
                    TraceWeaponOutcome::Disabled,
                );
            }
            return Ok(None);
        }
        let range = self.combined_modifier_bounded(shooter, ModifierKind::Range, budget)?;
        let mut has_ready = false;
        let initial_ground_shots = if TRACE { ground_shots.len() } else { 0 };
        for (weapon_index, id) in entity.weapon_slots.iter().enumerate() {
            spend(budget)?;
            if self
                .timers
                .due(
                    TimerTarget::Entity(shooter),
                    TimerKind::AbilityCooldown(weapon_index as u32),
                )
                .is_some_and(|due| due > self.frame)
            {
                continue;
            }
            if TRACE {
                has_ready = true;
            }
            let slot = &self.rules.weapon_slots[id.0 as usize];
            let ability_id = slot.ability.unwrap();
            let ability = &self.rules.abilities[ability_id.0 as usize];
            let mut area = slot.search_area.unwrap();
            area.radius = ((i128::from(area.radius) * i128::from(range)) >> 32)
                .clamp(0, i128::from(area_effects::MAX_RADIUS)) as i64;
            let allowed = match target {
                ForceTarget::Entity(entity) => self.weapon_target_matches(
                    shooter,
                    entity,
                    slot,
                    area,
                    EntityTargetCheck {
                        require_range: true,
                        default_relation: None,
                    },
                    budget,
                )?,
                ForceTarget::HostileEntity(entity) => {
                    self.hostile_attack_pair(shooter, entity)
                        && self.weapon_target_matches(
                            shooter,
                            entity,
                            slot,
                            area,
                            EntityTargetCheck {
                                require_range: true,
                                default_relation: Some(Relation::Enemy),
                            },
                            budget,
                        )?
                }
                ForceTarget::Cell(cell) => {
                    self.weapon_cell_matches(shooter, cell, slot, area, true, budget)?
                }
            };
            if !allowed {
                continue;
            }
            let firepower =
                self.combined_modifier_bounded(shooter, ModifierKind::WeaponDamage, budget)?;
            let cooldown = ((ability.cooldown.unwrap() as u128) << 32)
                .div_ceil(rate as u128)
                .min(u128::from(u64::MAX));
            let intent = FireIntent {
                source: shooter,
                target,
                source_owner: owner,
                target_owner: match target {
                    ForceTarget::Entity(target) | ForceTarget::HostileEntity(target) => {
                        self.owner_slot(target)
                    }
                    ForceTarget::Cell(_) => None,
                },
                ability: ability_id,
                firepower,
                weapon_index: weapon_index as u32,
                cooldown: cooldown as u64,
            };
            if matches!(target, ForceTarget::Cell(_)) {
                ground_shots.push(intent);
            } else {
                return Ok(Some(intent));
            }
        }
        if TRACE && ground_shots.len() == initial_ground_shots {
            let outcome = if !has_ready {
                TraceWeaponOutcome::Cooling
            } else {
                TraceWeaponOutcome::NoTarget
            };
            self.trace_weapon(self.registry.id(shooter), target_id, None, outcome);
        }
        Ok(None)
    }
}
