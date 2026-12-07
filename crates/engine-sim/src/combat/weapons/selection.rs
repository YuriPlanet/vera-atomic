// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(super) fn select_weapon<const TRACE: bool, const OBSERVE: bool>(
        &self,
        shooter: SlotHandle,
        budget: &mut usize,
        stats: &mut crate::FrameStats,
    ) -> Result<WeaponSelection, ()> {
        let entity =
            &self.rules.templates()[self.entities.templates[shooter.slot as usize].0 as usize];
        let rate = self.combined_modifier_bounded(shooter, ModifierKind::AttackSpeed, budget)?;
        let combat_move = self.combat_move_enabled(shooter);
        if rate == 0 && !combat_move {
            spend(budget)?;
            if TRACE {
                self.trace_weapon(
                    self.registry.id(shooter),
                    None,
                    None,
                    TraceWeaponOutcome::Disabled,
                );
            }
            return Ok(WeaponSelection {
                shot: None,
                threat: None,
            });
        }
        let range = self.combined_modifier_bounded(shooter, ModifierKind::Range, budget)?;
        let mut threat = None;
        let mut has_ready = false;
        let mut condition_failure = None;
        for (weapon_index, id) in entity.weapon_slots.iter().enumerate() {
            if *budget == 0 {
                return Err(());
            }
            *budget -= 1;
            let cooling = self
                .weapon_cooldown_due(shooter, weapon_index as u32)
                .is_some_and(|due| due > self.frame);
            let mut ready = rate != 0
                && !cooling
                && !self.weapon_retrigger_suppressed(shooter, weapon_index as u32)
                && self
                    .weapon_operation(shooter, weapon_index as u32)
                    .is_none();
            if TRACE {
                has_ready |= ready;
            }
            if !ready && (!combat_move || threat.is_some()) {
                continue;
            }
            let slot = &self.rules.weapon_slots[id.0 as usize];
            let ability_id = slot.ability.unwrap();
            let ability = &self.rules.abilities[ability_id.0 as usize];
            if ready && !self.weapon_queue_available(shooter, ability_id, budget)? {
                ready = false;
                if !combat_move || threat.is_some() {
                    continue;
                }
            }
            if ready
                && ability.cost.is_some()
                && !self.weapon_can_pay(shooter, ability_id, weapon_index as u32, budget)?
            {
                ready = false;
                if !combat_move || threat.is_some() {
                    continue;
                }
            }
            let mut area = slot.search_area.unwrap();
            let base_range = range_base(area.radius, range);
            let event = Event {
                bucket: None,
                subject: SlotTarget::Entity(shooter),
                source: Some(shooter),
                caster_house: self.owner_slot(shooter),
                target: None,
                target_cell: None,
                depth: 0,
                sequence_parent: None,
            };
            let mut best = None;
            let source_pose = self.spatial_pose_slot(shooter).ok_or(())?;
            let discovery_event = event;
            let exact_area = area;
            area.radius = elevation_radius(base_range, self.weapons.maximum_elevation_range);
            self.visit_area_matches(
                shooter,
                event,
                area,
                Some(Relation::Enemy),
                budget,
                |candidate, event, contact, budget| {
                    if OBSERVE {
                        stats.weapon_candidates += 1;
                    }
                    let target = candidate.entity;
                    if !self.visible_to_slot(
                        self.entities.owners[shooter.slot as usize],
                        target,
                        budget,
                    )? {
                        return Ok(());
                    }
                    let mut target_area = exact_area;
                    target_area.radius = elevation_radius(
                        base_range,
                        elevation_factor(
                            &self.rules.elevation_model.range_by_delta,
                            source_pose.z,
                            contact.z,
                        ),
                    );
                    let geometry =
                        self.area_geometry(shooter, source_pose, discovery_event, target_area)?;
                    // The existing contact is already the nearest footprint
                    // cell. Radial shapes can check it directly; directional
                    // shapes may need a different cell that satisfies the arc.
                    let inside = match target_area.shape {
                        engine_schema::AreaShape::Cylinder | engine_schema::AreaShape::Sphere => {
                            geometry.distance_squared(contact).is_some()
                        }
                        _ => self
                            .weapon_area_contact_pose(source_pose, target, geometry, budget)?
                            .is_some(),
                    };
                    if !inside {
                        return Ok(());
                    }
                    if area.target_filter.is_none()
                        && slot.target_filter.is_none()
                        && ability.target_filter.is_none()
                        && self.house_setup[self.entities.owners[shooter.slot as usize].0 as usize]
                            .alliance
                            == self.house_setup
                                [self.entities.owners[target.slot as usize].0 as usize]
                                .alliance
                    {
                        return Ok(());
                    }
                    for &condition in &slot.select_conditions {
                        if !self.target_condition(event, condition, budget)? {
                            if TRACE && ready && condition_failure.is_none() {
                                condition_failure = Some((ability_id, condition, target));
                            }
                            return Ok(());
                        }
                    }
                    if ready
                        && !ability.start_conditions.is_empty()
                        && !self.weapon_start_allowed(ability_id, event, budget)?
                    {
                        return Ok(());
                    }
                    if !self.target_filter(
                        slot.target_filter
                            .map(|id| &self.rules.filters[id.0 as usize]),
                        event,
                        shooter,
                        target,
                        Some(Relation::Enemy),
                        budget,
                    )? || !self.target_filter(
                        ability
                            .target_filter
                            .map(|id| &self.rules.filters[id.0 as usize]),
                        event,
                        shooter,
                        target,
                        Some(Relation::Enemy),
                        budget,
                    )? {
                        return Ok(());
                    }
                    if !self.automatic_hit_possible(ability_id, target, budget)? {
                        return Ok(());
                    }
                    if best.is_none_or(|previous| candidate < previous) {
                        best = Some(candidate);
                    }
                    Ok(())
                },
            )?;
            if let Some(candidate) = best {
                let target = candidate.entity;
                if combat_move && threat.is_none() {
                    threat = Some(target);
                }
                if !ready {
                    continue;
                }
                let firepower =
                    self.combined_modifier_bounded(shooter, ModifierKind::WeaponDamage, budget)?;
                let base = ability.cooldown.unwrap_or(0) as u128;
                let cooldown = (base << 32)
                    .div_ceil(rate as u128)
                    .min(u128::from(u64::MAX));
                return Ok(WeaponSelection {
                    shot: Some(FireIntent {
                        source: shooter,
                        target: ForceTarget::Entity(target),
                        source_owner: self.entities.owners[shooter.slot as usize],
                        target_owner: self.owner_slot(target),
                        ability: ability_id,
                        firepower,
                        weapon_index: weapon_index as u32,
                        cooldown: cooldown as u64,
                        automatic: true,
                    }),
                    threat,
                });
            }
        }
        if TRACE {
            let (ability, target, outcome) =
                if let Some((ability, condition, target)) = condition_failure {
                    (
                        Some(ability),
                        self.registry.id(target),
                        TraceWeaponOutcome::SelectCondition(condition),
                    )
                } else {
                    let outcome = if rate == 0 {
                        TraceWeaponOutcome::Disabled
                    } else if !has_ready {
                        TraceWeaponOutcome::Cooling
                    } else {
                        TraceWeaponOutcome::NoTarget
                    };
                    let ability = entity
                        .weapon_slots
                        .first()
                        .filter(|_| entity.weapon_slots.len() == 1)
                        .and_then(|id| self.rules.weapon_slots[id.0 as usize].ability);
                    (ability, None, outcome)
                };
            self.trace_weapon(self.registry.id(shooter), target, ability, outcome);
        }
        Ok(WeaponSelection { shot: None, threat })
    }
}
