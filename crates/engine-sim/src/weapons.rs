// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
//! Bounded automatic weapon selection on a map-indexed spatial snapshot.
use super::spatial::spend;
use super::{
    events::{Event, EventRules},
    hash::Fnv,
    storage::BitSet,
    timers::{TimerKind, TimerTarget},
    *,
};
use engine_schema::{AbilityId, ModifierKind, Relation, TriggerMode};

const PER_SHOOTER: usize = 2048;
const PER_FRAME: usize = 65536;
#[derive(Clone, Copy)]
struct FireIntent {
    source: SlotHandle,
    target: SlotHandle,
    source_owner: HouseId,
    target_owner: HouseId,
    ability: AbilityId,
    firepower: i64,
    weapon_index: u32,
    cooldown: u64,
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
    EffectRejected(DiagnosticKind),
}

pub(super) struct Weapons {
    active: BitSet,
    active_count: usize,
    cursor: Option<u32>,
    diagnostics: Vec<WeaponDiagnostic>,
    shots: Vec<FireIntent>,
}
impl Weapons {
    pub(super) fn new() -> Self {
        Self {
            active: BitSet::default(),
            active_count: 0,
            cursor: None,
            diagnostics: Vec::new(),
            shots: Vec::new(),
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

pub(super) fn supported(
    rules: &Rules,
    event_rules: &EventRules,
    template: TemplateId,
    entity: &engine_schema::EntityDef,
    has_map: bool,
    validation: &mut effects::EventValidation,
) -> bool {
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
            slot.search_area
                .is_some_and(|area| area_effects::supported(rules, area))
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
                && ability.start_conditions.is_empty()
                && ability.cooldown.is_some_and(|v| v > 0)
                && events::ability_effects_supported(
                    rules,
                    event_rules,
                    template,
                    ability,
                    validation,
                )
                && ability.charge_time.is_none()
                && ability.cost_mode.is_none()
                && ability.cast_steps.is_empty()
                && ability.queue_manager.is_none()
                && ability.produce_entity.is_none()
                && ability.eject_effect.is_empty()
                && ability.data_links.is_empty()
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
    ) -> Result<Option<FireIntent>, ()> {
        let entity =
            &self.rules.templates()[self.entities.templates[shooter.slot as usize].0 as usize];
        let rate = self.combined_modifier_bounded(shooter, ModifierKind::AttackSpeed, budget)?;
        if rate == 0 {
            spend(budget)?;
            return Ok(None);
        }
        let range = self.combined_modifier_bounded(shooter, ModifierKind::Range, budget)?;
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
            let ability_id = slot.ability.unwrap();
            let ability = &self.rules.abilities[ability_id.0 as usize];
            let mut area = slot.search_area.unwrap();
            area.radius = ((i128::from(area.radius) * i128::from(range)) >> 32)
                .clamp(0, i128::from(area_effects::MAX_RADIUS)) as i64;
            let event = Event {
                bucket: None,
                subject: SlotTarget::Entity(shooter),
                source: Some(shooter),
                caster_house: self.owner_slot(shooter),
                target: None,
                depth: 0,
                sequence_parent: None,
            };
            let mut best = None;
            self.visit_area_matches(
                shooter,
                event,
                area,
                Some(Relation::Enemy),
                budget,
                |candidate, event, budget| {
                    let target = candidate.entity;
                    if area.target_filter.is_none()
                        && slot.target_filter.is_none()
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
                    if best.is_none_or(|previous| candidate < previous) {
                        best = Some(candidate);
                    }
                    Ok(())
                },
            )?;
            if let Some(candidate) = best {
                let target = candidate.entity;
                let firepower =
                    self.combined_modifier_bounded(shooter, ModifierKind::WeaponDamage, budget)?;
                let base = ability.cooldown.unwrap() as u128;
                let cooldown = (base << 32)
                    .div_ceil(rate as u128)
                    .min(u128::from(u64::MAX));
                return Ok(Some(FireIntent {
                    source: shooter,
                    target,
                    source_owner: self.entities.owners[shooter.slot as usize],
                    target_owner: self.entities.owners[target.slot as usize],
                    ability: ability_id,
                    firepower,
                    weapon_index: weapon_index as u32,
                    cooldown: cooldown as u64,
                }));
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
        let mut shots = std::mem::take(&mut self.weapons.shots);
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
                Ok(Some(shot)) => shots.push(shot),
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
        shots.sort_unstable_by_key(|shot| shot.source);
        for shot in shots.drain(..) {
            if *fused {
                break;
            }
            let (Some(source_pose), Some(target_pose)) = (
                self.spatial_pose_slot(shot.source),
                self.spatial_pose_slot(shot.target),
            ) else {
                continue;
            };
            if self.owner_slot(shot.source) != Some(shot.source_owner)
                || self.owner_slot(shot.target) != Some(shot.target_owner)
            {
                continue;
            }
            let event = Event {
                bucket: None,
                subject: SlotTarget::Entity(shot.source),
                source: Some(shot.source),
                caster_house: self.owner_slot(shot.source),
                target: Some(shot.target),
                depth: 0,
                sequence_parent: None,
            };
            // Capture before dispatch: a successful effect can destroy either
            // endpoint before the accepted shot is reported.
            let observation = self.presentation.as_ref().map(|_| {
                let source_template = self.entities.templates[shot.source.slot as usize];
                let weapon_slot = self.rules.templates()[source_template.0 as usize].weapon_slots
                    [shot.weapon_index as usize];
                PresentationEvent::WeaponFired {
                    source: self.registry.id(shot.source).expect("validated shooter"),
                    source_template,
                    weapon_slot,
                    weapon_index: shot.weapon_index,
                    ability: shot.ability,
                    source_pose,
                    facing: self
                        .facing_slot(shot.source)
                        .expect("validated shooter facing"),
                    target: Some((
                        self.registry.id(shot.target).expect("validated target"),
                        target_pose,
                    )),
                }
            });
            let accepted = self.dispatch_ability_effects(
                shot.ability,
                event,
                shot.firepower,
                frame_derived,
                fused,
            );
            if accepted && let Some(observation) = observation {
                self.record_presentation(observation);
            }
            if accepted && self.is_alive_slot(shot.source) {
                self.timers.set(
                    TimerTarget::Entity(shot.source),
                    TimerKind::AbilityCooldown(shot.weapon_index),
                    self.frame.saturating_add(shot.cooldown),
                );
            }
        }
        self.weapons.shots = shots;
    }

    pub(super) fn reject_weapon_effect(&mut self, source: SlotHandle, reason: DiagnosticKind) {
        let kind = match reason {
            DiagnosticKind::EntityCapacity => WeaponDiagnosticKind::EntityCapacity,
            DiagnosticKind::EventLimit => WeaponDiagnosticKind::EventLimit,
            DiagnosticKind::FrameEventLimit => WeaponDiagnosticKind::FrameEventLimit,
            DiagnosticKind::SplashWorkLimit => WeaponDiagnosticKind::SplashWorkLimit,
            reason => WeaponDiagnosticKind::EffectRejected(reason),
        };
        self.weapons.diagnostics.push(WeaponDiagnostic {
            entity: self.registry.id(source),
            kind,
        });
    }
}
