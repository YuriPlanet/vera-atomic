// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared single-target weapon checks for orders and bounded pursuit.
mod selection;

use super::*;
use engine_schema::{AbilityDef, SearchAreaDef};

#[derive(Clone, Copy)]
enum TargetIntent {
    Automatic,
    Response,
    Command,
}

#[derive(Clone, Copy)]
struct EntityTargetCheck {
    require_range: bool,
    default_relation: Option<Relation>,
    intent: TargetIntent,
}

impl Sim {
    /// Validate the first explicit target using the same geometry and filters
    /// as weapon acquisition, without imposing them on later cast stages.
    pub(crate) fn ability_selected_target_valid(
        &self,
        caster: SlotHandle,
        ability: AbilityId,
        target: Option<SlotHandle>,
        cell: Option<CellCoord>,
        surface: Option<SurfaceTarget>,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let Some(definition) = self.rules.abilities.get(ability.0 as usize) else {
            return Ok(false);
        };
        let Some(area) = definition
            .search_area
            .and_then(|id| self.rules.search_areas.get(id.0 as usize))
            .copied()
        else {
            return Ok(false);
        };
        let range = self.combined_modifier_bounded(caster, ModifierKind::Range, budget)?;
        let area = (area, self.weapon_radius(caster, area.radius, range));
        if let Some(target) = target {
            self.weapon_target_matches(
                caster,
                target,
                definition,
                area,
                EntityTargetCheck {
                    require_range: true,
                    default_relation: None,
                    intent: TargetIntent::Command,
                },
                budget,
            )
        } else if let Some(surface) = surface {
            self.point_target_matches(
                caster,
                ForceTarget::Surface(surface),
                (ability, definition),
                area,
                (true, false),
                budget,
            )
        } else if let Some(cell) = cell {
            self.cell_target_matches(
                caster,
                cell,
                (ability, definition),
                area,
                (true, false),
                budget,
            )
        } else {
            Ok(false)
        }
    }
    /// Recheck the exact selected slot and retained target before an operation advances.
    pub(crate) fn validate_weapon_trigger(
        &self,
        trigger: crate::operation_store::WeaponTrigger,
        ability: AbilityId,
        source_owner: HouseId,
        channel: Option<engine_schema::SustainDef>,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let shooter = trigger.shooter;
        let Some(template) = self.template_slot(shooter) else {
            return Ok(false);
        };
        let mut mounted = false;
        for &candidate in &self.rules.templates()[template.0 as usize].abilities {
            spend(budget)?;
            if candidate == ability {
                mounted = true;
                break;
            }
        }
        if !mounted {
            return Ok(false);
        }
        self.validate_mounted_weapon_trigger(trigger, ability, source_owner, channel, budget)
    }

