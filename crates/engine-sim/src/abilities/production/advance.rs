// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(crate) fn production_oldest_due_lateness(&self) -> Option<u64> {
        let operation = self.production.ready.head()?;
        let due = operation.due(&self.operation_store)?;
        self.frame.checked_sub(due)
    }

    pub(crate) fn advance_production<const TRACE: bool, const OBSERVE: bool>(
        &mut self,
        derived: &mut usize,
        fused: &mut bool,
        stats: &mut FrameStats,
    ) {
        self.advance_production_charges::<TRACE, OBSERVE>(derived, fused, stats);
        if !*fused && let Some(notice) = self.production.produced_notice.take() {
            self.notify_produced::<TRACE>(notice, derived, fused);
        }
        while self.production.work.attempts < MAX_PRODUCTION_ATTEMPTS_PER_FRAME && !*fused {
            let store = &self.operation_store;
            let Some(ready) = self.production.ready.pop_due_by(
                self.frame,
                |op| op.due(store).unwrap_or(u64::MAX),
                |op| production_ready_key(store, op),
            ) else {
                break;
            };
            let queue = ready.queue(&self.operation_store);
            let executor = ready.executor(&self.operation_store);
            let index = queue.lane.slot as usize;
            let valid = self
                .production
                .lanes
                .get(index)
                .and_then(Option::as_ref)
                .is_some_and(|lane| lane.handle == queue.lane && lane.ready == Some(ready))
                && self.is_alive_slot(executor);
            if !valid {
                if let Some(lane) = self
                    .production
                    .lanes
                    .get_mut(index)
                    .and_then(Option::as_mut)
                    && lane.ready == Some(ready)
                {
                    lane.ready = None;
                }
                continue;
            }
            // The normal enter hook removes this deadline; defensively leave an
            // unexpected off-map lane dormant until its exit hook restores it.
            if !self.is_spatial(executor) {
                self.production.lanes[index]
                    .as_mut()
                    .expect("validated lane")
                    .ready = None;
                continue;
            }
            self.production.work.attempts += 1;
            let mut lane = self.production.lanes[index]
                .take()
                .expect("validated production lane");
            self.unschedule_production_lane(&lane);
            let candidates: Vec<_> = match lane.key {
                QueueKey::Entity(..) => (0..lane.orders.len())
                    .map(|index| (index, lane.factory))
                    .collect(),
                QueueKey::House(_, manager) => {
                    let def = &self.rules.queue_managers[manager.0 as usize];
                    let concurrency = match def.mode {
                        Some(QueueMode::MultiThreadParallel) => {
                            usize::from(def.concurrency.unwrap_or(1))
                        }
                        _ => 1,
                    };
                    self.house_assignments(&lane, concurrency)
                }
            };
            let Some((order_index, order, due, factory)) = candidates
                .into_iter()
                .filter_map(|(index, factory)| {
                    let order = lane.orders[index];
                    let due = order
                        .due(&self.operation_store)
                        .filter(|&due| due <= self.frame)?;
                    Some((index, order, due, factory))
                })
                .min_by_key(|(_, order, due, _)| (*due, order.queue(&self.operation_store).id))
            else {
                self.reschedule_next(lane);
                continue;
            };
            if OBSERVE {
                stats.production_due_processed += 1;
                stats.production_due_max_lateness = stats
                    .production_due_max_lateness
                    .max(self.frame.saturating_sub(due));
            }
            lane.factory = factory;
            let record = *self.operation_store.record(order);
            let def = &self.rules.abilities[record.ability.0 as usize];
            let use_cast = record.trigger.weapon().is_some()
                || def.produce_entity.is_none()
                || !def.cast_steps.is_empty()
                || !def.effects.is_empty()
                || def.cooldown.is_some()
                || def.cost_mode == Some(CostMode::PayOnCast)
                || def
                    .produce_entity
                    .and_then(|id| self.rules.templates()[id.0 as usize].locomotor)
                    .and_then(|id| self.rules.locomotors.get(id.0 as usize))
                    .is_some_and(|locomotor| {
                        locomotor.mode == Some(engine_schema::LocomotorMode::Ballistic)
                    });
            if use_cast {
                let factory = if let Some(weapon) = record.trigger.weapon() {
                    Some(weapon.shooter)
                } else if let QueueKey::House(house, manager) = lane.key {
                    self.production.house_factories.choose_cast(
                        self,
                        house,
                        manager,
                        record.ability,
                        factory,
                        &lane,
                    )
                } else {
                    Some(factory)
                };
                let Some(factory) = factory else {
                    self.operation_store
                        .record_mut(order)
                        .queue
                        .as_mut()
                        .expect("queued operation")
                        .retry_due = Some(self.frame.saturating_add(1));
                    self.production.diagnostics.push(ProductionDiagnostic {
                        kind: ProductionDiagnosticKind::CastUnavailable,
                    });
                    self.reschedule_next(lane);
                    continue;
                };
                lane.factory = factory;
                let order_id = order.queue(&self.operation_store).id;
                match self.start_queued_cast(factory, order, lane.handle, order_id) {
                    Ok(_) => {
                        let queue = self
                            .operation_store
                            .record_mut(order)
                            .queue
                            .as_mut()
                            .expect("queued operation");
                        if queue.factory.is_some() {
                            queue.factory = Some(factory);
                        }
                        queue.casting = true;
                        queue.retry_due = None;
                    }
                    Err(_) => {
                        self.operation_store
                            .record_mut(order)
                            .queue
                            .as_mut()
                            .expect("queued operation")
                            .retry_due = Some(self.frame.saturating_add(1));
                        self.production.diagnostics.push(ProductionDiagnostic {
                            kind: ProductionDiagnosticKind::CastUnavailable,
                        });
                    }
                }
                self.reschedule_next(lane);
                continue;
            }
            let plan = self.plan_ability_birth(
                factory,
                record.initiator_house,
                record.ability,
                None,
                record.trigger,
            );
            if plan.is_err() {
                self.schedule_production_lane(&lane);
                self.production.lanes[index] = Some(lane);
                break;
            }
            if let Some(plan) = plan
                .ok()
                .flatten()
                .filter(|_| self.registry.can_allocate() && self.entities.available() > 0)
            {
                let child = self.commit_operation_product(
                    factory,
                    record.initiator_house,
                    record.ability,
                    &plan,
                    None,
                );
                lane.orders.remove(order_index);
                self.release_production_capacity(record.initiator_house, 1);
                self.release_queue_owner(order);
                self.production.work.produced += 1;
                self.reschedule_next(lane);
                self.notify_ability_birth::<TRACE>(
                    ProducedNotice::new(
                        factory,
                        child,
                        record.initiator_house,
                        record.ability,
                        record.trigger.weapon().is_none(),
                    ),
                    derived,
                    fused,
                );
            } else {
                self.operation_store
                    .record_mut(order)
                    .queue
                    .as_mut()
                    .expect("queued operation")
                    .retry_due = Some(self.frame.saturating_add(1));
                self.reschedule_next(lane);
            }
        }
    }
    pub(super) fn notify_produced<const TRACE: bool>(
        &mut self,
        mut notice: ProducedNotice,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        if !self.is_alive_slot(notice.child) {
            return;
        }
        if notice.eject_pending && self.is_alive_slot(notice.factory) {
            let event = Event {
                bucket: None,
                subject: SlotTarget::Entity(notice.child),
                source: Some(notice.factory),
                caster_house: Some(notice.payer),
                target: Some(notice.child),
                target_cell: None,
                depth: 0,
                sequence_parent: None,
            };
            self.dispatch_eject_effects::<TRACE>(notice.ability, event, derived, fused);
        }
        notice.eject_pending = false;
        if *fused {
            if self.is_alive_slot(notice.child) {
                self.production.produced_notice = Some(notice);
            }
            return;
        }
        if !notice.factory_notice {
            return;
        }
        let event = Event {
            bucket: Some(Bucket::ProducedFromFactory),
            subject: SlotTarget::Entity(notice.child),
            source: self.is_alive_slot(notice.factory).then_some(notice.factory),
            caster_house: Some(notice.payer),
            target: Some(notice.child),
            target_cell: None,
            depth: 0,
            sequence_parent: None,
        };
        self.drain_immediate::<TRACE>(event, derived, fused);
        self.drain_operation_counters::<TRACE>(derived, fused);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_map::{StaticMap, TerrainCell};
    use engine_schema::compile_ini;
    use std::sync::Arc;

    #[test]
    fn fused_eject_resumes_produced_notice_without_replaying_eject() {
        let ini = "[Counter:Ejected]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
            [Counter:Produced]\nScope=House\nMin=0\nMax=10\nInitial=0\n\
            [Entity:Factory]\nAbilities=Build\n[Entity:Child]\nEvents=Notice\n\
            [Event:Notice]\nEvent=OnProducedFromFactory\nEffect=Eff_AddCounter(OwnerHouse,Produced,1)\n\
            [QueueManager:Q]\nMode=SingleThread\nExitOffsets=Offset(1,0)\n\
            [Ability:Build]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=1\nProduceEntity=Child\n\
            EjectEffect=Eff_AddCounter(OwnerHouse,Ejected,1)\n";
        let c = compile_ini("eject-notice.ini", ini).unwrap();
        let factory_type = c.symbols.template("Factory").unwrap();
        let child_type = c.symbols.template("Child").unwrap();
        let ability = c.symbols.ability("Build").unwrap();
        let ejected = c.symbols.counter("Ejected").unwrap();
        let produced = c.symbols.counter("Produced").unwrap();
        let map = Arc::new(
            StaticMap::from_cells(
                (0..3)
                    .map(|x| {
                        (
                            CellCoord { x, y: 0 },
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                    .collect(),
            )
            .unwrap(),
        );
        let mut sim = Sim::try_new_on_map(
            c.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map,
        )
        .unwrap();
        let pos = |x: i64| Position {
            x: SimFixed::from_bits((x << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        };
        sim.step(&[
            Command::Spawn {
                template: factory_type,
                house: HouseId(0),
                position: pos(0),
            },
            Command::Spawn {
                template: child_type,
                house: HouseId(0),
                position: pos(1),
            },
        ])
        .unwrap();
        let factory = sim
            .entities()
            .find(|&id| sim.template(id) == Some(factory_type))
            .unwrap();
        let child = sim
            .entities()
            .find(|&id| sim.template(id) == Some(child_type))
            .unwrap();
        let notice = ProducedNotice {
            factory: sim.registry.get(factory).unwrap(),
            child: sim.registry.get(child).unwrap(),
            payer: HouseId(0),
            ability,
            eject_pending: true,
            factory_notice: true,
        };
        let mut derived = MAX_FRAME_DERIVED_EVENTS;
        let mut fused = false;
        sim.notify_produced::<false>(notice, &mut derived, &mut fused);
        assert!(fused);
        assert!(!sim.production.produced_notice.unwrap().eject_pending);
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), ejected),
            Some(0)
        );
        derived = 0;
        fused = false;
        sim.advance_production::<false, false>(
            &mut derived,
            &mut fused,
            &mut FrameStats::default(),
        );
        assert!(!fused);
        assert!(sim.production.produced_notice.is_none());
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), ejected),
            Some(0)
        );
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), produced),
            Some(1)
        );
    }
}
