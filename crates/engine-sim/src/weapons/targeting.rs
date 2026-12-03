// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared single-target weapon checks for orders and bounded pursuit.
use super::*;
use engine_schema::{SearchAreaDef, WeaponSlotDef};

#[derive(Clone, Copy)]
struct EntityTargetCheck {
    require_range: bool,
    default_relation: Option<Relation>,
    aim_at_target: bool,
}

impl Sim {
    pub(crate) fn has_occupied_multi_cell_footprint(
        &self,
        target: SlotHandle,
        pose: SpatialPose,
    ) -> bool {
        spatial::is_base_ground(pose)
            && self.template_slot(target).is_some_and(|template| {
                self.rules.templates()[template.0 as usize].footprint.len() > 1
            })
            && self.movement.occupant(pose.position.cell_floor()) == Some(target)
    }
    /// Return the nearest occupied footprint cell, retaining the target's
    /// layer and height. Ordinary and unoccupied entities retain their pose.
    pub(crate) fn weapon_contact_pose(
        &self,
        origin: SpatialPose,
        target: SlotHandle,
        budget: &mut usize,
    ) -> Result<Option<(SpatialPose, CellCoord)>, ()> {
        self.weapon_contact_pose_filtered(origin, target, None, budget)
    }

    pub(super) fn weapon_area_contact_pose(
        &self,
        origin: SpatialPose,
        target: SlotHandle,
        area: spatial::SearchArea,
        budget: &mut usize,
    ) -> Result<Option<(SpatialPose, CellCoord)>, ()> {
        self.weapon_contact_pose_filtered(origin, target, Some(area), budget)
    }

    fn weapon_contact_pose_filtered(
        &self,
        origin: SpatialPose,
        target: SlotHandle,
        area: Option<spatial::SearchArea>,
        budget: &mut usize,
    ) -> Result<Option<(SpatialPose, CellCoord)>, ()> {
        let Some(pose) = self.spatial_pose_slot(target) else {
            return Ok(None);
        };
        let anchor = pose.position.cell_floor();
        let Some(template) = self.template_slot(target) else {
            return Ok(None);
        };
        let footprint = &self.rules.templates()[template.0 as usize].footprint;
        if !self.has_occupied_multi_cell_footprint(target, pose) {
            return Ok(area
                .is_none_or(|area| area.distance_squared(pose).is_some())
                .then_some((pose, anchor)));
        }
        let mut best = None;
        for &(dx, dy) in footprint {
            spend(budget)?;
            let (Some(x), Some(y)) = (anchor.x.checked_add(dx), anchor.y.checked_add(dy)) else {
                continue;
            };
            let cell = CellCoord { x, y };
            if self.movement.occupant(cell) != Some(target) {
                continue;
            }
            let position = Position {
                x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
                y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
            };
            if area.is_some_and(|area| {
                area.distance_squared(SpatialPose { position, ..pose })
                    .is_none()
            }) {
                continue;
            }
            let dx = i128::from(origin.position.x.to_bits()) - i128::from(position.x.to_bits());
            let dy = i128::from(origin.position.y.to_bits()) - i128::from(position.y.to_bits());
            let Some(distance) = dx
                .checked_mul(dx)
                .and_then(|x| dy.checked_mul(dy).and_then(|y| x.checked_add(y)))
            else {
                continue;
            };
            let candidate = (distance, y, x, cell, position);
            if best
                .as_ref()
                .is_none_or(|old: &(i128, i32, i32, CellCoord, Position)| {
                    (candidate.0, candidate.1, candidate.2) < (old.0, old.1, old.2)
                })
            {
                best = Some(candidate);
            }
        }
        Ok(best.map(|(_, _, _, cell, position)| (SpatialPose { position, ..pose }, cell)))
    }

    /// Checks the same layer, membership and authored filters as area discovery.
    /// Forced fire passes no default relation; explicit relation filters still apply.
    fn weapon_target_matches(
        &self,
        shooter: SlotHandle,
        target: SlotHandle,
        slot: &WeaponSlotDef,
        area: (SearchAreaDef, i128),
        check: EntityTargetCheck,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        spend(budget)?;
        if !self.visible_to_slot(self.entities.owners[shooter.slot as usize], target, budget)? {
            return Ok(false);
        }
        let (area, base_range) = area;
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
        let mut target_area = area;
        target_area.radius = elevation_radius(
            base_range,
            elevation_factor(
                &self.rules.elevation_model.range_by_delta,
                origin.z,
                target_pose.z,
            ),
        );
        if check.require_range {
            let event = Event {
                bucket: None,
                subject: SlotTarget::Entity(shooter),
                source: Some(shooter),
                caster_house: self.owner_slot(shooter),
                target: check.aim_at_target.then_some(target),
                target_cell: None,
                depth: 0,
                sequence_parent: None,
            };
            let geometry = self.area_geometry(shooter, origin, event, target_area)?;
            if self
                .weapon_area_contact_pose(origin, target, geometry, budget)?
                .is_none()
            {
                return Ok(false);
            }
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
                aim_at_target: true,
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
                aim_at_target: true,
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
            let area = slot.search_area.unwrap();
            let area = (area, range_base(area.radius, range));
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
        area: (SearchAreaDef, i128),
        require_range: bool,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        spend(budget)?;
        let (area, base_range) = area;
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
            let area = slot.search_area.unwrap();
            let area = (area, range_base(area.radius, range));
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
        burst: Option<(u32, bool)>,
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
        let start = burst.map_or(0, |(index, _)| index as usize);
        let end = burst.map_or(entity.weapon_slots.len(), |_| start.saturating_add(1));
        let slots = entity.weapon_slots.get(start..end).unwrap_or(&[]);
        let mut retry_gated = false;
        for (offset, id) in slots.iter().enumerate() {
            let weapon_index = start + offset;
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
            let area = slot.search_area.unwrap();
            let area = (area, range_base(area.radius, range));
            let allowed = match target {
                ForceTarget::Entity(entity) => self.weapon_target_matches(
                    shooter,
                    entity,
                    slot,
                    area,
                    EntityTargetCheck {
                        require_range: true,
                        default_relation: burst
                            .is_some_and(|(_, automatic)| automatic)
                            .then_some(Relation::Enemy),
                        aim_at_target: !burst.is_some_and(|(_, automatic)| automatic),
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
                                aim_at_target: !burst.is_some_and(|(_, automatic)| automatic),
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
            if ability.cost.is_some() || !ability.start_conditions.is_empty() {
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
            if burst.is_some_and(|(_, automatic)| automatic)
                && let ForceTarget::Entity(target) | ForceTarget::HostileEntity(target) = target
                && !self.automatic_hit_possible(ability_id, target, budget)?
            {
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
                automatic: burst.is_some_and(|(_, automatic)| automatic),
            };
            if matches!(target, ForceTarget::Cell(_))
                || retry_gated
                || ability.cost.is_some()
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
