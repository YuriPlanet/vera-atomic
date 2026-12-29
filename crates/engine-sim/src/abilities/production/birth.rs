// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// A product's intended placement before the containing cast commits.
pub(crate) struct AbilityBirthPlan {
    pub(crate) template: TemplateId,
    pub(crate) position: Position,
    pub(crate) lease: Option<crate::movement::CellLease>,
    pub(crate) ballistic: bool,
    service: Option<crate::air_flight::ServiceLease>,
    pub(crate) target_cell: Option<CellCoord>,
    pub(crate) target_surface: Option<SurfaceTarget>,
}

impl Production {
    pub(crate) fn reserve_exit_work(&mut self, cell_work: usize) -> Result<(), ()> {
        let work = &mut self.work;
        if cell_work > MAX_PRODUCTION_EXIT_CELL_WORK - work.exit_cell_budget_used {
            work.exit_budget_deferred = true;
            return Err(());
        }
        work.exit_probes += 1;
        work.exit_cell_budget_used += cell_work;
        Ok(())
    }
}
impl Sim {
    pub(crate) fn exit_surface_filter(
        &self,
        host: SlotHandle,
    ) -> impl Fn(CellCoord) -> bool + use<> {
        let def = &self.rules.templates()[self.entities.templates[host.slot as usize].0 as usize];
        let mask = def.exit_surfaces;
        let map = mask.and(self.map.as_ref()).cloned();
        move |cell| {
            mask.is_none_or(|mask| {
                let node = engine_map::SurfaceNode {
                    surface: engine_map::SurfaceId(0),
                    cell,
                };
                map.as_deref()
                    .and_then(|m| m.surface_cell(node))
                    .is_some_and(|terrain| terrain.allows_surface(mask.0))
            })
        }
    }

