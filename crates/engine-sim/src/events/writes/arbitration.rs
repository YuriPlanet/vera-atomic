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
        let attribution = writes.first().map(|write| write.event);
        // Synchronous edits share the bucket pre-state and cannot choose a
        // winner according to the order of named rules.
        let mut synchronous: Option<(DamageRewrite, EventId)> = None;
        for write in writes.iter() {
            let candidate = match write.op {
                Write::Counter(
                    id,
                    CounterWrite {
                        intercept: Some(kind),
                        ..
                    },
                ) => Some(DamageRewrite::Intercept(write.target, id, kind)),
                Write::SetDamage(value) => Some(DamageRewrite::Replace(write.target, value)),
                _ => None,
            };
            if let Some(candidate) = candidate {
                if let Some((previous, rule)) = synchronous {
                    if previous != candidate {
                        return Err((rule.min(write.rule), DiagnosticKind::AmbiguousInterception));
                    }
                } else {
                    synchronous = Some((candidate, write.rule));
                }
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
        let mut remaining = self.damage.remaining;
        let mut absorbed = 0_i64;
        while read < writes.len() {
            let mut merged = writes[read];
            read += 1;
            while let Some(next) = writes.get(read)
                && (next.target, next.op.field()) == (merged.target, merged.op.field())
                && (!matches!(merged.op, Write::Damage(..))
                    || damage_group(next, firepower) == damage_group(&merged, firepower))
            {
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
                    if let Some(intercept) = counter.intercept
                        && self.damage.remaining > 0
                    {
                        let old = self
                            .counter_slot(merged.target, *id)
                            .expect("valid counter target");
                        let floor = self.rules.counters()[id.0 as usize].min;
                        let available = (i128::from(old) - i128::from(floor)).max(0);
                        let (removed, spent) = match intercept {
                            Interception::Legacy => {
                                let spent = available.min(i128::from(remaining));
                                (spent, spent)
                            }
                            Interception::Redirect(armor, cap, penetration, overflow) => {
                                let factor = self
                                    .rules
                                    .damage_response(self.damage.warhead, Some(armor))
                                    .factor;
                                damage::redirect_interception(
                                    remaining,
                                    available,
                                    factor,
                                    cap,
                                    penetration,
                                    overflow,
                                )
                            }
                        };
                        remaining -= removed as i64;
                        absorbed = absorbed.saturating_add(removed as i64);
                        counter.amount -= spent;
                    }
                    let Some(value) = self.counter_candidate(merged.target, *id, counter.amount)
                    else {
                        continue;
                    };
                    counter.amount = i128::from(value);
                    budget.reserve(merged.rule)?;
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
                Write::SetDamage(value) => remaining = *value,
                Write::Damage(_, damage) => {
                    let SlotTarget::Entity(entity) = merged.target else {
                        unreachable!("damage target must be an entity");
                    };
                    if *damage == 0 || self.entities.health.get(entity.slot).is_none() {
                        continue;
                    }
                    budget.reserve(merged.rule)?;
                }
                _ => {}
            }
            writes[kept] = merged;
            kept += 1;
        }
        writes.truncate(kept);
        self.reserve_tile_capacity(writes)?;
        if absorbed != 0 {
            let (_, rule) = synchronous.expect("interception has a rule");
            writes.push(PendingWrite {
                target: SlotTarget::Global,
                op: Write::Absorbed(absorbed),
                rule,
                event: attribution.expect("interception has a write"),
                damage_origin: None,
            });
        }
        Ok(remaining)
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
                rule = Some(rule.map_or(write.rule, |previous: EventId| previous.min(write.rule)));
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
