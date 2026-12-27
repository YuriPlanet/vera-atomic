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
        self.point_target_matches(
            shooter,
            ForceTarget::Cell(cell),
            ability,
            area,
            (require_range, true),
            budget,
        )
    }

    pub(super) fn weapon_surface_matches(
        &self,
        shooter: SlotHandle,
        target: SurfaceTarget,
        ability: (AbilityId, &AbilityDef),
        area: (SearchAreaDef, i128),
        require_range: bool,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        self.point_target_matches(
            shooter,
            ForceTarget::Surface(target),
            ability,
            area,
            (require_range, true),
            budget,
        )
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
        self.point_target_matches(
            shooter,
            ForceTarget::Cell(cell),
            ability,
            area,
            mode,
            budget,
        )
    }

    pub(super) fn point_target_matches(
        &self,
        shooter: SlotHandle,
        target: ForceTarget,
        ability: (AbilityId, &AbilityDef),
        area: (SearchAreaDef, i128),
        mode: (bool, bool),
        budget: &mut usize,
    ) -> Result<bool, ()> {
        spend(budget)?;
        let (require_range, require_ground_effect) = mode;
        let (area, base_range) = area;
        let (Some(origin), Some(pose), Some(owner)) = (
            self.weapon_pose(shooter),
            match target {
                ForceTarget::Cell(cell) => self.ground_pose_at_cell(cell),
                ForceTarget::Surface(target) => self.surface_target_pose(target),
                _ => None,
            },
            self.owner_slot(shooter),
        ) else {
            return Ok(false);
        };
        let (ability_id, ability) = ability;
        if ability.activation.sustain.is_some() {
            return Ok(false);
        }
        // IndexTag and target filters select entities. A point target has no
        // candidate entity; area effects apply their own hit rules at commit time.
        if area
            .layer
            .is_some_and(|l| area_effects::layer(l) != Layer::Ground)
            || area.surface_id.is_some_and(|id| id != pose.surface_id)
            || (require_range
                && self
                    .area_geometry(
                        shooter,
                        origin,
                        target.event(shooter, Some(owner)),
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
        let event = target.event(shooter, Some(owner));
        for &condition in &ability.select_conditions {
            if !self.target_condition(event, condition, budget)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Returns the first admissible slot in authored order. Pursuit and order
    /// feedback use this independent of reload or current trigger availability.
    pub(super) fn weapon_for_target(
        &self,
        shooter: SlotHandle,
        target: ForceTarget,
        budget: &mut usize,
        require_range: bool,
        intent: TargetIntent,
    ) -> Result<Option<AbilityId>, ()> {
        let Some(template) = self.template_slot(shooter) else {
            return Ok(None);
        };
        let range = self.combined_modifier_bounded(shooter, ModifierKind::Range, budget)?;
        for &id in &self.rules.templates()[template.0 as usize].abilities {
            spend(budget)?;
            let ability = &self.rules.abilities[id.0 as usize];
            let Some(search) = ability.search_area else {
                continue;
            };
            let area = self.rules.search_areas[search.0 as usize];
            let area = (area, self.weapon_radius(shooter, area.radius, range));
            let valid = match target {
                ForceTarget::Entity(entity) | ForceTarget::HostileEntity(entity) => self
                    .weapon_target_matches(
                        shooter,
                        entity,
                        ability,
                        area,
                        EntityTargetCheck {
                            require_range,
                            default_relation: matches!(target, ForceTarget::HostileEntity(_))
                                .then_some(Relation::Enemy),
                            intent,
                        },
                        budget,
                    )?,
                ForceTarget::Cell(_) | ForceTarget::Surface(_) => self.point_target_matches(
                    shooter,
                    target,
                    (id, ability),
                    area,
                    (require_range, true),
                    budget,
                )?,
            };
            if valid {
                return Ok(Some(id));
            }
        }
        Ok(None)
    }

    pub(in crate::combat::weapons) fn select_forced_weapon<const TRACE: bool>(
        &self,
        shooter: SlotHandle,
        target: ForceTarget,
        budget: &mut usize,
        ground_shots: &mut Vec<FireIntent>,
    ) -> Result<ForcedSelection, ()> {
        if self.weapon_pose(shooter).is_none() {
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
                ForceTarget::Cell(_) | ForceTarget::Surface(_) => None,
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
            let area = (area, self.weapon_radius(shooter, area.radius, range));
            let allowed = match target {
                ForceTarget::Entity(entity) => self.weapon_target_matches(
                    shooter,
                    entity,
                    ability,
                    area,
                    EntityTargetCheck {
                        require_range: true,
                        default_relation: None,
                        intent: TargetIntent::Command,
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
                                intent: TargetIntent::Command,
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
                ForceTarget::Surface(target) => self.weapon_surface_matches(
                    shooter,
                    target,
                    (ability_id, ability),
                    area,
                    true,
                    budget,
                )?,
            };
            if !allowed {
                continue;
            }
            if !ability.costs().is_empty() || !ability.start_conditions.is_empty() {
                let event = target.event(shooter, Some(owner));
                if !self.weapon_can_pay(shooter, ability_id, budget)?
                    || !self.weapon_start_allowed(ability_id, event, budget)?
                {
                    continue;
                }
            }
            let firepower =
                self.combined_modifier_bounded(shooter, ModifierKind::WeaponDamage, budget)?;
            let firepower = self.weapon_firepower(shooter, firepower);
            let cooldown = scaled_cooldown(ability.cooldown.frames() as u64, rate)
                .expect("ready ability has positive attack speed");
            let (origin, port) = self.weapon_origin_and_port(shooter);
            let intent = FireIntent {
                source: shooter,
                origin,
                port,
                target,
                source_owner: owner,
                target_owner: match target {
                    ForceTarget::Entity(target) | ForceTarget::HostileEntity(target) => {
                        self.owner_slot(target)
                    }
                    ForceTarget::Cell(_) | ForceTarget::Surface(_) => None,
                },
                ability: ability_id,
                firepower,
                priority: priority as u32,
                cooldown,
                automatic: false,
            };
            if matches!(target, ForceTarget::Cell(_) | ForceTarget::Surface(_))
                || retry_gated
                || !ability.costs().is_empty()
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
