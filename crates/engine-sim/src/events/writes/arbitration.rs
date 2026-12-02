// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(in crate::events) fn prepare_writes(
        &self,
        writes: &mut Vec<PendingWrite>,
        budget: &mut DerivedBudget,
        firepower: Option<i64>,
    ) -> BucketResult<i64> {
        // Refund sessions invalidated by this entire bucket exactly once.
        let mut destroyed: Vec<_> = writes
            .iter()
            .filter_map(|write| {
                if let (Write::Destroy, SlotTarget::Entity(entity)) = (write.op, write.target) {
                    Some((entity, *write))
                } else {
                    None
                }
            })
            .collect();
        destroyed.sort_unstable_by_key(|(entity, write)| (*entity, write.rule));
        destroyed.dedup_by_key(|(entity, _)| *entity);
        for &(factory, write) in &destroyed {
            if self.is_alive_slot(factory) {
                self.production_refunds(factory, |payer, counter, amount| {
                    writes.push(PendingWrite {
                        target: SlotTarget::House(payer),
                        op: Write::Counter(
                            counter,
                            CounterWrite {
                                amount: i128::from(amount),
                                set: None,
                            },
                        ),
                        rule: write.rule,
                        event: write.event,
                        damage_origin: None,
                    })
                });
            }
        }
        if let Some((_, origin)) = destroyed.first().copied() {
            let entities: Vec<_> = destroyed.iter().map(|(entity, _)| *entity).collect();
            for (_, _, house, counter, amount) in self.ability_refunds_for_destroy(&entities) {
                writes.push(PendingWrite {
                    target: SlotTarget::House(house),
                    op: Write::Counter(
                        counter,
                        CounterWrite {
                            amount: i128::from(amount),
                            set: None,
                        },
                    ),
                    rule: origin.rule,
                    event: origin.event,
                    damage_origin: None,
                });
            }
        }
        let has_transfers = writes
            .iter()
            .any(|write| matches!(write.op, Write::Transfer(..)));
        let mut rewrite = None;
        for write in writes.iter() {
            if let Write::SetDamage(value) = write.op {
                if value < 0 {
                    return Err((write.rule, DiagnosticKind::InvalidDamageRewrite));
                }
                if let Some((previous, origin)) = rewrite
                    && previous != value
                {
                    return Err((
                        std::cmp::min(origin, write.rule),
                        DiagnosticKind::ConflictingDamageWrites,
                    ));
                }
                rewrite = Some((value, write.rule));
            }
        }
        writes.sort_unstable_by_key(|write| {
            (
                write.target,
                write.op.field(),
                if matches!(write.op, Write::Damage(..)) {
                    damage_group(write, firepower)
                } else {
                    (None, None, None)
                },
            )
        });
        let mut read = 0;
        let mut kept = 0;
        let mut launch_capacity = self.registry.available().min(self.entities.available());
        while read < writes.len() {
            let mut merged = writes[read];
            read += 1;
            while let Some(next) = writes.get(read)
                && !matches!(merged.op, Write::Launch(..) | Write::Transfer(..))
                && (next.target, next.op.field()) == (merged.target, merged.op.field())
                && (!matches!(merged.op, Write::Damage(..))
                    || damage_group(next, firepower) == damage_group(&merged, firepower))
            {
                if let (Write::Counter(_, a), Write::Counter(_, b)) = (merged.op, next.op)
                    && let (Some(a), Some(b)) = (a.set, b.set)
                    && a != b
                {
                    return Err((
                        merged.rule.min(next.rule),
                        DiagnosticKind::ConflictingDamageWrites,
                    ));
                }
                let preferred = |event: Event| {
                    (
                        event.caster_house.is_none(),
                        event.caster_house,
                        event.source.is_none(),
                        event.source,
                    )
                };
                let choose_next = match (merged.op, next.op) {
                    (Write::Signal(_, a), Write::Signal(_, b)) => match (a.reset, b.reset) {
                        (Some(a), Some(b)) if a != b => b < a,
                        (None, Some(_)) => true,
                        (Some(_), None) => false,
                        _ => preferred(next.event) < preferred(merged.event),
                    },
                    _ => preferred(next.event) < preferred(merged.event),
                };
                if choose_next {
                    merged.event = next.event;
                    merged.damage_origin = next.damage_origin;
                }
                merged.op.merge(next.op);
                merged.rule = merged.rule.min(next.rule);
                read += 1;
            }
            match &mut merged.op {
                Write::Counter(id, counter) => {
                    let Some(value) = self.counter_write_candidate(merged.target, *id, *counter)
                    else {
                        continue;
                    };
                    counter.amount = i128::from(value);
                    if !has_transfers {
                        budget.reserve(merged.rule)?;
                    }
                }
                Write::Heal(amount) => {
                    let SlotTarget::Entity(entity) = merged.target else {
                        unreachable!("heal target must be an entity");
                    };
                    let Some(healing) = self.heal_candidate(entity, *amount).filter(|&v| v > 0)
                    else {
                        continue;
                    };
                    *amount = healing;
                }
                Write::SetDamage(_) => continue,
                Write::Damage(_, damage) => {
                    let SlotTarget::Entity(entity) = merged.target else {
                        unreachable!("damage target must be an entity");
                    };
                    if *damage == 0 || self.entities.health.get(entity.slot).is_none() {
                        continue;
                    }
                    budget.reserve(merged.rule)?;
                }
                Write::Launch(..) => {
                    launch_capacity = launch_capacity
                        .checked_sub(1)
                        .ok_or((merged.rule, DiagnosticKind::EntityCapacity))?;
                }
                _ => {}
            }
            writes[kept] = merged;
            kept += 1;
        }
        writes.truncate(kept);
        self.reserve_tile_capacity(writes)?;
        if has_transfers {
            self.prepare_transfers(writes, budget, firepower)?;
        }
        Ok(rewrite.map_or(self.damage.remaining, |(remaining, _)| remaining))
    }

    fn counter_write_candidate(
        &self,
        target: SlotTarget,
        id: CounterId,
        write: CounterWrite,
    ) -> Option<i64> {
        let staged = self.damage.stage_counter(target, id);
        if staged.is_none() && write.set.is_none() {
            return self.counter_candidate(target, id, write.amount);
        }
        let old =
            staged.unwrap_or_else(|| self.counter_slot(target, id).expect("valid counter target"));
        let base = write.set.unwrap_or(old);
        let def = &self.rules.counters()[id.0 as usize];
        let value = (i128::from(base) + write.amount)
            .clamp(i128::from(def.min), i128::from(def.max)) as i64;
        (value != old).then_some(value)
    }

    fn reserve_tile_capacity(&self, writes: &[PendingWrite]) -> BucketResult {
        let available = MAX_ACTIVE_TILE_EFFECTS - self.active_tile_effects();
        if writes.len() <= available {
            return Ok(());
        }
        let mut pending = Vec::new();
        let mut rule = None;
        for write in writes {
            if let (Write::TileEffect(id), SlotTarget::Entity(target)) = (write.op, write.target)
                && let Some(position) = self.position_slot(target)
                && let Some(pair) = self.tile_effects.new_pair(position.cell_floor(), id)
            {
                pending.push(pair);
                rule = Some(rule.map_or(write.rule, |previous: EffectOrigin| {
                    previous.min(write.rule)
                }));
            }
        }
        if let Some(rule) = rule {
            pending.sort_unstable();
            pending.dedup();
            if pending.len() > available {
                return Err((rule, DiagnosticKind::TileCapacityLimit));
            }
        }
        Ok(())
    }
}