    /// The caller has just checked the live template's authored ability index.
    pub(super) fn validate_mounted_weapon_trigger(
        &self,
        trigger: crate::operation_store::WeaponTrigger,
        ability: AbilityId,
        source_owner: HouseId,
        channel: Option<engine_schema::SustainDef>,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let shooter = trigger.shooter;
        if self.owner_slot(shooter) != Some(source_owner)
            || self.weapon_origin_and_port(shooter) != (trigger.origin, trigger.port)
            || (trigger.port.is_some() && !self.port_available(shooter, channel.is_some()))
            || self.weapon_pose(shooter).is_none()
        {
            return Ok(false);
        }
        let Some(definition) = self.rules.abilities.get(ability.0 as usize) else {
            return Ok(false);
        };
        let Some(area) = channel
            .map(|s| s.area)
            .or(definition.search_area)
            .and_then(|id| self.rules.search_areas.get(id.0 as usize))
            .copied()
        else {
            return Ok(false);
        };
        if channel.is_some()
            && self.combined_modifier_bounded(shooter, ModifierKind::AttackSpeed, budget)? == 0
        {
            return Ok(false);
        }
        let range = self.combined_modifier_bounded(shooter, ModifierKind::Range, budget)?;
        let area = (area, self.weapon_radius(shooter, area.radius, range));
        match trigger.target {
            ForceTarget::Entity(target) | ForceTarget::HostileEntity(target) => {
                if self.owner_slot(target) != trigger.target_owner
                    || (matches!(trigger.target, ForceTarget::HostileEntity(_))
                        && !self.hostile_attack_pair(shooter, target))
                {
                    return Ok(false);
                }
                if !self.weapon_target_matches(
                    shooter,
                    target,
                    definition,
                    area,
                    EntityTargetCheck {
                        require_range: true,
                        default_relation: (trigger.automatic
                            || matches!(trigger.target, ForceTarget::HostileEntity(_)))
                        .then_some(Relation::Enemy),
                        intent: if trigger.automatic {
                            TargetIntent::Automatic
                        } else {
                            TargetIntent::Command
                        },
                    },
                    budget,
                )? || (trigger.automatic
                    && !self.automatic_hit_possible(ability, target, budget)?)
                {
                    return Ok(false);
                }
            }
            ForceTarget::Cell(cell) => {
                if !self.weapon_cell_matches(
                    shooter,
                    cell,
                    (ability, definition),
                    area,
                    true,
                    budget,
                )? {
                    return Ok(false);
                }
            }
            ForceTarget::Surface(target) => {
                if !self.weapon_surface_matches(
                    shooter,
                    target,
                    (ability, definition),
                    area,
                    true,
                    budget,
                )? {
                    return Ok(false);
                }
            }
        };
        Ok(true)
    }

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
        ability: &AbilityDef,
        area: (SearchAreaDef, i128),
        check: EntityTargetCheck,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        spend(budget)?;
        if !self.identity_permits_attack(
            self.entities.owners[shooter.slot as usize],
            shooter,
            target,
            matches!(check.intent, TargetIntent::Command),
            budget,
        )? {
            return Ok(false);
        }
        let (area, base_range) = area;
        let (Some(origin), Some(target_pose)) =
            (self.weapon_pose(shooter), self.spatial_pose_slot(target))
        else {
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
                target: (!matches!(check.intent, TargetIntent::Automatic)).then_some(target),
                target_cell: None,
                target_surface: None,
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
        let event = Event {
            bucket: None,
            subject: SlotTarget::Entity(shooter),
            source: Some(shooter),
            caster_house: self.owner_slot(shooter),
            target: Some(target),
            target_cell: None,
            target_surface: None,
            depth: 0,
            sequence_parent: None,
        };
        if check.default_relation == Some(Relation::Enemy)
            && area.target_filter.is_none()
            && ability.target_filter.is_none()
            && !self.automatic_attack_pair(shooter, target)
        {
            return Ok(false);
        }
        for &condition in &ability.select_conditions {
            if !self.target_condition(event, condition, budget)? {
                return Ok(false);
            }
        }
        for filter in [area.target_filter, ability.target_filter] {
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
        self.weapon_for_target(
            shooter,
            ForceTarget::HostileEntity(target),
            budget,
            require_range,
            TargetIntent::Response,
        )
        .map(|slot| slot.is_some())
    }

    pub(crate) fn force_target_valid(
        &self,
        shooter: SlotHandle,
        target: ForceTarget,
        budget: &mut usize,
        require_range: bool,
    ) -> Result<bool, ()> {
        self.weapon_for_target(
            shooter,
            target,
            budget,
            require_range,
            TargetIntent::Command,
        )
        .map(|slot| slot.is_some())
    }

    /// Read-only preview for a single shooter. A disguise must never change
    /// the cursor based on the target's undisclosed weapon eligibility.
    pub fn preview_order_weapon(
        &self,
        viewer: HouseId,
        actor: EntityId,
        target: AbilityTarget,
        forced: bool,
    ) -> Option<(AbilityId, bool)> {
        let shooter = self.registry.get(actor)?;
        if self.owner_slot(shooter) != Some(viewer)
            || !self.accepts_weapon_order(shooter)
            || self.orders_blocked(shooter)
        {
            return None;
        }
        let mut budget = PER_SHOOTER;
        let target = match self.resolve_attack_target(viewer, target)? {
            ForceTarget::Entity(id) => {
                let access = self.access_for_slot(viewer, id, &mut budget).ok()?;
                if !access.visible || !access.identified {
                    return None;
                }
                if forced {
                    ForceTarget::Entity(id)
                } else {
                    ForceTarget::HostileEntity(id)
                }
            }
            t if forced => t,
            _ => return None,
        };
        if !self
            .ordered_attack_target_valid(shooter, target, &mut budget)
            .ok()?
        {
            return None;
        }
        for near in [true, false] {
            if let Some(id) = self
                .weapon_for_target(shooter, target, &mut budget, near, TargetIntent::Command)
                .ok()?
            {
                return Some((id, near));
            }
        }
        None
    }

    /// Local acknowledgement for a live, accepted attack order. Never inspect a
    /// hidden target, expose a different player's command, or charge frame work.
    pub fn ordered_weapon(&self, viewer: HouseId, actor: EntityId) -> Option<AbilityId> {
        let shooter = self.registry.get(actor)?;
        if self.owner_slot(shooter)? != viewer {
            return None;
        }
        let target = self.force_attack_target(shooter)?;
        let mut budget = PER_SHOOTER;
        if self.ordered_attack_target_valid(shooter, target, &mut budget) != Ok(true) {
            return None;
        }
        self.weapon_for_target(shooter, target, &mut budget, false, TargetIntent::Command)
            .ok()?
    }
}
