// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
//! Bounded automatic weapon selection on a map-indexed spatial snapshot.
mod ground;
mod targeting;
#[cfg(test)]
mod tests;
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ForceTarget {
    Entity(SlotHandle),
    Cell(CellCoord),
    HostileEntity(SlotHandle),
}
#[derive(Clone, Copy)]
struct FireIntent {
    source: SlotHandle,
    target: ForceTarget,
    source_owner: HouseId,
    target_owner: Option<HouseId>,
    ability: AbilityId,
    firepower: i64,
    weapon_index: u32,
    cooldown: u64,
}

struct WeaponSelection {
    shot: Option<FireIntent>,
    threat: Option<SlotHandle>,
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
    InvalidTarget,
    InvalidShooter,
    NotOwner,
}

pub(super) struct Weapons {
    // Derived once from immutable rules; it is not simulation state.
    ground_possible: Vec<bool>,
    active: BitSet,
    active_count: usize,
    cursor: Option<u32>,
    diagnostics: Vec<WeaponDiagnostic>,
    shots: Vec<FireIntent>,
    observations: Vec<(SlotHandle, Option<SlotHandle>)>,
    expired_orders: Vec<SlotHandle>,
}
impl Weapons {
    pub(super) fn new(rules: &Rules) -> Self {
        let mut graph = ground::GroundGraph::default();
        let mut ground_possible = vec![true; rules.abilities.len()];
        let mut examined = vec![false; rules.abilities.len()];
        for slot in &rules.weapon_slots {
            let Some(id) = slot.ability else {
                continue;
            };
            let index = id.0 as usize;
            let Some(ability) = rules.abilities.get(index) else {
                continue;
            };
            if examined[index] {
                continue;
            }
            examined[index] = true;
            ground_possible[index] = graph.possible(rules, &ability.effects);
        }
        Self {
            ground_possible,
            active: BitSet::default(),
            active_count: 0,
            cursor: None,
            diagnostics: Vec::new(),
            shots: Vec::new(),
            observations: Vec::new(),
            expired_orders: Vec::new(),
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
    fn hostile_attack_pair(&self, shooter: SlotHandle, target: SlotHandle) -> bool {
        let (Some(source), Some(target)) = (self.owner_slot(shooter), self.owner_slot(target))
        else {
            return false;
        };
        self.house_setup[source.0 as usize].alliance != self.house_setup[target.0 as usize].alliance
    }

    /// Validity independent of range, cooldown and bounded authored weapon checks.
    pub(crate) fn ordered_attack_target_valid(
        &self,
        shooter: SlotHandle,
        target: ForceTarget,
    ) -> bool {
        if self.spatial_pose_slot(shooter).is_none() {
            return false;
        }
        match target {
            ForceTarget::Entity(target) => self.spatial_pose_slot(target).is_some(),
            ForceTarget::HostileEntity(target) => {
                self.spatial_pose_slot(target).is_some()
                    && self.hostile_attack_pair(shooter, target)
            }
            ForceTarget::Cell(cell) => self.ground_pose_at_cell(cell).is_some(),
        }
    }

    pub(super) fn issue_attack_order(
        &mut self,
        house: HouseId,
        shooters: &[SlotHandle],
        target: EntityId,
    ) {
        if house.0 as usize >= self.house_setup.len()
            || shooters.is_empty()
            || shooters.len() > MAX_ENTITIES
        {
            self.weapons.diagnostics.push(WeaponDiagnostic {
                entity: None,
                kind: WeaponDiagnosticKind::InvalidShooter,
            });
            return;
        }
        for &shooter in shooters {
            let kind = if self.owner_slot(shooter).is_none()
                || self.spatial_pose_slot(shooter).is_none()
            {
                Some(WeaponDiagnosticKind::InvalidShooter)
            } else if self.owner_slot(shooter) != Some(house) {
                Some(WeaponDiagnosticKind::NotOwner)
            } else {
                None
            };
            if let Some(kind) = kind {
                self.weapons.diagnostics.push(WeaponDiagnostic {
                    entity: self.registry.id(shooter),
                    kind,
                });
                return;
            }
        }
        let Some(target) = self
            .registry
            .get(target)
            .filter(|&target| self.spatial_pose_slot(target).is_some())
        else {
            self.weapons.diagnostics.push(WeaponDiagnostic {
                entity: None,
                kind: WeaponDiagnosticKind::InvalidTarget,
            });
            return;
        };
        if !self.hostile_attack_pair(shooters[0], target) {
            self.weapons.diagnostics.push(WeaponDiagnostic {
                entity: None,
                kind: WeaponDiagnosticKind::InvalidTarget,
            });
            return;
        }
        for &shooter in shooters {
            if self.weapons.active.contains(shooter.slot as usize) {
                self.entities
                    .force_attack
                    .insert(shooter.slot, ForceTarget::HostileEntity(target));
                self.force_movement_start(shooter);
            }
        }
    }
    pub(crate) fn force_attack_target(&self, shooter: SlotHandle) -> Option<ForceTarget> {
        self.is_alive_slot(shooter)
            .then(|| self.entities.force_attack.get(shooter.slot).copied())
            .flatten()
    }
    /// Clears only the weapon order; movement and its reservations are untouched.
    pub(super) fn clear_force_attack(&mut self, shooter: SlotHandle) {
        if self.entities.force_attack.remove(shooter.slot).is_some() {
            self.force_movement_end(shooter);
        }
    }

    pub(super) fn issue_force_attack(
        &mut self,
        house: HouseId,
        shooters: &[SlotHandle],
        target: AbilityTarget,
    ) {
        if house.0 as usize >= self.house_setup.len()
            || shooters.is_empty()
            || shooters.len() > MAX_ENTITIES
        {
            self.weapons.diagnostics.push(WeaponDiagnostic {
                entity: None,
                kind: WeaponDiagnosticKind::InvalidShooter,
            });
            return;
        }
        for &shooter in shooters {
            let kind = if self.owner_slot(shooter).is_none()
                || self.spatial_pose_slot(shooter).is_none()
                || !self.weapons.active.contains(shooter.slot as usize)
            {
                Some(WeaponDiagnosticKind::InvalidShooter)
            } else if self.owner_slot(shooter) != Some(house) {
                Some(WeaponDiagnosticKind::NotOwner)
            } else {
                None
            };
            if let Some(kind) = kind {
                self.weapons.diagnostics.push(WeaponDiagnostic {
                    entity: self.registry.id(shooter),
                    kind,
                });
                return;
            }
        }
        let target = match target {
            AbilityTarget::Entity(id) => self
                .registry
                .get(id)
                .filter(|&target| self.spatial_pose_slot(target).is_some())
                .map(ForceTarget::Entity),
            AbilityTarget::Cell(cell) => self
                .map
                .as_ref()
                .and_then(|map| map.cell(cell))
                .map(|_| ForceTarget::Cell(cell)),
        };
        let Some(target) = target else {
            self.weapons.diagnostics.push(WeaponDiagnostic {
                entity: None,
                kind: WeaponDiagnosticKind::InvalidTarget,
            });
            return;
        };
        for &shooter in shooters {
            self.entities.force_attack.insert(shooter.slot, target);
            self.force_movement_start(shooter);
        }
    }

    pub(super) fn hash_force_attacks(&self, h: &mut Fnv) {
        let order_count = self.entities.force_attack.slots.len();
        h.u64(order_count as u64);
        if order_count == 0 {
            return;
        }
        for slot in self.weapons.active.iter_from(0) {
            let Some(target) = self.entities.force_attack.get(slot as u32) else {
                continue;
            };
            h.u32(slot as u32);
            match target {
                ForceTarget::Entity(target) => {
                    h.u8(0);
                    h.u32(target.slot);
                    h.u32(target.generation);
                }
                ForceTarget::Cell(cell) => {
                    h.u8(1);
                    h.u32(cell.x as u32);
                    h.u32(cell.y as u32);
                }
                ForceTarget::HostileEntity(target) => {
                    h.u8(2);
                    h.u32(target.slot);
                    h.u32(target.generation);
                }
            }
        }
    }
    pub fn weapon_diagnostics(&self) -> &[WeaponDiagnostic] {
        &self.weapons.diagnostics
    }
    fn select_weapon<const TRACE: bool>(
        &self,
        shooter: SlotHandle,
        budget: &mut usize,
    ) -> Result<WeaponSelection, ()> {
        let entity =
            &self.rules.templates()[self.entities.templates[shooter.slot as usize].0 as usize];
        let rate = self.combined_modifier_bounded(shooter, ModifierKind::AttackSpeed, budget)?;
        let combat_move = self.combat_move_enabled(shooter);
        if rate == 0 && !combat_move {
            spend(budget)?;
            if TRACE {
                self.trace_weapon(
                    self.registry.id(shooter),
                    None,
                    None,
                    TraceWeaponOutcome::Disabled,
                );
            }
            return Ok(WeaponSelection {
                shot: None,
                threat: None,
            });
        }
        let range = self.combined_modifier_bounded(shooter, ModifierKind::Range, budget)?;
        let mut threat = None;
        let mut has_ready = false;
        let mut condition_failure = None;
        for (weapon_index, id) in entity.weapon_slots.iter().enumerate() {
            if *budget == 0 {
                return Err(());
            }
            *budget -= 1;
            let cooling = self
                .timers
                .due(
                    TimerTarget::Entity(shooter),
                    TimerKind::AbilityCooldown(weapon_index as u32),
                )
                .is_some_and(|due| due > self.frame);
            let ready = rate != 0 && !cooling;
            if TRACE {
                has_ready |= ready;
            }
            if !ready && (!combat_move || threat.is_some()) {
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
                target_cell: None,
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
                            if TRACE && ready && condition_failure.is_none() {
                                condition_failure = Some((ability_id, condition, target));
                            }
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
                if combat_move && threat.is_none() {
                    threat = Some(target);
                }
                if !ready {
                    continue;
                }
                let firepower =
                    self.combined_modifier_bounded(shooter, ModifierKind::WeaponDamage, budget)?;
                let base = ability.cooldown.unwrap() as u128;
                let cooldown = (base << 32)
                    .div_ceil(rate as u128)
                    .min(u128::from(u64::MAX));
                return Ok(WeaponSelection {
                    shot: Some(FireIntent {
                        source: shooter,
                        target: ForceTarget::Entity(target),
                        source_owner: self.entities.owners[shooter.slot as usize],
                        target_owner: self.owner_slot(target),
                        ability: ability_id,
                        firepower,
                        weapon_index: weapon_index as u32,
                        cooldown: cooldown as u64,
                    }),
                    threat,
                });
            }
        }
        if TRACE {
            let (ability, target, outcome) =
                if let Some((ability, condition, target)) = condition_failure {
                    (
                        Some(ability),
                        self.registry.id(target),
                        TraceWeaponOutcome::SelectCondition(condition),
                    )
                } else {
                    let outcome = if rate == 0 {
                        TraceWeaponOutcome::Disabled
                    } else if !has_ready {
                        TraceWeaponOutcome::Cooling
                    } else {
                        TraceWeaponOutcome::NoTarget
                    };
                    let ability = entity
                        .weapon_slots
                        .first()
                        .filter(|_| entity.weapon_slots.len() == 1)
                        .and_then(|id| self.rules.weapon_slots[id.0 as usize].ability);
                    (ability, None, outcome)
                };
            self.trace_weapon(self.registry.id(shooter), target, ability, outcome);
        }
        Ok(WeaponSelection { shot: None, threat })
    }
    pub(super) fn auto_weapons<const TRACE: bool>(
        &mut self,
        frame_derived: &mut usize,
        fused: &mut bool,
    ) {
        if self.weapons.active_count == 0 {
            return;
        }
        let start = self.weapons.cursor.map_or(0, |slot| slot as usize + 1);
        let mut remaining = PER_FRAME;
        let mut shots = std::mem::take(&mut self.weapons.shots);
        let mut observations = std::mem::take(&mut self.weapons.observations);
        let mut expired_orders = std::mem::take(&mut self.weapons.expired_orders);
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
            let forced = self.entities.force_attack.get(shooter.slot).copied();
            let selected = match forced {
                Some(target) if !self.ordered_attack_target_valid(shooter, target) => {
                    expired_orders.push(shooter);
                    if TRACE {
                        self.trace_weapon(
                            self.registry.id(shooter),
                            None,
                            None,
                            TraceWeaponOutcome::NoTarget,
                        );
                    }
                    Ok(WeaponSelection {
                        shot: None,
                        threat: None,
                    })
                }
                Some(target) => self
                    .select_forced_weapon::<TRACE>(shooter, target, &mut work, &mut shots)
                    .map(|shot| WeaponSelection { shot, threat: None }),
                None => self.select_weapon::<TRACE>(shooter, &mut work),
            };
            remaining -= allowance - work;
            self.weapons.cursor = Some(slot);
            match selected {
                Ok(selection) => {
                    if forced.is_none() && self.combat_move_enabled(shooter) {
                        observations.push((shooter, selection.threat));
                    }
                    if let Some(shot) = selection.shot {
                        shots.push(shot);
                    }
                }
                Err(()) => {
                    // Ground intents already appended are a fully checked
                    // priority prefix; only this and later slots are unknown.
                    self.weapons.diagnostics.push(WeaponDiagnostic {
                        entity: self.registry.id(shooter),
                        kind: if remaining == 0 {
                            WeaponDiagnosticKind::FrameBudget
                        } else {
                            WeaponDiagnosticKind::ShooterBudget
                        },
                    });
                }
            }
        }
        for (shooter, target) in observations.drain(..) {
            self.combat_move_observe(shooter, target);
        }
        self.weapons.observations = observations;
        for shooter in expired_orders.drain(..) {
            self.clear_force_attack(shooter);
        }
        self.weapons.expired_orders = expired_orders;
        // Arbitrate in stable entity order after all decisions use the same snapshot.
        shots.sort_unstable_by_key(|shot| (shot.source, shot.weapon_index));
        let mut finished_shooter = None;
        for shot in shots.drain(..) {
            if *fused {
                if TRACE {
                    if finished_shooter != Some(shot.source) {
                        self.trace_shot(shot, TraceWeaponOutcome::FrameFused);
                        finished_shooter = Some(shot.source);
                    }
                    continue;
                }
                break;
            }
            if finished_shooter == Some(shot.source) {
                continue;
            }
            let Some(source_pose) = self.spatial_pose_slot(shot.source) else {
                if TRACE {
                    self.trace_shot(shot, TraceWeaponOutcome::SourceChanged);
                }
                continue;
            };
            if self.owner_slot(shot.source) != Some(shot.source_owner) {
                if TRACE {
                    self.trace_shot(shot, TraceWeaponOutcome::SourceChanged);
                }
                continue;
            }
            let (target, aim) = match shot.target {
                ForceTarget::Entity(target) | ForceTarget::HostileEntity(target) => {
                    let Some(pose) = self.spatial_pose_slot(target) else {
                        if TRACE {
                            self.trace_shot(shot, TraceWeaponOutcome::TargetChanged);
                        }
                        continue;
                    };
                    if self.owner_slot(target) != shot.target_owner
                        || (matches!(shot.target, ForceTarget::HostileEntity(_))
                            && !self.hostile_attack_pair(shot.source, target))
                    {
                        if TRACE {
                            self.trace_shot(shot, TraceWeaponOutcome::TargetChanged);
                        }
                        continue;
                    }
                    (Some(target), pose)
                }
                ForceTarget::Cell(cell) => {
                    let Some(pose) = self.ground_pose_at_cell(cell) else {
                        if TRACE {
                            self.trace_shot(shot, TraceWeaponOutcome::TargetChanged);
                        }
                        continue;
                    };
                    (None, pose)
                }
            };
            let event = Event {
                bucket: None,
                subject: SlotTarget::Entity(shot.source),
                source: Some(shot.source),
                caster_house: self.owner_slot(shot.source),
                target,
                target_cell: None,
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
                    target: target
                        .map(|target| self.registry.id(target).expect("validated target")),
                    aim,
                }
            });
            let (source_id, target_id) = if TRACE {
                (
                    self.registry.id(shot.source),
                    target.and_then(|target| self.registry.id(target)),
                )
            } else {
                (None, None)
            };
            let accepted = match shot.target {
                ForceTarget::Entity(_) | ForceTarget::HostileEntity(_) => Ok(self
                    .dispatch_ability_effects::<TRACE>(
                        shot.ability,
                        event,
                        shot.firepower,
                        frame_derived,
                        fused,
                    )),
                ForceTarget::Cell(cell) => self.dispatch_ground_weapon_result::<TRACE>(
                    shot.source,
                    cell,
                    shot.ability,
                    shot.firepower,
                    frame_derived,
                    fused,
                ),
            };
            let accepted = match accepted {
                Ok(true) => {
                    finished_shooter = Some(shot.source);
                    true
                }
                Ok(false) => false,
                Err(()) => {
                    finished_shooter = Some(shot.source);
                    false
                }
            };
            if TRACE {
                if *fused {
                    finished_shooter = Some(shot.source);
                }
                self.trace_weapon(
                    source_id,
                    target_id,
                    Some(shot.ability),
                    if accepted {
                        TraceWeaponOutcome::Fired
                    } else {
                        TraceWeaponOutcome::Rejected
                    },
                );
            }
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

    fn trace_shot(&self, shot: FireIntent, outcome: TraceWeaponOutcome) {
        let target = match shot.target {
            ForceTarget::Entity(target) | ForceTarget::HostileEntity(target) => {
                self.registry.id(target)
            }
            ForceTarget::Cell(_) => None,
        };
        self.trace_weapon(
            self.registry.id(shot.source),
            target,
            Some(shot.ability),
            outcome,
        );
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
