// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::LocomotorMode;

/// A product's intended placement before the containing cast commits.
pub(crate) struct AbilityBirthPlan {
    pub(crate) template: TemplateId,
    pub(crate) position: Position,
    pub(crate) lease: Option<crate::movement::CellLease>,
    pub(crate) ballistic: bool,
    pub(crate) target_cell: Option<CellCoord>,
    pub(crate) factory_notice: bool,
}

impl Sim {
    /// Resolve exits against the current world. A caller must arbitrate these
    /// claims and allocation together with the rest of the cast's writes.
    pub(crate) fn plan_ability_birth(
        &mut self,
        caster: SlotHandle,
        house: HouseId,
        ability: AbilityId,
        target_cell: Option<CellCoord>,
        trigger: TriggerContext,
    ) -> Result<Option<AbilityBirthPlan>, ()> {
        let def = &self.rules.abilities[ability.0 as usize];
        let Some(template) = def.produce_entity else {
            return Ok(None);
        };
        let child = &self.rules.templates()[template.0 as usize];
        let ballistic = child
            .locomotor
            .and_then(|id| self.rules.locomotors.get(id.0 as usize))
            .is_some_and(|locomotor| locomotor.mode == Some(LocomotorMode::Ballistic));
        if !ballistic && self.entities.surfaces[caster.slot as usize] != 0 {
            return Ok(None);
        }
        let Some(origin) = self.position_slot(caster) else {
            return Ok(None);
        };
        let factory_manager = def.queue_manager.filter(|_| trigger.weapon().is_none());
        if ballistic {
            let cell = target_cell.or_else(|| {
                let manager =
                    factory_manager.and_then(|id| self.rules.queue_managers.get(id.0 as usize))?;
                let origin = origin.cell_floor();
                manager.exit_offsets.iter().find_map(|&(dx, dy)| {
                    let cell = CellCoord {
                        x: origin.x.checked_add(dx)?,
                        y: origin.y.checked_add(dy)?,
                    };
                    self.ground_pose_at_cell(cell).map(|_| cell)
                })
            });
            let Some(cell) = cell else { return Ok(None) };
            if self.ground_pose_at_cell(cell).is_none() {
                return Ok(None);
            }
            return Ok(Some(AbilityBirthPlan {
                template,
                position: origin,
                lease: None,
                ballistic,
                target_cell: Some(cell),
                factory_notice: trigger.weapon().is_none(),
            }));
        }
        // Explicit exits describe placement geometry for both factories and
        // pinned weapon executors. Queue membership alone does not imply exits.
        let exit_manager = def.queue_manager.filter(|id| {
            trigger.weapon().is_none()
                || !self.rules.queue_managers[id.0 as usize]
                    .exit_offsets
                    .is_empty()
        });
        let offsets: Vec<(i32, i32)> = match exit_manager {
            Some(id) => self.rules.queue_managers[id.0 as usize]
                .exit_offsets
                .clone(),
            None => Vec::new(),
        };
        let origin_cell = origin.cell_floor();
        let candidates: Vec<Option<CellCoord>> = if exit_manager.is_some() {
            offsets
                .into_iter()
                .map(|(dx, dy)| {
                    Some(CellCoord {
                        x: origin_cell.x.checked_add(dx)?,
                        y: origin_cell.y.checked_add(dy)?,
                    })
                })
                .collect()
        } else {
            target_cell.into_iter().map(Some).collect()
        };
        let cell_work = child.footprint.len().max(1);
        for cell in &candidates {
            if cell_work
                > MAX_PRODUCTION_EXIT_CELL_WORK - self.production.work.exit_cell_budget_used
            {
                self.production.work.exit_budget_deferred = true;
                return Err(());
            }
            self.production.work.exit_probes += 1;
            self.production.work.exit_cell_budget_used += cell_work;
            let Some(cell) = *cell else { continue };
            let position = Position {
                x: SimFixed::from_bits((i64::from(cell.x) << 32) + (1 << 31)),
                y: SimFixed::from_bits((i64::from(cell.y) << 32) + (1 << 31)),
            };
            let mut leases = crate::topology::lease::LeaseTransaction::new(self, &[]);
            if let Ok(lease) =
                self.plan_spawn_lease(&mut leases, template, house, position, false, None)
            {
                return Ok(Some(AbilityBirthPlan {
                    template,
                    position,
                    lease,
                    ballistic,
                    target_cell,
                    factory_notice: trigger.weapon().is_none(),
                }));
            }
        }
        if exit_manager.is_some()
            && self.registry.can_allocate()
            && self.entities.available() > 0
            && (child.footprint.is_empty() || child.footprint.as_slice() == [(0, 0)])
        {
            let exits: Vec<_> = candidates.into_iter().flatten().collect();
            let mut sorted = [origin_cell; 257];
            sorted[1..1 + exits.len()].copy_from_slice(&exits);
            let forbidden = &mut sorted[..1 + exits.len()];
            forbidden.sort_unstable();
            for cell in exits {
                if self.request_local_yield(caster, cell, forbidden) {
                    break;
                }
            }
        }
        Ok(None)
    }

