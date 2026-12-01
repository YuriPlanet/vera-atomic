// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
//! Bounded automatic weapon selection on a map-indexed spatial snapshot.
use super::spatial::spend;
use super::{
    damage::Hit,
    events::Event,
    hash::Fnv,
    storage::BitSet,
    timers::{TimerKind, TimerTarget},
    *,
};
use engine_schema::{ModifierKind, Relation, TriggerMode};

const MAX_RANGE: i64 = 64i64 << 32;
const PER_SHOOTER: usize = 2048;
const PER_FRAME: usize = 65536;
// At least one slot and chunk plus two units of candidate/relation work:
// shooter and target, or shooter and an explicit self-relation check.
const MIN_SELECTION_WORK: usize = 4;

#[derive(Clone, Copy)]
pub(super) struct FireIntent {
    pub(super) source: SlotHandle,
    pub(super) target: SlotHandle,
    pub(super) effect: Effect,
    pub(super) firepower: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeaponDiagnostic {
    pub entity: Option<EntityId>,
    pub kind: WeaponDiagnosticKind,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeaponDiagnosticKind {
    ShooterBudget,
    FrameBudget,
    EntityCapacity,
    EventLimit,
    FrameEventLimit,
    SplashWorkLimit,
}

pub(super) struct Weapons {
    active: BitSet,
    active_count: usize,
    cursor: Option<u32>,
    diagnostics: Vec<WeaponDiagnostic>,
}
impl Weapons {
    pub(super) fn new() -> Self {
        Self {
            active: BitSet::default(),
            active_count: 0,
            cursor: None,
            diagnostics: Vec::new(),
        }
    }
    pub(super) fn clear_diagnostics(&mut self) {
        self.diagnostics.clear();
    }
    pub(super) fn spawn(&mut self, entity: SlotHandle, count: usize) {
        if count > 0 {
            self.active.set(entity.slot as usize, true);
            self.active_count += 1;
        }
    }
    pub(super) fn despawn(&mut self, entity: SlotHandle) {
        if self.active.contains(entity.slot as usize) {
            self.active.set(entity.slot as usize, false);
            self.active_count -= 1;
        }
        if self.active_count == 0 {
            self.cursor = None;
        }
    }
    pub(super) fn hash(&self, h: &mut Fnv) {
        h.u64(self.active_count as u64);
        for slot in self.active.iter_from(0) {
            h.u32(slot as u32);
        }
        match self.cursor {
            Some(slot) => {
                h.u8(1);
                h.u32(slot)
            }
            None => h.u8(0),
        }
    }
}

pub(super) fn supported(rules: &Rules, entity: &engine_schema::EntityDef, has_map: bool) -> bool {
    if entity.weapon_slots.is_empty() {
        return !entity.components.contains(&Component::Weapons);
    }
    has_map
        && entity.weapon_slots.iter().all(|id| {
            let Some(slot) = rules.weapon_slots.get(id.0 as usize) else {
                return false;
            };
            let Some(ability) = slot
                .ability
                .and_then(|id| rules.abilities.get(id.0 as usize))
            else {
                return false;
            };
            let [effect] = ability.effects.as_slice() else {
                return false;
            };
            let mut effect_budget = PER_SHOOTER - MIN_SELECTION_WORK;
            let Ok(effect) = effects::resolve_leaf(rules, *effect, &mut effect_budget) else {
                return false;
            };
            slot.range.is_some_and(|r| (0..=MAX_RANGE).contains(&r))
                && slot
                    .acquire_warhead
                    .is_none_or(|id| rules.warheads.get(id.0 as usize).is_some())
                && slot
                    .select_conditions
                    .iter()
                    .all(|&c| target_filter::condition_supported(rules, c))
                && slot
                    .target_filter
                    .is_none_or(|f| target_filter::supported(rules, f))
                && ability
                    .target_filter
                    .is_none_or(|f| target_filter::supported(rules, f))
                && ability.trigger_mode == Some(TriggerMode::Auto)
                && ability.cooldown.is_some_and(|v| v > 0)
                && match effect {
                    Effect::DealDamage(ActorSelector::Target, _, _) => true,
                    Effect::SpawnEntity(template) => {
                        slot.acquire_warhead.is_some()
                            && rules
                                .templates()
                                .get(template.0 as usize)
                                .is_some_and(|def| {
                                    def.locomotor
                                        .and_then(|id| rules.locomotors.get(id.0 as usize))
                                        .is_some_and(crate::projectile::valid_locomotor)
                                })
                    }
                    _ => false,
                }
                && ability.auto_charge.is_none()
                && ability.charge_time.is_none()
                && ability.cost_mode.is_none()
                && ability.cast_steps.is_empty()
                && ability.cancel_on_right_click.is_none()
                && ability.step_connect.is_none()
                && ability.on_cancel_effect.is_empty()
                && ability.queue_manager.is_none()
                && ability.produce_entity.is_none()
                && ability.eject_effect.is_empty()
                && ability.data_link.is_none()
        })
}

impl Sim {
    pub fn weapon_diagnostics(&self) -> &[WeaponDiagnostic] {
        &self.weapons.diagnostics
    }
    fn select_weapon(
        &self,
        shooter: SlotHandle,
        budget: &mut usize,
    ) -> Result<Option<(usize, FireIntent, u64)>, ()> {
        let entity =
            &self.rules.templates()[self.entities.templates[shooter.slot as usize].0 as usize];
        let modifiers = &self.entities.modifiers;
        let rate = modifiers.factor_bounded(shooter, ModifierKind::AttackSpeed, budget)?;
        if rate == 0 {
            spend(budget)?;
            return Ok(None);
        }
        let origin = self.entities.positions[shooter.slot as usize];
        let range = modifiers.factor_bounded(shooter, ModifierKind::Range, budget)?;
        for (weapon_index, id) in entity.weapon_slots.iter().enumerate() {
            if *budget == 0 {
                return Err(());
            }
            *budget -= 1;
            if self
                .timers
                .due(
                    TimerTarget::Entity(shooter),
                    TimerKind::AbilityCooldown(weapon_index as u32),
                )
                .is_some_and(|due| due > self.frame)
            {
                continue;
            }
            let slot = &self.rules.weapon_slots[id.0 as usize];
            let ability = &self.rules.abilities[slot.ability.unwrap().0 as usize];
            let [effect] = ability.effects.as_slice() else {
                unreachable!()
            };
            let effect = effects::resolve_leaf(&self.rules, *effect, budget)?;
            let acquire_warhead = slot.acquire_warhead.or(match effect {
                Effect::DealDamage(_, _, warhead) => warhead,
                _ => None,
            });
            let radius = ((i128::from(slot.range.unwrap()) * i128::from(range)) >> 32)
                .clamp(0, i128::from(MAX_RANGE)) as i64;
            let area = spatial::SearchArea::new(origin, radius)?;
            let mut best: Option<(i128, u32, SlotHandle)> = None;
            self.spatial.visit_vitality(
                area,
                &self.entities.positions,
                budget,
                |index, distance, budget| {
                    let target = SlotHandle {
                        slot: index,
                        generation: self.entities.generations[index as usize],
                    };
                    let Some(template) = self.template_slot(target) else {
                        return Ok(());
                    };
                    let event = Event {
                        bucket: None,
                        subject: SlotTarget::Entity(shooter),
                        source: Some(shooter),
                        target: Some(target),
                        depth: 0,
                        sequence_parent: None,
                    };
                    if slot.target_filter.is_none()
                        && ability.target_filter.is_none()
                        && self.house_setup[self.entities.owners[shooter.slot as usize].0 as usize]
                            .alliance
                            == self.house_setup
                                [self.entities.owners[target.slot as usize].0 as usize]
                                .alliance
                    {
                        return Ok(());
                    }
                    for &condition in &slot.select_conditions {
                        if !self.target_condition(event, condition, budget)? {
                            return Ok(());
                        }
                    }
                    if !self.target_filter(
                        slot.target_filter
                            .map(|id| &self.rules.filters[id.0 as usize]),
                        event,
                        shooter,
                        target,
                        Some(Relation::Enemy),
                        budget,
                    )? || !self.target_filter(
                        ability
                            .target_filter
                            .map(|id| &self.rules.filters[id.0 as usize]),
                        event,
                        shooter,
                        target,
                        Some(Relation::Enemy),
                        budget,
                    )? {
                        return Ok(());
                    }
                    let response = self
                        .rules
                        .damage_response_bounded(
                            acquire_warhead,
                            self.rules.templates()[template.0 as usize].armor,
                            budget,
                        )
                        .ok_or(())?;
                    if !response.acquire {
                        return Ok(());
                    }
                    if best
                        .as_ref()
                        .is_none_or(|(d, s, _)| (distance, index) < (*d, *s))
                    {
                        best = Some((distance, index, target));
                    }
                    Ok(())
                },
            )?;
            if let Some((_, _, target)) = best {
                let firepower =
                    modifiers.factor_bounded(shooter, ModifierKind::WeaponDamage, budget)?;
                let hit = FireIntent {
                    source: shooter,
                    target,
                    effect,
                    firepower,
                };
                let base = ability.cooldown.unwrap() as u128;
                let cooldown = (base << 32)
                    .div_ceil(rate as u128)
                    .min(u128::from(u64::MAX));
                return Ok(Some((weapon_index, hit, cooldown as u64)));
            }
        }
        Ok(None)
    }
    pub(super) fn auto_weapons(&mut self, frame_derived: &mut usize, fused: &mut bool) {
        if self.weapons.active_count == 0 {
            return;
        }
        let start = self.weapons.cursor.map_or(0, |slot| slot as usize + 1);
        let mut remaining = PER_FRAME;
        let mut shots = Vec::new();
        let active = &self.weapons.active;
        for slot in active
            .iter_from(start)
            .chain(active.iter_from(0).take_while(|&slot| slot < start))
        {
            let slot = slot as u32;
            let shooter = SlotHandle {
                slot,
                generation: self.entities.generations[slot as usize],
            };
            if remaining == 0 {
                self.weapons.diagnostics.push(WeaponDiagnostic {
                    entity: None,
                    kind: WeaponDiagnosticKind::FrameBudget,
                });
                break;
            }
            let allowance = remaining.min(PER_SHOOTER);
            let mut work = allowance;
            let selected = self.select_weapon(shooter, &mut work);
            remaining -= allowance - work;
            self.weapons.cursor = Some(slot);
            match selected {
                Ok(Some((index, hit, cooldown))) => shots.push((slot, index, hit, cooldown)),
                Ok(None) => {}
                Err(()) => self.weapons.diagnostics.push(WeaponDiagnostic {
                    entity: self.registry.id(shooter),
                    kind: if remaining == 0 {
                        WeaponDiagnosticKind::FrameBudget
                    } else {
                        WeaponDiagnosticKind::ShooterBudget
                    },
                }),
            }
        }
        // Arbitrate in stable entity order after all decisions use the same snapshot.
        shots.sort_unstable_by_key(|shot| shot.0);
        for (slot, index, hit, cooldown) in shots {
            if *fused {
                break;
            }
            let shooter = SlotHandle {
                slot,
                generation: self.entities.generations[slot as usize],
            };
            if self.dispatch_fire(hit, frame_derived, fused) {
                self.timers.set(
                    TimerTarget::Entity(shooter),
                    TimerKind::AbilityCooldown(index as u32),
                    self.frame.saturating_add(cooldown),
                );
            }
        }
    }
    /// Commit one selected firing primitive after all shooters have selected.
    pub(super) fn dispatch_fire(
        &mut self,
        intent: FireIntent,
        frame_derived: &mut usize,
        fused: &mut bool,
    ) -> bool {
        match intent.effect {
            Effect::SpawnEntity(template) => {
                if self
                    .launch_projectile(intent.source, intent.target, template, intent.firepower)
                    .is_err()
                {
                    self.weapons.diagnostics.push(WeaponDiagnostic {
                        entity: self.registry.id(intent.source),
                        kind: WeaponDiagnosticKind::EntityCapacity,
                    });
                    return false;
                }
            }
            Effect::DealDamage(ActorSelector::Target, damage, warhead) => {
                if let Some(id) =
                    warhead.filter(|id| self.rules.warheads[id.0 as usize].cell_spread > 0)
                {
                    let center = self
                        .position_slot(intent.target)
                        .expect("selected live target");
                    let mut splash_budget = self.splash_work_remaining;
                    let result = self.splash_contacts(center, id, &mut splash_budget);
                    self.splash_work_remaining = splash_budget;
                    let contacts = match result {
                        Ok(contacts) => contacts,
                        Err(()) => {
                            self.weapons.diagnostics.push(WeaponDiagnostic {
                                entity: self.registry.id(intent.source),
                                kind: WeaponDiagnosticKind::SplashWorkLimit,
                            });
                            return false;
                        }
                    };
                    let contacts: Vec<_> = contacts
                        .into_iter()
                        .filter_map(|(target, factor)| {
                            let amount =
                                (i128::from(damage) * i128::from(factor) / (1_i128 << 32)) as i64;
                            (amount != 0 && self.entities.health.get(target.slot).is_some())
                                .then_some((target, amount))
                        })
                        .collect();
                    let kind = if contacts.len() > MAX_DERIVED_EVENTS {
                        Some(WeaponDiagnosticKind::EventLimit)
                    } else if contacts.len()
                        > MAX_FRAME_DERIVED_EVENTS.saturating_sub(*frame_derived)
                    {
                        *fused = true;
                        Some(WeaponDiagnosticKind::FrameEventLimit)
                    } else {
                        None
                    };
                    if let Some(kind) = kind {
                        self.weapons.diagnostics.push(WeaponDiagnostic {
                            entity: self.registry.id(intent.source),
                            kind,
                        });
                        return false;
                    }
                    if !contacts.is_empty() {
                        *frame_derived += contacts.len();
                        let token = self.damage.chains.len();
                        self.damage.chains.push(damage::ChainStatus {
                            derived: contacts.len(),
                            stopped: false,
                        });
                        for (target, damage) in contacts {
                            self.damage.pending.push(Hit {
                                source: Some(intent.source),
                                target,
                                damage,
                                firepower: Some(intent.firepower),
                                warhead,
                                depth: 0,
                                sequence_parent: None,
                                chain: Some(token),
                            });
                        }
                    }
                } else {
                    self.damage.pending.push(Hit {
                        source: Some(intent.source),
                        target: intent.target,
                        damage,
                        firepower: Some(intent.firepower),
                        warhead,
                        depth: 0,
                        sequence_parent: None,
                        chain: None,
                    });
                }
            }
            _ => unreachable!("unsupported firing effect rejected by initialization"),
        }
        true
    }
}
