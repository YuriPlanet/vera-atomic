// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    /// Guard and attack-move own their target search. A passenger
    /// in a firing port has no independent travel order while embarked.
    fn can_acquire(
        &self,
        shooter: SlotHandle,
        combat_move: bool,
        policy: engine_schema::Acquisition,
    ) -> bool {
        use engine_schema::Acquisition;
        combat_move
            || match policy {
                Acquisition::Always => true,
                Acquisition::Stationary => {
                    !self.is_spatial(shooter) || self.navigation_idle(shooter)
                }
                Acquisition::CombatOrder => false,
            }
    }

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
        if self.recovering(shooter)
            || rate == 0 && !combat_move
            || !self.can_acquire(shooter, combat_move, entity.acquire)
        {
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
        for (priority, &ability_id) in entity.abilities.iter().enumerate() {
            if *budget == 0 {
                return Err(());
            }
            *budget -= 1;
            let ability = &self.rules.abilities[ability_id.0 as usize];
            if ability.search_area.is_none() {
                continue;
            }
            if !ability
                .activation
                .triggers
                .is_some_and(engine_schema::TriggerMode::allows_auto)
            {
                continue;
            }
            let cooling = self.ability_cooldown_due(shooter, ability_id).is_some();
            let mut ready = rate != 0
                && !cooling
                && !self.weapon_retrigger_suppressed(shooter, ability_id)
                && !self.ability_in_flight_bounded(shooter, ability_id, budget)?;
            if TRACE {
                has_ready |= ready;
            }
            if !ready && (!combat_move || threat.is_some()) {
                continue;
            }
            if ready && !self.weapon_queue_available(shooter, ability_id, budget)? {
                ready = false;
                if !combat_move || threat.is_some() {
                    continue;
                }
            }
            if ready
                && !ability.costs().is_empty()
                && !self.weapon_can_pay(shooter, ability_id, budget)?
            {
                ready = false;
                if !combat_move || threat.is_some() {
                    continue;
                }
            }
            let base_range = {
                let area = self.rules.search_areas[ability.search_area.unwrap().0 as usize];
                self.weapon_radius(shooter, area.radius, range)
            };
            let source_pose = self.weapon_pose(shooter).ok_or(())?;
            let mut failure = None;
            let best = self.best_automatic_target::<OBSERVE>(
                shooter,
                ability_id,
                ability,
                base_range,
                source_pose,
                ready,
                TRACE && ready,
                &mut failure,
                budget,
                stats,
            )?;
            if TRACE
                && ready
                && condition_failure.is_none()
                && let Some((condition, target)) = failure
            {
                condition_failure = Some((ability_id, condition, target));
            }
            if let Some(target) = best {
                if combat_move && threat.is_none() {
                    threat = Some(target);
                }
                if !ready {
                    continue;
                }
                let firepower =
                    self.combined_modifier_bounded(shooter, ModifierKind::WeaponDamage, budget)?;
                let firepower = self.weapon_firepower(shooter, firepower);
                let cooldown = scaled_cooldown(ability.cooldown.frames() as u64, rate)
                    .expect("ready ability has positive attack speed");
                let (origin, port) = self.weapon_origin_and_port(shooter);
                return Ok(WeaponSelection {
                    shot: Some(FireIntent {
                        source: shooter,
                        origin,
                        port,
                        target: ForceTarget::Entity(target),
                        source_owner: self.entities.owners[shooter.slot as usize],
                        target_owner: self.owner_slot(target),
                        ability: ability_id,
                        firepower,
                        priority: priority as u32,
                        cooldown,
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
                    let mut mounted = weapon_abilities(&self.rules, entity);
                    let ability = mounted
                        .next()
                        .map(|(id, _)| id)
                        .filter(|_| mounted.next().is_none());
                    (ability, None, outcome)
                };
            self.trace_weapon(self.registry.id(shooter), target, ability, outcome);
        }
        Ok(WeaponSelection { shot: None, threat })
    }

    /// Shared bounded candidate scan. Cooldown, payment and queue availability
    /// stay at the caller so engagement can ask whether a current weapon stage
    /// still has a valid target during aiming, burst gaps and reload.
    #[allow(clippy::too_many_arguments)]
    fn best_automatic_target<const OBSERVE: bool>(
        &self,
        shooter: SlotHandle,
        ability_id: AbilityId,
        ability: &engine_schema::AbilityDef,
        base_range: i128,
        source_pose: crate::SpatialPose,
        check_start: bool,
        record_failure: bool,
        failure: &mut Option<(Condition, SlotHandle)>,
        budget: &mut usize,
        stats: &mut crate::FrameStats,
    ) -> Result<Option<SlotHandle>, ()> {
        let mut area = self.rules.search_areas[ability.search_area.unwrap().0 as usize];
        let event = Event {
            bucket: None,
            subject: SlotTarget::Entity(shooter),
            source: Some(shooter),
            caster_house: self.owner_slot(shooter),
            target: None,
            target_cell: None,
            target_surface: None,
            depth: 0,
            sequence_parent: None,
        };
        let discovery_event = event;
        let exact_area = area;
        area.radius = elevation_radius(base_range, self.weapons.maximum_elevation_range);
        let owner = self.entities.owners[shooter.slot as usize];
        let mut best = None;
        self.visit_area_matches_at(
            (shooter, source_pose),
            event,
            area,
            (Some(Relation::Enemy), true),
            budget,
            |candidate, event, contact, budget| {
                if OBSERVE {
                    stats.weapon_candidates += 1;
                }
                let target = candidate.entity;
                if !self.identity_permits_attack(owner, shooter, target, false, budget)? {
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
                    && ability.target_filter.is_none()
                    && !self.automatic_attack_pair(shooter, target)
                {
                    return Ok(());
                }
                for &condition in &ability.select_conditions {
                    if !self.target_condition(event, condition, budget)? {
                        if record_failure && failure.is_none() {
                            *failure = Some((condition, target));
                        }
                        return Ok(());
                    }
                }
                if check_start
                    && !ability.start_conditions.is_empty()
                    && !self.weapon_start_allowed(ability_id, event, budget)?
                {
                    return Ok(());
                }
                if !self.target_filter(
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
        Ok(best.map(|candidate| candidate.entity))
    }

    /// Whether a current-stage automatic weapon has a valid target in range.
    /// This ignores reload and cooldown keys so rate-up survives rearm/bursts.
    pub(super) fn weapon_engaged_for_shooter(
        &self,
        shooter: SlotHandle,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let template = self.entities.templates[shooter.slot as usize];
        let entity = &self.rules.templates()[template.0 as usize];
        let rate = self.combined_modifier_bounded(shooter, ModifierKind::AttackSpeed, budget)?;
        let combat_move = self.combat_move_enabled(shooter);
        if self.recovering(shooter)
            || rate == 0 && !combat_move
            || !self.can_acquire(shooter, combat_move, entity.acquire)
        {
            return Ok(false);
        }
        let range = self.combined_modifier_bounded(shooter, ModifierKind::Range, budget)?;
        let Some(source_pose) = self.weapon_pose(shooter) else {
            return Ok(false);
        };
        for &ability_id in &entity.abilities {
            if *budget == 0 {
                return Err(());
            }
            *budget -= 1;
            let ability = &self.rules.abilities[ability_id.0 as usize];
            let Some(area_id) = ability.search_area else {
                continue;
            };
            if !ability
                .activation
                .triggers
                .is_some_and(engine_schema::TriggerMode::allows_auto)
            {
                continue;
            }
            let area = self.rules.search_areas[area_id.0 as usize];
            let base_range = self.weapon_radius(shooter, area.radius, range);
            if self
                .best_automatic_target::<false>(
                    shooter,
                    ability_id,
                    ability,
                    base_range,
                    source_pose,
                    true,
                    false,
                    &mut None,
                    budget,
                    &mut crate::FrameStats::default(),
                )?
                .is_some()
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