    /// Commit only after the enclosing transaction has reserved allocation and
    /// topology. Data links exist before OnSpawn observes the child.
    pub(crate) fn materialize_ability_birth(
        &mut self,
        caster: SlotHandle,
        house: HouseId,
        ability: AbilityId,
        plan: &AbilityBirthPlan,
        target: Option<SlotHandle>,
        burst_index: u16,
    ) -> SlotHandle {
        let child = if plan.ballistic {
            match target {
                Some(target) => self.launch_projectile_for_house(
                    caster,
                    target,
                    plan.template,
                    1_i64 << 32,
                    house,
                    burst_index,
                ),
                None => self.launch_projectile_at_cell(
                    caster,
                    plan.target_cell.expect("validated ballistic target"),
                    plan.template,
                    1_i64 << 32,
                    house,
                    burst_index,
                ),
            }
            .expect("preflighted ballistic launch")
        } else {
            let position = plan
                .lease
                .and_then(|lease| {
                    crate::movement::slot_center(
                        lease,
                        self.ground_access_for_template(plan.template, house).slots,
                    )
                })
                .unwrap_or(plan.position);
            let pose = SpatialPose {
                position,
                z: self.terrain_z(position).unwrap_or(SimFixed::from_bits(0)),
                layer: Layer::Ground,
                surface_id: 0,
            };
            let child = self
                .register_spawn(plan.template, house, pose)
                .expect("preflighted product allocation");
            self.spawn_topology_as_with_lease(child, plan.template, position, false, plan.lease);
            child
        };
        let links = self.rules.abilities[ability.0 as usize].data_links.clone();
        for link in links {
            self.materialize_data_link(caster, child, link);
        }
        if plan.factory_notice
            && self.presentation.is_some()
            && self.rules.abilities[ability.0 as usize]
                .queue_manager
                .is_some()
        {
            self.record_presentation(crate::PresentationEvent::UnitProduced {
                entity: self.registry.id(child).expect("produced entity"),
                template: plan.template,
                pose: self.spatial_pose_slot(child).expect("produced pose"),
                factory: self.registry.id(caster).expect("producing factory"),
            });
        }
        child
    }

    pub(crate) fn notify_ability_birth<const TRACE: bool>(
        &mut self,
        notice: ProducedNotice,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        let child = notice.child;
        if !self.is_alive_slot(child) {
            return;
        }
        if self
            .entities
            .vector_bodies
            .get(child.slot)
            .is_some_and(|body| body.phase == crate::vector_body::MotionPhase::Projectile)
        {
            self.mark_projectile_spawn_notified(child);
        }
        let event = Event {
            bucket: Some(Bucket::Spawn),
            subject: SlotTarget::Entity(child),
            source: None,
            caster_house: Some(notice.payer),
            target: None,
            target_cell: None,
            depth: 0,
            sequence_parent: None,
        };
        self.drain_immediate::<TRACE>(event, derived, fused);
        self.drain_operation_counters::<TRACE>(derived, fused);
        if *fused {
            if self.is_alive_slot(child) {
                self.production.produced_notice = Some(notice);
            }
        } else {
            self.notify_produced::<TRACE>(notice, derived, fused);
        }
    }
}
