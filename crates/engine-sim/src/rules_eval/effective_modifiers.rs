// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Lazily cached factors. Authoritative state remains in each source.
use super::{Sim, SlotHandle, storage::DenseSparseSet};
use engine_schema::ModifierKind;
use std::sync::OnceLock;

const ONE: i64 = 1 << 32;
const KIND_COUNT: usize = ModifierKind::RechargeSpeed as usize + 1;

#[derive(Clone, Copy)]
struct Factor {
    value: i64,
    work: usize,
}

#[derive(Default)]
pub(crate) struct EffectiveModifiers {
    factors: [OnceLock<Factor>; KIND_COUNT],
}

impl EffectiveModifiers {
    pub(crate) fn invalidate(
        cache: &mut DenseSparseSet<Self>,
        entity: SlotHandle,
        has_entries: bool,
    ) {
        if !has_entries {
            cache.remove(entity.slot);
        } else if let Some(entry) = cache.get_mut(entity.slot) {
            for factor in &mut entry.factors {
                factor.take();
            }
        } else {
            cache.insert(entity.slot, Self::default());
        }
    }
}

impl Sim {
    pub(crate) fn invalidate_effective_modifiers(&mut self, entity: SlotHandle) {
        self.entities.invalidate_effective_modifiers(entity);
    }

    pub(crate) fn combined_modifier_bounded(
        &self,
        entity: SlotHandle,
        kind: ModifierKind,
        budget: &mut usize,
    ) -> Result<i64, ()> {
        let Some(cache) = self.entities.effective_modifiers.get(entity.slot) else {
            return Ok(ONE);
        };
        let cell = &cache.factors[kind as usize];
        if let Some(factor) = cell.get() {
            let Some(remaining) = budget.checked_sub(factor.work) else {
                *budget = 0;
                return Err(());
            };
            *budget = remaining;
            return Ok(factor.value);
        }
        let initial = *budget;
        let base = self
            .entities
            .modifiers
            .factor_bounded(entity, kind, budget)?;
        let base =
            self.entities
                .data_links
                .factor_bounded(&self.rules, entity, kind, base, budget)?;
        let value =
            self.entities
                .statuses
                .factor_bounded(&self.rules, entity, kind, base, budget)?;
        let _ = cell.set(Factor {
            value,
            work: initial - *budget,
        });
        Ok(value)
    }

    pub(crate) fn combined_modifier(&self, entity: SlotHandle, kind: ModifierKind) -> i64 {
        let mut budget = usize::MAX;
        self.combined_modifier_bounded(entity, kind, &mut budget)
            .expect("bounded status modifiers")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, HouseId, Position, SimFixed};
    use engine_schema::{StatusId, compile_ini};

    #[test]
    fn cold_warm_budget_and_dirty_status_changes_match() {
        fn assert_sync<T: Sync>() {}
        assert_sync::<Sim>();
        let compiled = compile_ini("cache.ini", "[Status:Slow]\nModifiers=MoveSpeed(0.5)\n[Status:Empty]\n[Entity:Unit]\nStatuses=Slow,Empty\n").unwrap();
        let unit = compiled.symbols.template("Unit").unwrap();
        let slow = StatusId(1);
        let empty = StatusId(0);
        let mut sim = Sim::new(compiled.rules, 1);
        sim.step(&[Command::Spawn {
            template: unit,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits(0),
                y: SimFixed::from_bits(0),
            },
        }])
        .unwrap();
        let entity = sim.registry.get(sim.entities().next().unwrap()).unwrap();
        let kind = ModifierKind::MoveSpeed;
        sim.invalidate_effective_modifiers(entity);
        let mut budget = 2;
        assert_eq!(
            sim.combined_modifier_bounded(entity, kind, &mut budget),
            Err(())
        );
        assert_eq!(budget, 0);
        assert!(
            sim.entities
                .effective_modifiers
                .get(entity.slot)
                .unwrap()
                .factors[kind as usize]
                .get()
                .is_none()
        );
        let mut budget = 4;
        assert_eq!(
            sim.combined_modifier_bounded(entity, kind, &mut budget),
            Ok(ONE / 2)
        );
        assert_eq!(budget, 1);
        let mut budget = 2;
        assert_eq!(
            sim.combined_modifier_bounded(entity, kind, &mut budget),
            Err(())
        );
        assert_eq!(budget, 0);
        sim.set_status_presence(entity, slow, false);
        let mut budget = 1;
        assert_eq!(
            sim.combined_modifier_bounded(entity, kind, &mut budget),
            Ok(ONE)
        );
        assert_eq!(budget, 0);
        sim.set_status_presence(entity, empty, false);
        assert!(sim.entities.effective_modifiers.get(entity.slot).is_none());
        assert_eq!(sim.combined_modifier_bounded(entity, kind, &mut 0), Ok(ONE));
    }

    #[test]
    fn source_despawn_refreshes_survivor_and_reused_slot() {
        let compiled = compile_ini("factors.ini", "[Status:Slow]\nModifiers=MoveSpeed(0.5)\n[Entity:Source]\n[Entity:Unit]\nStatuses=Slow\n").unwrap();
        let source = compiled.symbols.template("Source").unwrap();
        let unit = compiled.symbols.template("Unit").unwrap();
        let mut sim = Sim::new(compiled.rules, 1);
        let spawn = |template| Command::Spawn {
            template,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits(0),
                y: SimFixed::from_bits(0),
            },
        };
        sim.step(&[spawn(source), spawn(unit)]).unwrap();
        let ids: Vec<_> = sim.entities().collect();
        let retired = sim.registry.get(ids[0]).unwrap();
        let survivor = sim.registry.get(ids[1]).unwrap();
        let kind = ModifierKind::MoveSpeed;
        assert!(
            sim.entities
                .modifiers
                .set(survivor, retired, kind, Some(ONE * 3 / 2))
        );
        sim.invalidate_effective_modifiers(survivor);
        assert_eq!(sim.combined_modifier(survivor, kind), ONE * 3 / 4);
        sim.despawn_entity::<false>(retired);
        assert_eq!(sim.combined_modifier(survivor, kind), ONE / 2);
        sim.set_status_presence(survivor, StatusId(0), false);
        assert_eq!(
            sim.combined_modifier_bounded(survivor, kind, &mut 0),
            Ok(ONE)
        );

        sim.step(&[spawn(source)]).unwrap();
        let replacement = sim.entities().find(|&id| id != ids[1]).unwrap();
        let replacement = sim.registry.get(replacement).unwrap();
        assert_eq!(replacement.slot, retired.slot);
        assert_ne!(replacement.generation, retired.generation);
        assert_eq!(
            sim.combined_modifier_bounded(replacement, kind, &mut 0),
            Ok(ONE)
        );
    }
}
