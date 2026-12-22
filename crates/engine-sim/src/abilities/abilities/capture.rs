// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Derived reverse links for bounded captured memberships.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Watcher {
    pub(super) member: SlotHandle,
    pub(super) operation: OperationHandle,
    capture_index: usize,
}

impl Sim {
    /// Remove each reverse link in O(1), repairing the swapped link's owner.
    pub(super) fn remove_cast_watchers(
        &mut self,
        operation: OperationHandle,
        captured: &[(SlotHandle, i32, i32)],
        indices: &[usize],
    ) {
        debug_assert_eq!(captured.len(), indices.len());
        for (capture_index, (&(member, _, _), &index)) in captured.iter().zip(indices).enumerate() {
            let watchers = &mut self.abilities.watchers[member.slot as usize];
            let expected = watchers[index];
            assert!(
                expected.member == member
                    && expected.operation == operation
                    && expected.capture_index == capture_index,
                "reverse link identity"
            );
            let removed = watchers.swap_remove(index);
            debug_assert_eq!(removed.member, member);
            debug_assert_eq!(removed.capture_index, capture_index);
            if let Some(moved) = watchers.get(index).copied() {
                let session = self
                    .operation_store
                    .casts
                    .get_mut(moved.operation)
                    .expect("reverse link owner");
                session.watcher_indices[moved.capture_index] = index;
            }
        }
        self.abilities.capture_count -= captured.len();
    }
}

impl Sim {
    /// The first input binds a non-weapon request's acquisition target. Later
    /// stages are independent authored selections and keep their own filters.
    pub(super) fn first_acquisition_input(
        &self,
        session: &Session,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let record = self.operation_store.record(session.operation);
        let ability = &self.rules.abilities[record.ability.0 as usize];
        if record.trigger.weapon().is_some()
            || (ability.search_area.is_none() && ability.select_conditions.is_empty())
        {
            return Ok(false);
        }
        crate::spatial::spend(budget)?;
        Ok(self.weapons.first_input_step(record.ability) == Some(session.stage as usize))
    }