    /// Resolve exits against the current world. A caller must arbitrate these
    /// claims and allocation together with the rest of the cast's writes.
    pub(crate) fn plan_ability_birth(
        &mut self,
        caster: SlotHandle,
        house: HouseId,
        ability: AbilityId,
        target_cell: Option<CellCoord>,
        target_surface: Option<SurfaceTarget>,
        trigger: Option<TriggerContext>,
    ) -> Result<Option<AbilityBirthPlan>, ()> {
        let def = &self.rules.abilities[ability.0 as usize];
        let Some(template) = def.produce_entity else {
            return Ok(None);
        };
        let child = &self.rules.templates()[template.0 as usize];
        let ballistic = self.ballistic_product(template);
        if !self.factory_executor_eligible(caster, ability) {
            return Ok(None);
        }
        let Some(origin) = self.position_slot(caster) else {
            return Ok(None);
        };
        let exit_manager = def.queue_manager.filter(|_| def.uses_exits());
        if let Some(queue) = exit_manager
            && self.rules.queue_managers[queue.0 as usize]
                .service
                .is_some()
        {
            let requested = match trigger {
                Some(TriggerContext::Vacancy { host, index, due }) => {
                    if host != caster || !self.pending_vacancy(caster, queue, index, due) {
                        return Ok(None);
                    }
                    Some(index)
                }
                _ if def.activation.triggers == Some(TriggerMode::VACANCY) => return Ok(None),
                _ => None,
            };
            return Ok(self
                .service_vacancies(caster, queue)
                .find(|(lease, _)| requested.is_none_or(|i| i == lease.index))
                .map(|(lease, pose)| AbilityBirthPlan {
                    template,
                    position: pose.position,
                    lease: None,
                    ballistic: false,
                    target_cell,
                    target_surface: None,
                    service: Some(lease),
                }));
        }
        let origin_cell = origin.cell_floor();
        if let Some(path) = def.exit_track() {
            self.production.reserve_exit_work(1)?;
            return Ok(self
                .track_geometry(caster, ability, path)
                .map(|(position, exit)| AbilityBirthPlan {
                    template,
                    position,
                    lease: None,
                    ballistic: false,
                    service: None,
                    target_cell: Some(exit),
                    target_surface: None,
                }));
        }
        let offsets = exit_manager.map(|id| {
            self.rules.queue_managers[id.0 as usize]
                .exit_offsets
                .as_slice()
        });
        let allowed = self.exit_surface_filter(caster);
        let candidates = || {
            offsets
                .into_iter()
                .flatten()
                .map(|&(dx, dy)| {
                    Some(CellCoord {
                        x: origin_cell.x.checked_add(dx)?,
                        y: origin_cell.y.checked_add(dy)?,
                    })
                })
                .map(|candidate| candidate.filter(|&cell| allowed(cell)))
                .chain(target_cell.filter(|_| offsets.is_none()).map(Some))
        };
        if ballistic {
            if self
                .launch_queue(template)
                .is_some_and(|q| self.local_queue_free(caster, q) == 0)
            {
                return Ok(None);
            }
            let Some(cell) = candidates()
                .flatten()
                .find(|&cell| self.ground_pose_at_cell(cell).is_some())
            else {
                return Ok(None);
            };
            return Ok(Some(AbilityBirthPlan {
                service: None,
                template,
                position: origin,
                lease: None,
                ballistic,
                target_cell: Some(cell),
                target_surface: target_surface.filter(|_| offsets.is_none()),
            }));
        }
        let cell_work = child.footprint.len().max(1);
        for cell in candidates() {
            self.production.reserve_exit_work(cell_work)?;
            let Some(cell) = cell else { continue };
            let position = Position::at_cell_center(cell);
            let mut leases = crate::topology::lease::LeaseTransaction::new(self, &[]);
            if let Ok(lease) = self.plan_spawn_lease_on_surface(
                &mut leases,
                template,
                house,
                (
                    position,
                    target_surface
                        .filter(|_| offsets.is_none())
                        .map_or(engine_map::SurfaceId(0), |p| p.node.surface),
                ),
                false,
                None,
            ) {
                return Ok(Some(AbilityBirthPlan {
                    service: None,
                    template,
                    position,
                    lease,
                    ballistic,
                    target_cell,
                    target_surface: target_surface.filter(|_| offsets.is_none()),
                }));
            }
        }
        if exit_manager.is_some()
            && self.registry.can_allocate()
            && self.entities.available() > 0
            && (child.footprint.is_empty() || child.footprint.as_slice() == [(0, 0)])
        {
            let exits: Vec<_> = candidates().flatten().collect();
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
            match target.filter(|_| !self.rules.abilities[ability.0 as usize].uses_exits()) {
                Some(target) => self.launch_projectile_for_house(
                    caster,
                    target,
                    plan.template,
                    1_i64 << 32,
                    house,
                    burst_index,
                ),
                None => match plan.target_surface {
                    Some(target) => self.launch_projectile_at_surface(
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
                },
            }
            .expect("preflighted ballistic launch")
        } else {
            let pose = self
                .spawn_ground_pose(
                    plan.template,
                    house,
                    plan.position,
                    plan.target_surface.map_or(0, |p| p.node.surface.0),
                    plan.lease,
                )
                .expect("preflighted product surface");
            let position = pose.position;
            let tracked = self.rules.abilities[ability.0 as usize]
                .exit_track()
                .is_some();
            let child = self
                .register_birth(plan.template, house, pose, plan.service, None, tracked)
                .expect("preflighted product allocation");
            if tracked {
                self.begin_exit_track(
                    caster,
                    child,
                    ability,
                    plan.target_cell.expect("track outlet"),
                );
            } else {
                self.spawn_topology_as_with_lease(
                    child,
                    plan.template,
                    position,
                    false,
                    plan.lease,
                );
            }
            if let Some(lease) = plan.service
                && let Some(state) = self.entities.service_hosts.get_mut(caster.slot)
                && state.queue == lease.assignment.0
                && let Some(slot) = state.slots.get_mut(lease.index as usize)
            {
                slot.rebuild_due = None;
            }
            child
        };
        self.record_production(house, plan.template);
        self.record_producer(child, caster);
        let links = self.rules.abilities[ability.0 as usize].data_links.clone();
        for link in links {
            self.materialize_data_link(caster, child, link);
        }
        if self.rules.abilities[ability.0 as usize].uses_exits()
            && self.presentation.is_some()
            && let Some(pose) = self.spatial_pose_slot(child)
        {
            self.record_presentation(crate::PresentationEvent::UnitProduced {
                entity: self.registry.id(child).expect("produced entity"),
                template: plan.template,
                pose,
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
            target_surface: None,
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
