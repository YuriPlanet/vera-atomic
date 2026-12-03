// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(crate) fn advance_production<const TRACE: bool>(
        &mut self,
        derived: &mut usize,
        fused: &mut bool,
    ) {
        self.advance_production_charges::<TRACE>(derived, fused);
        if !*fused && let Some(notice) = self.production.produced_notice.take() {
            self.notify_produced::<TRACE>(notice, derived, fused);
        }
        while self.production.work.attempts < MAX_PRODUCTION_ATTEMPTS_PER_FRAME && !*fused {
            let Some(mut ready) = self.production.ready.pop_due(self.frame) else {
                break;
            };
            let index = ready.index;
            let valid = self
                .production
                .lanes
                .get(index)
                .and_then(Option::as_ref)
                .is_some_and(|lane| lane.factory == ready.factory && lane.due == ready.due)
                && self.is_alive_slot(ready.factory);
            if !valid {
                continue;
            }
            // The normal enter hook removes this deadline; defensively leave an
            // unexpected off-map lane dormant until its exit hook restores it.
            if !self.is_spatial(ready.factory) {
                continue;
            }
            self.production.work.attempts += 1;
            let mut lane = self.production.lanes[index]
                .take()
                .expect("validated production lane");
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
            let Some((order_index, order, factory)) = candidates
                .into_iter()
                .filter_map(|(index, factory)| {
                    let order = lane.orders[index];
                    let due = order.due().filter(|&due| due <= self.frame)?;
                    Some((index, order, due, factory))
                })
                .min_by_key(|(_, order, due, _)| (*due, order.id))
                .map(|(index, order, _, factory)| (index, order, factory))
            else {
                self.reschedule_next(lane);
                continue;
            };
            lane.factory = factory;
            ready.factory = factory;
            let def = &self.rules.abilities[order.ability.0 as usize];
            let use_cast = def.produce_entity.is_none()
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
                let factory = if let QueueKey::House(house, manager) = lane.key {
                    self.production
                        .house_factories
                        .choose_cast(self, house, manager, order.ability, factory)
                        .unwrap_or(factory)
                } else {
                    factory
                };
                lane.factory = factory;
                let pay_on_cast = (def.cost_mode == Some(CostMode::PayOnCast))
                    .then_some(order.cost)
                    .flatten()
                    .map(|cost| (cost.counter, cost.amount - order.paid));
                match self.start_queued_cast(
                    factory,
                    order.payer,
                    order.ability,
                    index,
                    order.id,
                    pay_on_cast,
                ) {
                    Ok(_) => {
                        lane.orders[order_index].factory = factory;
                        lane.orders[order_index].casting = true;
                        lane.orders[order_index].retry_due = None;
                    }
                    Err(_) => {
                        lane.orders[order_index].retry_due = Some(self.frame.saturating_add(1));
                        self.production.diagnostics.push(ProductionDiagnostic {
                            kind: ProductionDiagnosticKind::CastUnavailable,
                        });
                    }
                }
                self.reschedule_next(lane);
                continue;
            }
            let plan = self.plan_ability_birth(ready.factory, order.ability, None);
            if plan.is_err() {
                self.production.lanes[index] = Some(lane);
                self.production.schedule(ready);
                break;
            }
            if let Some(plan) = plan
                .ok()
                .flatten()
                .filter(|_| self.registry.can_allocate() && self.entities.available() > 0)
            {
                let child = self.materialize_ability_birth(
                    ready.factory,
                    order.payer,
                    order.ability,
                    &plan,
                    None,
                );
                lane.orders.remove(order_index);
                self.release_production_capacity(order.payer, 1);
                self.production.work.produced += 1;
                self.reschedule_next(lane);
                self.notify_ability_birth::<TRACE>(
                    ready.factory,
                    child,
                    order.payer,
                    order.ability,
                    derived,
                    fused,
                );
            } else {
                lane.orders[order_index].retry_due = Some(self.frame.saturating_add(1));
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
        sim.advance_production::<false>(&mut derived, &mut fused);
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
