// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(in crate::events) fn commit_writes(
        &mut self,
        writes: &[PendingWrite],
        context: EventContext,
        queue: &mut Vec<Event>,
        chain: &mut ChainProgress,
    ) {
        for &write in writes
            .iter()
            .filter(|write| !matches!(write.op, Write::Destroy))
        {
            self.commit_write(write, context, queue, chain);
        }
        // Despawn after all writes so lifecycle cleanup removes any newly set links.
        for &write in writes
            .iter()
            .filter(|write| matches!(write.op, Write::Destroy))
        {
            self.commit_write(write, context, queue, chain);
        }
        self.flush_pending_statuses();
    }

    fn commit_write(
        &mut self,
        write: PendingWrite,
        context: EventContext,
        queue: &mut Vec<Event>,
        chain: &mut ChainProgress,
    ) {
        let event = Event {
            sequence_parent: context.event.sequence_parent,
            ..write.event
        };
        match write.op {
            Write::Tag(tag, present) => match write.target {
                SlotTarget::Entity(entity) => self.set_entity_tag(entity.slot, tag, present),
                SlotTarget::House(id) => {
                    self.houses[id.0 as usize].tags.set(tag.0 as usize, present)
                }
                target => self.set_group_tag(target, tag, present),
            },
            Write::Counter(id, counter) => {
                self.set_counter(write.target, id, counter.amount as i64);
                queue.push(Event {
                    sequence_parent: event.sequence_parent,
                    caster_house: event.caster_house,
                    ..Event::counter(write.target, id, event.depth + 1)
                });
            }
            Write::Signal(id, timer) => {
                let target = TimerTarget::from_subject(write.target).expect("valid timer target");
                let kind = TimerKind::Signal(id);
                if timer.cancel {
                    self.timers.cancel(target, kind);
                } else {
                    let base = timer
                        .reset
                        .map(|delay| self.frame.saturating_add(delay))
                        .or_else(|| self.timers.due(target, kind));
                    if let Some(base) = base {
                        let due = base.saturating_add(timer.extend);
                        if timer.reset.is_some() {
                            let source = if matches!(
                                event.bucket,
                                Some(
                                    Bucket::Damage(_) | Bucket::ReachTarget | Bucket::TilePulse(_)
                                )
                            ) {
                                event.source
                            } else {
                                event.source.or_else(|| event.entity())
                            };
                            self.timers.set_with_caster(
                                target,
                                kind,
                                due,
                                event.caster_house,
                                source,
                            );
                        } else {
                            self.timers.set(target, kind, due);
                        }
                    }
                }
            }
            Write::Modifier(kind, source, modifier) => {
                if let SlotTarget::Entity(target) = write.target {
                    let factor = match modifier {
                        ModifierWrite::Remove => None,
                        ModifierWrite::Set(factor) => Some(factor),
                    };
                    self.entities.modifiers.set(target, source, kind, factor);
                }
            }
            Write::Status(id, present) => {
                if let SlotTarget::Entity(target) = write.target {
                    self.entities
                        .statuses
                        .set(&self.rules, target, id, present, self.frame);
                }
            }
            Write::Heal(amount) => {
                let SlotTarget::Entity(target) = write.target else {
                    unreachable!("heal target must be an entity");
                };
                self.commit_heal(target, amount);
            }
            Write::Damage(warhead, damage) => {
                let SlotTarget::Entity(target) = write.target else {
                    unreachable!("damage target must be an entity");
                };
                let token = chain.token(&mut self.damage);
                let (caster_house, source, firepower) = damage_group(&write, context.firepower);
                let depth = if event.depth == 0
                    && matches!(
                        write.rule,
                        EffectOrigin::Ability(..) | EffectOrigin::Cast(..)
                    ) {
                    // A shot starts its own damage chain. Later sequence stages
                    // and rule-derived damage still advance their inherited depth.
                    0
                } else {
                    event.depth + 1
                };
                self.damage.pending.push(Hit {
                    source,
                    target,
                    caster_house,
                    firepower,
                    damage: damage.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64,
                    warhead,
                    depth,
                    chain: Some(token),
                    sequence_parent: event.sequence_parent,
                });
            }
            Write::TileEffect(id) => {
                if let SlotTarget::Entity(target) = write.target
                    && let Some(position) = self.position_slot(target)
                {
                    let source = if matches!(
                        event.bucket,
                        Some(Bucket::Damage(_) | Bucket::ReachTarget | Bucket::TilePulse(_))
                    ) {
                        event.source
                    } else {
                        event.source.or_else(|| event.entity())
                    };
                    let def = &self.rules.tile_effects[id.0 as usize];
                    self.tile_effects.apply(
                        position.cell_floor(),
                        id,
                        source,
                        event.caster_house,
                        self.frame,
                        def,
                    );
                }
            }
            Write::PreventDeath => self.damage.prevent_death = true,
            Write::SetDamage(_) => {}
            Write::Transfer(..) => unreachable!("transfers are resolved before commit"),
            Write::Launch(template, source) => {
                let SlotTarget::Entity(target) = write.target else {
                    unreachable!("projectile launch target must be an entity");
                };
                let firepower = context
                    .firepower
                    .expect("selected ability has a firepower factor");
                self.launch_projectile(source, target, template, firepower)
                    .expect("validated projectile and reserved birth capacity");
            }
            Write::Destroy => {
                if let SlotTarget::Entity(entity) = write.target
                    && self.is_alive_slot(entity)
                {
                    self.mark_ability_refunds_for_destroy(entity);
                    self.despawn_entity_with_refund(entity, false);
                }
            }
        }
    }
}
