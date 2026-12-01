// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only
//! Bounded automatic weapon selection on a map-indexed spatial snapshot.
use super::{damage::Hit, events::Event, hash::Fnv, storage::DenseSparseSet, *};
use engine_map::CellBounds;
use engine_schema::{FilterDef, ModifierKind, Relation, TriggerMode};

const MAX_RANGE: i64 = 64i64 << 32;
const PER_SHOOTER: usize = 2048;
const PER_FRAME: usize = 65536;

#[derive(Clone, Copy)]
pub(super) struct FireIntent {
    pub(super) source: SlotHandle,
    pub(super) target: SlotHandle,
    pub(super) effect: Effect,
}

#[derive(Clone)]
pub(super) struct WeaponState {
    pub(super) next: Vec<u64>,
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
}

pub(super) struct Weapons {
    bounds: Option<CellBounds>,
    width: usize,
    height: usize,
    chunks: Vec<Vec<u32>>,
    active: Vec<u32>,
    cursor: Option<u32>,

    diagnostics: Vec<WeaponDiagnostic>,
}
impl Weapons {
    pub(super) fn new(map: Option<&StaticMap>, enabled: bool) -> Self {
        let bounds = enabled.then(|| map.and_then(StaticMap::bounds)).flatten();
        let width = bounds.map_or(0, |b| b.width().div_ceil(8));
        let height = bounds.map_or(0, |b| b.height().div_ceil(8));
        Self {
            bounds,
            width,
            height,
            chunks: vec![Vec::new(); width * height],
            active: Vec::new(),
            cursor: None,

            diagnostics: Vec::new(),
        }
    }
    pub(super) fn clear_diagnostics(&mut self) {
        self.diagnostics.clear();
    }
    fn chunk(&self, cell: CellCoord) -> Option<usize> {
        let bounds = self.bounds?;
        bounds.index(cell)?;
        let x = (i64::from(cell.x) - i64::from(bounds.min().x)) as usize / 8;
        let y = (i64::from(cell.y) - i64::from(bounds.min().y)) as usize / 8;
        Some(y * self.width + x)
    }
    pub(super) fn spawn(
        &mut self,
        entity: SlotHandle,
        pos: Position,
        count: usize,
        states: &mut DenseSparseSet<WeaponState>,
    ) {
        if let Some(index) = self.chunk(pos.cell_floor()) {
            let row = &mut self.chunks[index];
            let at = row.binary_search(&entity.slot).unwrap_err();
            row.insert(at, entity.slot);
        }
        if count > 0 {
            states.insert(
                entity.slot,
                WeaponState {
                    next: vec![0; count],
                },
            );
            let at = self.active.binary_search(&entity.slot).unwrap_err();
            self.active.insert(at, entity.slot);
        }
    }
    pub(super) fn despawn(&mut self, entity: SlotHandle, pos: Position) {
        if let Some(index) = self.chunk(pos.cell_floor()) {
            let row = &mut self.chunks[index];
            if let Ok(at) = row.binary_search(&entity.slot) {
                row.remove(at);
            }
        }

        if let Ok(at) = self.active.binary_search(&entity.slot) {
            self.active.remove(at);
        }
        if self.active.is_empty() {
            self.cursor = None;
        }
    }
    pub(super) fn moved(&mut self, entity: SlotHandle, old: Position, new: Position) {
        let before = self.chunk(old.cell_floor());
        let after = self.chunk(new.cell_floor());
        if before == after {
            return;
        }
        if let Some(i) = before {
            let row = &mut self.chunks[i];
            if let Ok(at) = row.binary_search(&entity.slot) {
                row.remove(at);
            }
        }
        if let Some(i) = after {
            let row = &mut self.chunks[i];
            let at = row.binary_search(&entity.slot).unwrap_err();
            row.insert(at, entity.slot);
        }
    }
    pub(super) fn hash(&self, h: &mut Fnv, states: &DenseSparseSet<WeaponState>) {
        h.u64(self.active.len() as u64);
        for &slot in &self.active {
            h.u32(slot);
            let state = states.get(slot).unwrap();
            h.u64(state.next.len() as u64);
            for &next in &state.next {
                h.u64(next);
            }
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

fn spend(budget: &mut usize) -> Result<(), ()> {
    if *budget == 0 {
        return Err(());
    }
    *budget -= 1;
    Ok(())
}

fn condition_supported(rules: &Rules, c: Condition) -> bool {
    conditions::supported(rules, c, &|op| match op {
        Condition::Always
        | Condition::EntityAlive(
            ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target,
        )
        | Condition::HasTag {
            actor: ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target,
            ..
        } => true,
        Condition::CompareCounter {
            actor: ActorSelector::Self_ | ActorSelector::Source | ActorSelector::Target,
            counter,
            ..
        } => rules
            .counters()
            .get(counter.0 as usize)
            .is_some_and(|c| c.scope == Scope::Entity),
        _ => false,
    })
}
fn filter_supported(rules: &Rules, id: engine_schema::FilterId) -> bool {
    rules.filters.get(id.0 as usize).is_some_and(|f| {
        !f.allow_relation.contains(&Relation::Neutral)
            && f.conditions.iter().all(|&c| condition_supported(rules, c))
    })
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
            slot.range.is_some_and(|r| (0..=MAX_RANGE).contains(&r))
                && slot
                    .acquire_warhead
                    .is_none_or(|id| rules.warheads.get(id.0 as usize).is_some())
                && slot
                    .select_conditions
                    .iter()
                    .all(|&c| condition_supported(rules, c))
                && slot
                    .target_filter
                    .is_none_or(|f| filter_supported(rules, f))
                && ability
                    .target_filter
                    .is_none_or(|f| filter_supported(rules, f))
                && ability.trigger_mode == Some(TriggerMode::Auto)
                && ability.cooldown.is_some_and(|v| v > 0)
                && match ability.effects.as_slice() {
                    [Effect::DealDamage(ActorSelector::Target, _, _)] => true,
                    [Effect::SpawnEntity(template)] => {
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
    fn weapon_condition(
        &self,
        event: Event,
        condition: Condition,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        if let Condition::Ref(id) = condition {
            conditions::evaluate_bounded(self, event, id, budget)
        } else {
            spend(budget)?;
            Ok(self.matches(event, condition))
        }
    }
    fn weapon_filter(
        &self,
        filter: Option<&FilterDef>,
        event: Event,
        shooter: SlotHandle,
        target: SlotHandle,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let relation = if shooter == target {
            Relation::Self_
        } else {
            let a = self.entities.owners[shooter.slot as usize];
            let b = self.entities.owners[target.slot as usize];
            if self.house_setup[a.0 as usize].alliance == self.house_setup[b.0 as usize].alliance {
                Relation::Ally
            } else {
                Relation::Enemy
            }
        };
        let Some(filter) = filter else {
            return Ok(true);
        };
        if filter.allow_relation.is_empty() {
            if relation != Relation::Enemy {
                return Ok(false);
            }
        } else {
            let mut found = false;
            for &allowed in &filter.allow_relation {
                spend(budget)?;
                if allowed == relation {
                    found = true;
                    break;
                }
            }
            if !found {
                return Ok(false);
            }
        }
        for &tag in &filter.require_tags {
            spend(budget)?;
            if !self.has_tag_slot(SlotTarget::Entity(target), tag) {
                return Ok(false);
            }
        }
        for &tag in &filter.forbid_tags {
            spend(budget)?;
            if self.has_tag_slot(SlotTarget::Entity(target), tag) {
                return Ok(false);
            }
        }
        for &condition in &filter.conditions {
            if !self.weapon_condition(event, condition, budget)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
    fn select_weapon(
        &self,
        shooter: SlotHandle,
        budget: &mut usize,
    ) -> Result<Option<(usize, FireIntent, u64)>, ()> {
        let entity =
            &self.rules.templates()[self.entities.templates[shooter.slot as usize].0 as usize];
        let state = self.entities.weapons.get(shooter.slot).unwrap();
        let rate = self
            .entities
            .modifiers
            .factor(shooter, ModifierKind::AttackSpeed);
        if rate == 0 {
            spend(budget)?;
            return Ok(None);
        }
        let origin = self.entities.positions[shooter.slot as usize];
        let bounds = self
            .weapons
            .bounds
            .expect("armed simulation has mapped bounds");
        for (weapon_index, id) in entity.weapon_slots.iter().enumerate() {
            if *budget == 0 {
                return Err(());
            }
            *budget -= 1;
            if state.next[weapon_index] > self.frame {
                continue;
            }
            let slot = &self.rules.weapon_slots[id.0 as usize];
            let ability = &self.rules.abilities[slot.ability.unwrap().0 as usize];
            let [effect] = ability.effects.as_slice() else {
                unreachable!()
            };
            let acquire_warhead = slot.acquire_warhead.or(match *effect {
                Effect::DealDamage(_, _, warhead) => warhead,
                _ => None,
            });
            let range = self.entities.modifiers.factor(shooter, ModifierKind::Range);
            let radius = ((i128::from(slot.range.unwrap()) * i128::from(range)) >> 32)
                .clamp(0, i128::from(MAX_RANGE)) as i64;
            let radius_cells = ((radius + ((1i64 << 32) - 1)) >> 32) as i32;
            let center = origin.cell_floor();
            let min = bounds.min();
            let left = (i64::from(center.x) - i64::from(radius_cells) - i64::from(min.x))
                .div_euclid(8)
                .max(0) as usize;
            let top = (i64::from(center.y) - i64::from(radius_cells) - i64::from(min.y))
                .div_euclid(8)
                .max(0) as usize;
            let right = ((i64::from(center.x) + i64::from(radius_cells) - i64::from(min.x))
                .div_euclid(8)
                .max(0) as usize)
                .min(self.weapons.width - 1);
            let bottom = ((i64::from(center.y) + i64::from(radius_cells) - i64::from(min.y))
                .div_euclid(8)
                .max(0) as usize)
                .min(self.weapons.height - 1);
            let mut best: Option<(i128, u32, FireIntent)> = None;
            for y in top..=bottom {
                for x in left..=right {
                    if *budget == 0 {
                        return Err(());
                    }
                    *budget -= 1;
                    for &index in &self.weapons.chunks[y * self.weapons.width + x] {
                        if *budget == 0 {
                            return Err(());
                        }
                        *budget -= 1;
                        let target = SlotHandle {
                            slot: index,
                            generation: self.entities.generations[index as usize],
                        };
                        let Some(template) = self.template_slot(target) else {
                            continue;
                        };
                        if self.entities.health.get(index).is_none() {
                            continue;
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
                            continue;
                        }
                        let pos = self.entities.positions[index as usize];
                        let dx = i128::from(pos.x.to_bits()) - i128::from(origin.x.to_bits());
                        let dy = i128::from(pos.y.to_bits()) - i128::from(origin.y.to_bits());
                        let distance = dx * dx + dy * dy;
                        if distance > i128::from(radius) * i128::from(radius) {
                            continue;
                        }
                        let event = Event {
                            bucket: None,
                            subject: SlotTarget::Entity(shooter),
                            source: Some(shooter),
                            target: Some(target),
                            depth: 0,
                        };
                        if slot.target_filter.is_none()
                            && ability.target_filter.is_none()
                            && self.house_setup
                                [self.entities.owners[shooter.slot as usize].0 as usize]
                                .alliance
                                == self.house_setup
                                    [self.entities.owners[target.slot as usize].0 as usize]
                                    .alliance
                        {
                            continue;
                        }
                        let mut conditions_match = true;
                        for &condition in &slot.select_conditions {
                            if !self.weapon_condition(event, condition, budget)? {
                                conditions_match = false;
                                break;
                            }
                        }
                        if !conditions_match
                            || !self.weapon_filter(
                                slot.target_filter
                                    .map(|id| &self.rules.filters[id.0 as usize]),
                                event,
                                shooter,
                                target,
                                budget,
                            )?
                            || !self.weapon_filter(
                                ability
                                    .target_filter
                                    .map(|id| &self.rules.filters[id.0 as usize]),
                                event,
                                shooter,
                                target,
                                budget,
                            )?
                        {
                            continue;
                        }
                        let hit = FireIntent {
                            source: shooter,
                            target,
                            effect: *effect,
                        };
                        if best
                            .as_ref()
                            .is_none_or(|(d, s, _)| (distance, index) < (*d, *s))
                        {
                            best = Some((distance, index, hit));
                        }
                    }
                }
            }
            if let Some((_, _, hit)) = best {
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
        let total = self.weapons.active.len();
        if total == 0 {
            return;
        }
        let start = self.weapons.cursor.map_or(0, |slot| {
            self.weapons.active.partition_point(|&s| s <= slot)
        }) % total;
        let mut remaining = PER_FRAME;
        let mut shots = Vec::new();
        for offset in 0..total {
            let slot = self.weapons.active[(start + offset) % total];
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
            if self.dispatch_fire(hit, frame_derived, fused) {
                self.entities.weapons.get_mut(slot).unwrap().next[index] =
                    self.frame.saturating_add(cooldown);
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
                    .launch_projectile(intent.source, intent.target, template)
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
                    let contacts: Vec<_> = self
                        .splash_contacts(center, id)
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
                                warhead,
                                depth: 0,
                                chain: Some(token),
                            });
                        }
                    }
                } else {
                    self.damage.pending.push(Hit {
                        source: Some(intent.source),
                        target: intent.target,
                        damage,
                        warhead,
                        depth: 0,
                        chain: None,
                    });
                }
            }
            _ => unreachable!("unsupported firing effect rejected by initialization"),
        }
        true
    }
}
