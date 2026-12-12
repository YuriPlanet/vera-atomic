// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(super) fn weapon_cell_matches(
        &self,
        shooter: SlotHandle,
        cell: CellCoord,
        ability: (AbilityId, &AbilityDef),
        area: (SearchAreaDef, i128),
        require_range: bool,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        self.cell_target_matches(shooter, cell, ability, area, (require_range, true), budget)
    }

    /// Manual stages need the same geometry, but may acquire an entity in a
    /// later stage without a ground-trigger automatic acquisition path.
    pub(super) fn cell_target_matches(
        &self,
        shooter: SlotHandle,
        cell: CellCoord,
        ability: (AbilityId, &AbilityDef),
        area: (SearchAreaDef, i128),
        mode: (bool, bool),
        budget: &mut usize,
    ) -> Result<bool, ()> {
        spend(budget)?;
        let (require_range, require_ground_effect) = mode;
        let (area, base_range) = area;
        let (Some(origin), Some(pose), Some(owner)) = (
            self.spatial_pose_slot(shooter),
            self.ground_pose_at_cell(cell),
            self.owner_slot(shooter),
        ) else {
            return Ok(false);
        };
        let (ability_id, ability) = ability;
        // IndexTag and target filters select entities. A cell order has no
        // candidate entity; area effects apply their own hit rules at commit time.
        if area
            .layer
            .is_some_and(|l| area_effects::layer(l) != Layer::Ground)
            || area.surface_id.is_some_and(|id| id != 0)
            || (require_range
                && self
                    .area_geometry(
                        shooter,
                        origin,
                        Event {
                            bucket: None,
                            subject: SlotTarget::Entity(shooter),
                            source: Some(shooter),
                            caster_house: Some(owner),
                            target: None,
                            target_cell: Some(cell),
                            depth: 0,
                            sequence_parent: None,
                        },
                        SearchAreaDef {
                            radius: elevation_radius(
                                base_range,
                                elevation_factor(
                                    &self.rules.elevation_model.range_by_delta,
                                    origin.z,
                                    pose.z,
                                ),
                            ),
                            ..area
                        },
                    )?
                    .distance_squared(pose)
                    .is_none())
        {
            return Ok(false);
        }
        if require_ground_effect
            && !self
                .weapons
                .ground_possible
                .get(ability_id.0 as usize)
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
        for &condition in &ability.select_conditions {
            if !self.target_condition(event, condition, budget)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub(super) fn weapon_entity_valid(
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
        for &id in &self.rules.templates()[template.0 as usize].abilities {
            spend(budget)?;
            let ability = &self.rules.abilities[id.0 as usize];
            if ability.search_area.is_none() {
                continue;
            }
            let area = self.rules.search_areas[ability.search_area.unwrap().0 as usize];
            let area = (area, range_base(area.radius, range));
            if self.weapon_target_matches(shooter, target, ability, area, check, budget)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(in crate::combat::weapons) fn select_forced_weapon<const TRACE: bool>(
        &self,
        shooter: SlotHandle,
        target: ForceTarget,
        budget: &mut usize,
        ground_shots: &mut Vec<FireIntent>,
    ) -> Result<ForcedSelection, ()> {
        if self.spatial_pose_slot(shooter).is_none() {
            return Ok(ForcedSelection::Ready(None));
        }
        let Some(owner) = self.owner_slot(shooter) else {
            return Ok(ForcedSelection::Ready(None));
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
            return Ok(ForcedSelection::Disabled);
        }
        let range = self.combined_modifier_bounded(shooter, ModifierKind::Range, budget)?;
        let mut has_ready = false;
        let initial_ground_shots = if TRACE { ground_shots.len() } else { 0 };
        let mut retry_gated = false;
        for (priority, &ability_id) in entity.abilities.iter().enumerate() {
            spend(budget)?;
            let ability = &self.rules.abilities[ability_id.0 as usize];
            if ability.search_area.is_none() {
                continue;
            }
            if self.weapon_retrigger_suppressed(shooter, ability_id)
                || self.ability_in_flight_bounded(shooter, ability_id, budget)?
            {
                continue;
            }
            if self.ability_cooldown_due(shooter, ability_id).is_some() {
                continue;
            }
            if TRACE {
                has_ready = true;
            }
            if !self.weapon_queue_available(shooter, ability_id, budget)? {
                continue;
            }
            let area = self.rules.search_areas[ability.search_area.unwrap().0 as usize];
            let area = (area, range_base(area.radius, range));
            let allowed = match target {
                ForceTarget::Entity(entity) => self.weapon_target_matches(
                    shooter,
                    entity,
                    ability,
                    area,
                    EntityTargetCheck {
                        require_range: true,
                        default_relation: None,
                        aim_at_target: true,
                    },
                    budget,
                )?,
                ForceTarget::HostileEntity(entity) => {
                    self.hostile_attack_pair(shooter, entity)
                        && self.weapon_target_matches(
                            shooter,
                            entity,
                            ability,
                            area,
                            EntityTargetCheck {
                                require_range: true,
                                default_relation: Some(Relation::Enemy),
                                aim_at_target: true,
                            },
                            budget,
                        )?
                }
                ForceTarget::Cell(cell) => self.weapon_cell_matches(
                    shooter,
                    cell,
                    (ability_id, ability),
                    area,
                    true,
                    budget,
                )?,
            };
            if !allowed {
                continue;
            }
            if ability.cost().is_some() || !ability.start_conditions.is_empty() {
                let event = Event {
                    bucket: None,
                    subject: SlotTarget::Entity(shooter),
                    source: Some(shooter),
                    caster_house: Some(owner),
                    target: match target {
                        ForceTarget::Entity(target) | ForceTarget::HostileEntity(target) => {
                            Some(target)
                        }
                        ForceTarget::Cell(_) => None,
                    },
                    target_cell: match target {
                        ForceTarget::Cell(cell) => Some(cell),
                        _ => None,
                    },
                    depth: 0,
                    sequence_parent: None,
                };
                if !self.weapon_can_pay(shooter, ability_id, budget)?
                    || !self.weapon_start_allowed(ability_id, event, budget)?
                {
                    continue;
                }
            }
            let firepower =
                self.combined_modifier_bounded(shooter, ModifierKind::WeaponDamage, budget)?;
            let cooldown = scaled_cooldown(ability.cooldown.unwrap_or(0) as u64, rate)
                .expect("ready ability has positive attack speed");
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
                priority: priority as u32,
                cooldown,
                automatic: false,
            };
            if matches!(target, ForceTarget::Cell(_))
                || retry_gated
                || ability.cost().is_some()
                || !ability.start_conditions.is_empty()
            {
                ground_shots.push(intent);
                retry_gated = true;
            } else {
                return Ok(ForcedSelection::Ready(Some(intent)));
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
        Ok(ForcedSelection::Ready(None))
    }
}
