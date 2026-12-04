// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Derived reverse links for bounded captured memberships.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Watcher {
    pub(super) member: SlotHandle,
    pub(super) caster: SlotHandle,
    pub(super) cast: CastId,
    capture_index: usize,
}

impl Abilities {
    /// Remove each reverse link in O(1), repairing the swapped link's owner.
    pub(super) fn remove_watchers(
        &mut self,
        caster: SlotHandle,
        cast: CastId,
        captured: &[(SlotHandle, i32, i32)],
        indices: &[usize],
    ) {
        debug_assert_eq!(captured.len(), indices.len());
        for (capture_index, (&(member, _, _), &index)) in captured.iter().zip(indices).enumerate() {
            let watchers = &mut self.watchers[member.slot as usize];
            let expected = watchers[index];
            assert!(
                expected.member == member
                    && expected.caster == caster
                    && expected.cast == cast
                    && expected.capture_index == capture_index,
                "reverse link identity"
            );
            let removed = watchers.swap_remove(index);
            debug_assert_eq!(removed.member, member);
            debug_assert_eq!(removed.capture_index, capture_index);
            if let Some(moved) = watchers.get(index).copied() {
                let session = self.session_mut(moved.caster).expect("reverse link owner");
                assert_eq!(session.id, moved.cast, "reverse link generation");
                session.watcher_indices[moved.capture_index] = index;
            }
        }
        self.capture_count -= captured.len();
    }
}