    pub(super) fn acquisition_conditions(
        &self,
        session: &Session,
        event: Event,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let id = self.operation_store.record(session.operation).ability;
        let ability = &self.rules.abilities[id.0 as usize];
        if ability.search_area.is_some() {
            self.ability_selected_target_valid(
                session.caster,
                id,
                event.target,
                event.target_cell,
                event.target_surface,
                budget,
            )
        } else {
            for &condition in &ability.select_conditions {
                if !self.target_condition(event, condition, budget)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
    }

    pub(super) fn capture_for_step(
        &mut self,
        session: &Session,
        selection: Selection,
        step: StepInfo,
    ) -> Result<Option<CapturedGroup>, AbilityDiagnosticKind> {
        let center = Position {
            x: SimFixed::from_bits((i64::from(selection.cell.x) << 32) + (1 << 31)),
            y: SimFixed::from_bits((i64::from(selection.cell.y) << 32) + (1 << 31)),
        };
        let event = Event {
            bucket: None,
            subject: SlotTarget::Entity(session.caster),
            source: Some(session.caster),
            caster_house: Some(
                self.operation_store
                    .record(session.operation)
                    .initiator_house,
            ),
            target: selection.entity,
            target_cell: Some(selection.cell),
            target_surface: match selection.public {
                AbilityTarget::Surface(target) => Some(target),
                _ => None,
            },
            depth: 0,
            sequence_parent: None,
        };
        let mut acquisition_budget = self.area_work_remaining;
        let acquisition = self
            .first_acquisition_input(session, &mut acquisition_budget)
            .and_then(|first| {
                if first {
                    self.acquisition_conditions(session, event, &mut acquisition_budget)
                } else {
                    Ok(true)
                }
            });
        self.area_work_remaining = acquisition_budget;
        match acquisition {
            Ok(true) => {}
            Ok(false) => return Err(AbilityDiagnosticKind::InvalidTarget),
            Err(()) => return Err(AbilityDiagnosticKind::CaptureBudget),
        }
        if let Some(entity) = selection.entity {
            let house = self
                .operation_store
                .record(session.operation)
                .initiator_house;
            let mut budget = self.area_work_remaining;
            let visible = self.visible_to_slot(house, entity, &mut budget);
            self.area_work_remaining = budget;
            if !self.is_alive_slot(entity)
                || !visible.map_err(|()| AbilityDiagnosticKind::CaptureBudget)?
            {
                return Err(AbilityDiagnosticKind::InvalidTarget);
            }
            let mut budget = self.area_work_remaining;
            let filters = [
                self.rules.abilities
                    [self.operation_store.record(session.operation).ability.0 as usize]
                    .target_filter,
                step.target_filter,
            ];
            for filter in filters.into_iter().flatten() {
                let result = self.target_filter(
                    self.rules.filters.get(filter.0 as usize),
                    event,
                    session.caster,
                    entity,
                    None,
                    &mut budget,
                );
                match result {
                    Ok(true) => {}
                    Ok(false) => {
                        self.area_work_remaining = budget;
                        return Err(AbilityDiagnosticKind::InvalidTarget);
                    }
                    Err(()) => {
                        self.area_work_remaining = budget;
                        return Err(AbilityDiagnosticKind::CaptureBudget);
                    }
                }
            }
            self.area_work_remaining = budget;
        } else if step.target_filter.is_some() {
            return Err(AbilityDiagnosticKind::Unsupported);
        }
        let Some(area_id) = step.capture_area else {
            return Ok(None);
        };
        let Some(&area) = self.rules.search_areas.get(area_id.0 as usize) else {
            return Err(AbilityDiagnosticKind::Unsupported);
        };
        let pose = SpatialPose {
            position: center,
            z: self.terrain_z(center).unwrap_or(SimFixed::from_bits(0)),
            layer: Layer::Ground,
            surface_id: 0,
        };
        let mut budget = self.area_work_remaining;
        let house = self
            .operation_store
            .record(session.operation)
            .initiator_house;
        let result = if self.fog.is_none() {
            self.search_area_targets_at(session.caster, pose, event, area, &mut budget)
        } else {
            self.search_area_targets_at_filtered(
                session.caster,
                pose,
                event,
                area,
                &mut budget,
                |candidate, remaining| self.visible_to_slot(house, candidate, remaining),
            )
        };
        self.area_work_remaining = budget;
        let mut captured = Vec::new();
        for member in result.map_err(|()| AbilityDiagnosticKind::CaptureBudget)? {
            let pos = self
                .position_slot(member)
                .ok_or(AbilityDiagnosticKind::InvalidTarget)?
                .cell_floor();
            let dx = pos
                .x
                .checked_sub(selection.cell.x)
                .ok_or(AbilityDiagnosticKind::InvalidTarget)?;
            let dy = pos
                .y
                .checked_sub(selection.cell.y)
                .ok_or(AbilityDiagnosticKind::InvalidTarget)?;
            captured.push((member, dx, dy));
        }
        if captured.is_empty() {
            return Err(AbilityDiagnosticKind::InvalidTarget);
        }
        captured.sort_unstable_by_key(|item| item.0);
        Ok(Some(captured))
    }
    /// Capacity is checked before changing either the group or reverse links.
    pub(super) fn set_cast_capture(
        &mut self,
        operation: OperationHandle,
        captured: Vec<(SlotHandle, i32, i32)>,
    ) -> Result<(), AbilityDiagnosticKind> {
        let session = self
            .operation_store
            .casts
            .get(operation)
            .expect("live cast");
        let old_len = session.captured.len();
        if self.abilities.capture_count - old_len + captured.len() > MAX_CAPTURED_MEMBERSHIPS {
            return Err(AbilityDiagnosticKind::CaptureBudget);
        }
        debug_assert!(captured.windows(2).all(|pair| pair[0].0 < pair[1].0));
        let session = self
            .operation_store
            .casts
            .get_mut(operation)
            .expect("live cast");
        let old = std::mem::take(&mut session.captured);
        let old_indices = std::mem::take(&mut session.watcher_indices);
        self.remove_cast_watchers(operation, &old, &old_indices);
        let mut indices = Vec::with_capacity(captured.len());
        for (capture_index, &(member, _, _)) in captured.iter().enumerate() {
            let slot = member.slot as usize;
            if self.abilities.watchers.len() <= slot {
                self.abilities.watchers.resize_with(slot + 1, Vec::new);
            }
            let watchers = &mut self.abilities.watchers[slot];
            indices.push(watchers.len());
            watchers.push(Watcher {
                member,
                operation,
                capture_index,
            });
        }
        self.abilities.capture_count += captured.len();
        let session = self
            .operation_store
            .casts
            .get_mut(operation)
            .expect("live cast");
        session.captured = captured;
        session.watcher_indices = indices;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_schema::compile_ini;

    fn session(caster: SlotHandle, operation: OperationHandle) -> Session {
        Session {
            approach: None,
            id: CastId(u64::from(caster.slot)),
            caster,
            operation,
            caster_index: 0,
            stage: 0,
            selection: None,
            burst_inputs: Vec::new(),
            previous_cell: None,
            weapon_effectful: false,
            captured: Vec::new(),
            watcher_indices: Vec::new(),
            executing: false,
            invalidated: false,
            ready_due: None,
            ready_after_funds: None,
        }
    }
    fn group(count: usize) -> Vec<(SlotHandle, i32, i32)> {
        (0..count)
            .map(|i| {
                (
                    SlotHandle {
                        slot: 1_000 + i as u32,
                        generation: 3,
                    },
                    i as i32,
                    0,
                )
            })
            .collect()
    }
    #[test]
    fn in_flight_budget_is_independent_of_caster_cache_order() {
        let rules = compile_ini("in-flight-budget.ini", "[Entity:Empty]\n")
            .unwrap()
            .rules;
        let mut sim = Sim::new(rules, 1);
        let caster = SlotHandle {
            slot: 0,
            generation: 1,
        };
        let mut handles = Vec::new();
        for ability in [AbilityId(0), AbilityId(1)] {
            let operation = sim.operation_store.insert(OperationRecord {
                ability,
                initiator_house: HouseId(0),
                payer: None,
                queue: None,
                trigger: crate::operation_store::TriggerContext::Manual,
                payment: None,
                paid: 0,
                clock: Some(WorkClock::new(0, 0, 1_i64 << 32)),
                held: false,
                waiting_for_funds: false,
                charge_complete: true,
                charge_due: None,
                burst_remaining: 1,
                next_shot_due: None,
                refund_committed: false,
            });
            sim.operation_store
                .casts
                .insert(operation, session(caster, operation), ability);
            handles.push(operation);
        }
        let query = |sim: &Sim, mut budget: usize| {
            let result = sim.ability_in_flight_bounded(caster, AbilityId(0), &mut budget);
            (result, budget)
        };
        let before = (query(&sim, 2), query(&sim, 3));
        assert!(sim.operation_store.casts.has_ability(caster, AbilityId(0)));
        assert!(sim.operation_store.casts.has_ability(caster, AbilityId(1)));
        assert!(!sim.operation_store.casts.has_ability(
            SlotHandle {
                generation: 2,
                ..caster
            },
            AbilityId(0)
        ));
        let first = sim
            .operation_store
            .casts
            .remove(handles[0], AbilityId(0))
            .unwrap();
        assert!(!sim.operation_store.casts.has_ability(caster, AbilityId(0)));
        sim.operation_store
            .casts
            .insert(handles[0], first, AbilityId(0));
        assert!(sim.operation_store.casts.has_ability(caster, AbilityId(0)));
        assert_eq!((query(&sim, 2), query(&sim, 3)), before);
        assert_eq!(before, ((Err(()), 0), (Ok(true), 0)));
    }
    #[test]
    fn prepared_entity_target_is_rechecked_after_funds_wait() {
        use engine_map::{CellCoord, StaticMap, TerrainCell};
        use std::sync::Arc;
        let text = "[Counter:Credits]\nScope=House\nMin=0\nMax=100\nInitial=0\n[Tag:Mark]\n[Entity:Caster]\nAbilities=Cast\n[Entity:Victim]\n[Ability:Cast]\nTriggerMode=Active\nCostMode=PayOnCast\nCost=Credits(10)\nCooldown=4\nCastSteps=Pick\n[CastStep:Pick]\nInput=Entity\nEffects=Eff_SetTag(Target,Mark,true)\n";
        let compiled = compile_ini("prepared-target.ini", text).unwrap();
        let caster_type = compiled.symbols.template("Caster").unwrap();
        let victim_type = compiled.symbols.template("Victim").unwrap();
        let credits = compiled.symbols.counter("Credits").unwrap();
        let mark = compiled.symbols.tag("Mark").unwrap();
        let ability = compiled.rules.templates()[caster_type.0 as usize].abilities[0];
        let map = Arc::new(
            StaticMap::from_cells(
                (0..2)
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
            compiled.rules,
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
                template: caster_type,
                house: HouseId(0),
                position: pos(0),
            },
            Command::Spawn {
                template: victim_type,
                house: HouseId(0),
                position: pos(1),
            },
        ])
        .unwrap();
        let entities: Vec<_> = sim.entities().collect();
        let (caster, victim) = (entities[0], entities[1]);
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster,
            ability,
        }])
        .unwrap();
        let cast = sim.cast_sessions(caster).into_iter().next().unwrap().id;
        sim.step(&[Command::SelectAbilityTarget {
            house: HouseId(0),
            caster,
            cast,
            target: AbilityTarget::Entity(victim),
        }])
        .unwrap();
        let handle = sim.registry.get(caster).unwrap();
        let operation = sim.operation_store.casts.find(handle, cast).unwrap();
        sim.operation_store
            .casts
            .get_mut(operation)
            .unwrap()
            .selection
            .as_mut()
            .unwrap()
            .prepared = true;
        sim.step(&[
            Command::Despawn { entity: victim },
            Command::Spawn {
                template: victim_type,
                house: HouseId(0),
                position: pos(1),
            },
            Command::AddCounter {
                target: ScopeTarget::House(HouseId(0)),
                counter: credits,
                delta: 10,
            },
        ])
        .unwrap();
        let replacement = sim
            .entities()
            .find(|&id| sim.position(id) == Some(pos(1)))
            .unwrap();
        assert_ne!(victim, replacement);
        assert!(sim.cast_session(caster, cast).unwrap().selected.is_none());
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), credits),
            Some(10)
        );
        assert!(sim.ability_cooldown_until(caster, ability).is_none());
        assert!(!sim.has_tag(ScopeTarget::Entity(replacement), mark));
    }

    #[test]
    fn fog_visibility_budget_defers_selected_cast_without_losing_target() {
        use engine_map::{CellCoord, StaticMap, TerrainCell};
        use std::sync::Arc;
        let text = "[FogOfWar]\nEnabled=yes\n[Tag:Hidden]\n[Tag:Detector]\n[Tag:Mark]\n\
[Counter:Credits]\nScope=House\nMin=0\nMax=100\nInitial=0\n\
[Entity:Caster]\nAbilities=Cast\nVision.Radius=2\nTags=Detector\nVisibility.DetectorArea=Detection\n\
[Entity:Victim]\nTags=Hidden\nVisibility.HiddenTag=Hidden\nVisibility.DetectorTag=Detector\n\
[SearchArea:Detection]\nRadius=2\n[Ability:Cast]\nTriggerMode=Active\nCostMode=PayOnCast\nCost=Credits(10)\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_SetTag(Target,Mark,true)\n";
        let compiled = compile_ini("fog-cast-budget.ini", text).unwrap();
        let caster_type = compiled.symbols.template("Caster").unwrap();
        let victim_type = compiled.symbols.template("Victim").unwrap();
        let ability = compiled.rules.templates()[caster_type.0 as usize].abilities[0];
        let credits = compiled.symbols.counter("Credits").unwrap();
        let mark = compiled.symbols.tag("Mark").unwrap();
        let map = Arc::new(
            StaticMap::from_cells(
                (0..2)
                    .map(|x| {
                        (
                            CellCoord { x, y: 0 },
                            TerrainCell {
                                ramp: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                                land_type: 0,
                            },
                        )
                    })
                    .collect(),
            )
            .unwrap(),
        );
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![
                HouseSetup {
                    side: 0,
                    alliance: 0,
                },
                HouseSetup {
                    side: 0,
                    alliance: 1,
                },
            ],
            map,
        )
        .unwrap();
        let spawn = |template, house, x| Command::Spawn {
            template,
            house: HouseId(house),
            position: Position::at_cell_center(CellCoord { x, y: 0 }),
        };
        sim.step(&[spawn(caster_type, 0, 0), spawn(victim_type, 1, 1)])
            .unwrap();
        let entities: Vec<_> = sim.entities().collect();
        let (caster, victim) = (entities[0], entities[1]);
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster,
            ability,
        }])
        .unwrap();
        let cast = sim.cast_sessions(caster)[0].id;
        sim.step(&[Command::SelectAbilityTarget {
            house: HouseId(0),
            caster,
            cast,
            target: AbilityTarget::Entity(victim),
        }])
        .unwrap();
        assert_eq!(
            sim.cast_session(caster, cast).unwrap().selected,
            Some(AbilityTarget::Entity(victim))
        );
        let caster_slot = sim.registry.get(caster).unwrap();
        let operation = sim.operation_store.casts.find(caster_slot, cast).unwrap();
        sim.set_cast_ready(operation, sim.frame);
        sim.area_work_remaining = 0;
        sim.advance_abilities::<false>(&mut 0, &mut false);
        assert_eq!(
            sim.cast_session(caster, cast).unwrap().selected,
            Some(AbilityTarget::Entity(victim))
        );
        assert!(
            sim.ability_diagnostics()
                .iter()
                .any(|d| d.kind == AbilityDiagnosticKind::CaptureBudget)
        );
        assert!(!sim.has_tag(ScopeTarget::Entity(victim), mark));
        let victim_slot = sim.registry.get(victim).unwrap();
        sim.set_cast_capture(operation, vec![(victim_slot, 0, 0)])
            .unwrap();
        sim.set_cast_ready(operation, sim.frame);
        sim.area_work_remaining = 0;
        sim.advance_abilities::<false>(&mut 0, &mut false);
        assert_eq!(
            sim.cast_session(caster, cast).unwrap().selected,
            Some(AbilityTarget::Entity(victim))
        );
        assert_eq!(sim.cast_session(caster, cast).unwrap().captured.len(), 1);
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::House(HouseId(0)),
            counter: credits,
            delta: 10,
        }])
        .unwrap();
        for _ in 0..3 {
            sim.step(&[]).unwrap();
        }
        assert!(sim.has_tag(ScopeTarget::Entity(victim), mark));
    }

    #[test]
    fn targetless_budget_rejection_cancels_and_refunds() {
        use engine_map::{CellCoord, StaticMap, TerrainCell};
        use std::sync::Arc;
        let text = "[Counter:Credits]\nScope=House\nMin=0\nMax=100\nInitial=100\n[Tag:Mark]\n[Entity:Caster]\nAbilities=Cast\n[Ability:Cast]\nTriggerMode=Active\nChargeTime=1\nCostMode=Prepay\nCost=Credits(10)\nEffects=Eff_SetTag(Self,Mark,true)\n";
        let compiled = compile_ini("targetless-budget.ini", text).unwrap();
        let template = compiled.symbols.template("Caster").unwrap();
        let credits = compiled.symbols.counter("Credits").unwrap();
        let mark = compiled.symbols.tag("Mark").unwrap();
        let ability = compiled.rules.templates()[template.0 as usize].abilities[0];
        let map = Arc::new(
            StaticMap::from_cells(vec![(
                CellCoord { x: 0, y: 0 },
                TerrainCell {
                    ramp: 0,
                    land_type: 0,
                    height: 0,
                    blocked: false,
                    edges: 15,
                },
            )])
            .unwrap(),
        );
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map,
        )
        .unwrap();
        let pos = Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        };
        sim.step(&[Command::Spawn {
            template,
            house: HouseId(0),
            position: pos,
        }])
        .unwrap();
        let caster = sim.entities().next().unwrap();
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster,
            ability,
        }])
        .unwrap();
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), credits),
            Some(90)
        );
        // Inject a depleted frame budget at the public scheduler boundary.
        sim.frame += 1;
        sim.effect_work_remaining = 0;
        let mut derived = 0;
        let mut fused = false;
        sim.advance_abilities::<false>(&mut derived, &mut fused);
        assert!(sim.cast_sessions(caster).is_empty());
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), credits),
            Some(100)
        );
        assert!(!sim.has_tag(ScopeTarget::Entity(caster), mark));
        assert!(sim.ability_cooldown_until(caster, ability).is_none());
    }

    #[test]
    fn capacity_rejection_is_atomic_and_swap_remove_repairs_shared_watchers() {
        let rules = compile_ini("capture-index.ini", "[Entity:Empty]\n")
            .unwrap()
            .rules;
        let mut sim = Sim::new(rules, 1);
        let mut operations = Vec::new();
        for i in 0..256 {
            let caster = SlotHandle {
                slot: i,
                generation: 7,
            };
            let operation = sim.operation_store.insert(OperationRecord {
                ability: AbilityId(0),
                initiator_house: HouseId(0),
                payer: None,
                queue: None,
                trigger: crate::operation_store::TriggerContext::Manual,
                payment: None,
                paid: 0,
                clock: Some(WorkClock::new(0, 0, 1_i64 << 32)),
                held: false,
                waiting_for_funds: false,
                charge_complete: true,
                charge_due: None,
                burst_remaining: 1,
                next_shot_due: None,
                refund_committed: false,
            });
            sim.operation_store
                .casts
                .insert(operation, session(caster, operation), AbilityId(0));
            sim.set_cast_capture(operation, group(256)).unwrap();
            operations.push(operation);
        }
        assert_eq!(sim.abilities.capture_count, MAX_CAPTURED_MEMBERSHIPS);
        let first = SlotHandle {
            slot: 0,
            generation: 7,
        };
        let first_operation = operations[0];
        assert_eq!(
            sim.operation_store
                .casts
                .get(first_operation)
                .unwrap()
                .caster,
            first
        );
        let before = sim
            .operation_store
            .casts
            .get(first_operation)
            .unwrap()
            .captured
            .clone();
        assert_eq!(
            sim.set_cast_capture(first_operation, group(257)),
            Err(AbilityDiagnosticKind::CaptureBudget)
        );
        assert_eq!(sim.abilities.capture_count, MAX_CAPTURED_MEMBERSHIPS);
        assert_eq!(
            sim.operation_store
                .casts
                .get(first_operation)
                .unwrap()
                .captured,
            before
        );
        sim.remove_ability_entity(
            SlotHandle {
                slot: 1000,
                generation: 2,
            },
            &[],
        );
        assert_eq!(sim.abilities.capture_count, MAX_CAPTURED_MEMBERSHIPS);
        for i in (1..256).step_by(2) {
            sim.remove_cast(operations[i as usize], false);
        }
        assert_eq!(sim.abilities.capture_count, 128 * 256);
        for i in (0..256).step_by(2) {
            let caster = SlotHandle {
                slot: i,
                generation: 7,
            };
            let operation = operations[i as usize];
            let session = sim.operation_store.casts.get(operation).unwrap();
            assert_eq!(session.caster, caster);
            for (capture_index, (&(member, _, _), &index)) in session
                .captured
                .iter()
                .zip(&session.watcher_indices)
                .enumerate()
            {
                let reverse = sim.abilities.watchers[member.slot as usize][index];
                assert!(reverse.member == member && reverse.operation == operation);
                assert_eq!(reverse.capture_index, capture_index);
            }
        }
        sim.set_cast_capture(first_operation, group(257)).unwrap();
        assert_eq!(sim.abilities.capture_count, 128 * 256 + 1);
    }
}