impl Sim {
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
            caster_house: Some(self.operation_store.record(session.operation).payer),
            target: selection.entity,
            target_cell: None,
            depth: 0,
            sequence_parent: None,
        };
        if let Some(entity) = selection.entity {
            if !self.is_alive_slot(entity) {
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
        let result = self.search_area_targets_at(session.caster, pose, event, area, &mut budget);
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
        caster: SlotHandle,
        captured: Vec<(SlotHandle, i32, i32)>,
    ) -> Result<(), AbilityDiagnosticKind> {
        let session = self.abilities.session(caster).expect("live cast");
        let id = session.id;
        let old_len = session.captured.len();
        if self.abilities.capture_count - old_len + captured.len() > MAX_CAPTURED_MEMBERSHIPS {
            return Err(AbilityDiagnosticKind::CaptureBudget);
        }
        debug_assert!(captured.windows(2).all(|pair| pair[0].0 < pair[1].0));
        let session = self.abilities.session_mut(caster).expect("live cast");
        let old = std::mem::take(&mut session.captured);
        let old_indices = std::mem::take(&mut session.watcher_indices);
        self.abilities
            .remove_watchers(caster, id, &old, &old_indices);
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
                caster,
                cast: id,
                capture_index,
            });
        }
        self.abilities.capture_count += captured.len();
        let session = self.abilities.session_mut(caster).expect("live cast");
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
            id: CastId(u64::from(caster.slot)),
            caster,
            operation,
            stage: 0,
            queued: None,
            selection: None,
            captured: Vec::new(),
            watcher_indices: Vec::new(),
            executing: false,
            invalidated: false,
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
    fn prepared_entity_target_is_rechecked_after_funds_wait() {
        use engine_map::{CellCoord, StaticMap, TerrainCell};
        use std::sync::Arc;
        let text = "[Counter:Credits]\nScope=House\nMin=0\nMax=100\nInitial=0\n[Tag:Mark]\n[Entity:Caster]\nComponents=Abilities\nAbilities=Cast\n[Entity:Victim]\n[Ability:Cast]\nTriggerMode=Active\nCostMode=PayOnCast\nCost=Credits(10)\nCooldown=4\nCastSteps=Pick\n[CastStep:Pick]\nInput=Entity\nEffects=Eff_SetTag(Target,Mark,true)\n";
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
        let cast = sim.cast_session(caster).unwrap().id;
        sim.step(&[Command::SelectAbilityTarget {
            house: HouseId(0),
            caster,
            cast,
            target: AbilityTarget::Entity(victim),
        }])
        .unwrap();
        let handle = sim.registry.get(caster).unwrap();
        sim.abilities
            .session_mut(handle)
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
        assert!(sim.cast_session(caster).unwrap().selected.is_none());
        assert_eq!(
            sim.counter(ScopeTarget::House(HouseId(0)), credits),
            Some(10)
        );
        assert!(sim.ability_cooldown_until(caster, ability).is_none());
        assert!(!sim.has_tag(ScopeTarget::Entity(replacement), mark));
    }

    #[test]
    fn targetless_budget_rejection_cancels_and_refunds() {
        use engine_map::{CellCoord, StaticMap, TerrainCell};
        use std::sync::Arc;
        let text = "[Counter:Credits]\nScope=House\nMin=0\nMax=100\nInitial=100\n[Tag:Mark]\n[Entity:Caster]\nComponents=Abilities\nAbilities=Cast\n[Ability:Cast]\nTriggerMode=Active\nChargeTime=1\nCostMode=Prepay\nCost=Credits(10)\nEffects=Eff_SetTag(Self,Mark,true)\n";
        let compiled = compile_ini("targetless-budget.ini", text).unwrap();
        let template = compiled.symbols.template("Caster").unwrap();
        let credits = compiled.symbols.counter("Credits").unwrap();
        let mark = compiled.symbols.tag("Mark").unwrap();
        let ability = compiled.rules.templates()[template.0 as usize].abilities[0];
        let map = Arc::new(
            StaticMap::from_cells(vec![(
                CellCoord { x: 0, y: 0 },
                TerrainCell {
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
        assert!(sim.cast_session(caster).is_none());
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
        sim.abilities.sessions.resize_with(256, || None);
        for i in 0..256 {
            let caster = SlotHandle {
                slot: i,
                generation: 7,
            };
            let operation = sim.operation_store.insert(OperationRecord {
                ability: AbilityId(0),
                payer: HouseId(0),
                cost: None,
                mode: CostMode::Prepay,
                paid: 0,
                clock: Some(WorkClock::new(0, 0, 1_i64 << 32)),
                held: false,
                waiting_for_funds: false,
                charge_complete: true,
                charge_due: None,
                refund_committed: false,
            });
            sim.abilities.sessions[i as usize] = Some(session(caster, operation));
            sim.set_cast_capture(caster, group(256)).unwrap();
        }
        assert_eq!(sim.abilities.capture_count, MAX_CAPTURED_MEMBERSHIPS);
        let first = SlotHandle {
            slot: 0,
            generation: 7,
        };
        let before = sim.abilities.session(first).unwrap().captured.clone();
        assert_eq!(
            sim.set_cast_capture(first, group(257)),
            Err(AbilityDiagnosticKind::CaptureBudget)
        );
        assert_eq!(sim.abilities.capture_count, MAX_CAPTURED_MEMBERSHIPS);
        assert_eq!(sim.abilities.session(first).unwrap().captured, before);
        sim.remove_ability_entity(SlotHandle {
            slot: 1000,
            generation: 2,
        });
        assert_eq!(sim.abilities.capture_count, MAX_CAPTURED_MEMBERSHIPS);
        for i in (1..256).step_by(2) {
            sim.remove_cast(
                SlotHandle {
                    slot: i,
                    generation: 7,
                },
                false,
            );
        }
        assert_eq!(sim.abilities.capture_count, 128 * 256);
        for i in (0..256).step_by(2) {
            let caster = SlotHandle {
                slot: i,
                generation: 7,
            };
            let session = sim.abilities.session(caster).unwrap();
            for (capture_index, (&(member, _, _), &index)) in session
                .captured
                .iter()
                .zip(&session.watcher_indices)
                .enumerate()
            {
                let reverse = sim.abilities.watchers[member.slot as usize][index];
                assert!(
                    reverse.member == member
                        && reverse.caster == caster
                        && reverse.cast == session.id
                );
                assert_eq!(reverse.capture_index, capture_index);
            }
        }
        sim.set_cast_capture(first, group(257)).unwrap();
        assert_eq!(sim.abilities.capture_count, 128 * 256 + 1);
    }
}
