//! Deterministic, single-writer fixed-step simulation.
//!
//! A step applies commands in order, then processes their root events in order.
//! Invalid inputs are fail-stop: a step may have committed changes
//! before returning an error, and no subsequent step is accepted. Discard or
//! restore the simulation after an error.

#![forbid(unsafe_code)]

use engine_math::SimFixed;
pub use engine_schema::Rules;
use engine_schema::{
    ActorSelector, Component, Condition, CounterComparison, CounterId, Effect, EventId, EventKind,
    Scope, TagId, TemplateId,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HouseId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EntityHandle {
    pub slot: u32,
    pub generation: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeTarget {
    Entity(EntityHandle),
    House(HouseId),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub x: SimFixed,
    pub y: SimFixed,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Spawn {
        template: TemplateId,
        house: HouseId,
        position: Position,
    },
    Despawn {
        entity: EntityHandle,
    },
    AddCounter {
        target: ScopeTarget,
        counter: CounterId,
        delta: i64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepError {
    Halted,
    FrameOverflow,
    InvalidHouse(HouseId),
    InvalidEntity(EntityHandle),
    InvalidTemplate(TemplateId),
    InvalidCounter(CounterId),
    CounterScopeMismatch(CounterId),
    EntityCapacity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeUnsupported {
    Event(EventId),
    Counter(CounterId),
    Entity(TemplateId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InitError {
    pub unsupported_operations: Vec<RuntimeUnsupported>,
}

pub const MAX_EVENT_DEPTH: u8 = 16;
pub const MAX_DERIVED_EVENTS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticKind {
    DepthLimit,
    EventLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub frame: u64,
    pub rule: EventId,
    pub kind: DiagnosticKind,
}

mod events;
mod hash;
mod storage;
use storage::{Components, DenseSparseSet, House, PagedBitSet, track};

#[derive(Clone, Copy)]
struct Event {
    counter: Option<CounterId>,
    entity: Option<EntityHandle>,
    house: HouseId,
    depth: u8,
}

pub struct Sim {
    rules: Rules,
    rules_fingerprint: u64,
    frame: u64,
    halted: bool,
    generations: Vec<u32>,
    live: Vec<bool>,
    positions: Vec<Position>,
    owners: Vec<HouseId>,
    templates: Vec<TemplateId>,
    free: Vec<u32>,
    entity_tags: Vec<Option<PagedBitSet>>,
    entity_counters: Vec<Option<DenseSparseSet<i64>>>,
    entity_components: Vec<Components>,
    houses: Vec<House>,
    house_tag_index: Vec<Option<usize>>,
    house_counter_index: Vec<Option<usize>>,
    roots: Vec<Event>,
    chain: Vec<Event>,
    diagnostics: Vec<Diagnostic>,
    spawn_rules: Vec<usize>,
    counter_rules: Vec<Vec<usize>>,
}

impl Sim {
    pub fn new(rules: Rules, house_count: u32) -> Self {
        Self::try_new(rules, house_count).expect("simulation rules contain unsupported operations")
    }
    /// Rejects attached operations that this simulation cannot execute.
    pub fn try_new(rules: Rules, house_count: u32) -> Result<Self, InitError> {
        let unsupported_operations = events::compute_unsupported(&rules);
        if !unsupported_operations.is_empty() {
            return Err(InitError {
                unsupported_operations,
            });
        }
        let tag_count = rules.tag_count();
        let counter_count = rules.counters().len();
        let mut spawn_rules = Vec::new();
        let mut counter_rules = vec![Vec::new(); counter_count];
        for (i, rule) in rules.rules().iter().enumerate() {
            match &rule.event {
                EventKind::Spawn => spawn_rules.push(i),
                EventKind::CounterChanged(id) => counter_rules[id.0 as usize].push(i),
                _ => {} // Static, unattached operations are permitted but cannot fire.
            }
        }
        let mut house_tag_index = vec![None; tag_count];
        for rule in rules.rules() {
            for condition in &rule.conditions {
                if let Condition::HasTag {
                    actor: ActorSelector::OwnerHouse,
                    tag,
                    ..
                } = condition
                {
                    house_tag_index[tag.0 as usize] = Some(0);
                }
            }
            for effect in &rule.effects {
                if let Effect::SetTag {
                    actor: ActorSelector::OwnerHouse,
                    tag,
                    ..
                } = effect
                {
                    house_tag_index[tag.0 as usize] = Some(0);
                }
            }
        }
        for (next, index) in house_tag_index.iter_mut().flatten().enumerate() {
            *index = next;
        }
        let mut house_counter_index = vec![None; counter_count];
        let mut initials = Vec::new();
        for (id, def) in rules.counters().iter().enumerate() {
            if def.scope == Scope::House {
                house_counter_index[id] = Some(initials.len());
                initials.push(def.initial);
            }
        }
        let houses = (0..house_count)
            .map(|_| House {
                counters: initials.clone(),
                ..House::default()
            })
            .collect();
        let rules_fingerprint = rules.fingerprint();
        Ok(Self {
            rules,
            rules_fingerprint,
            frame: 0,
            halted: false,
            generations: Vec::new(),
            live: Vec::new(),
            positions: Vec::new(),
            owners: Vec::new(),
            templates: Vec::new(),
            free: Vec::new(),
            entity_tags: (0..tag_count).map(|_| None).collect(),
            entity_counters: (0..counter_count).map(|_| None).collect(),
            entity_components: Vec::new(),
            houses,
            house_tag_index,
            house_counter_index,
            roots: Vec::new(),
            chain: Vec::new(),
            diagnostics: Vec::new(),
            spawn_rules,
            counter_rules,
        })
    }
    pub fn entities(&self) -> impl Iterator<Item = EntityHandle> + '_ {
        self.live
            .iter()
            .enumerate()
            .filter(|(_, live)| **live)
            .map(|(slot, _)| EntityHandle {
                slot: slot as u32,
                generation: self.generations[slot],
            })
    }
    pub fn is_alive(&self, entity: EntityHandle) -> bool {
        self.live
            .get(entity.slot as usize)
            .copied()
            .unwrap_or(false)
            && self.generations[entity.slot as usize] == entity.generation
    }
    pub fn position(&self, entity: EntityHandle) -> Option<Position> {
        self.is_alive(entity)
            .then(|| self.positions[entity.slot as usize])
    }
    pub fn has_tag(&self, target: ScopeTarget, tag: TagId) -> bool {
        let i = tag.0 as usize;
        match target {
            ScopeTarget::Entity(e) => {
                self.is_alive(e)
                    && self
                        .entity_tags
                        .get(i)
                        .and_then(Option::as_ref)
                        .is_some_and(|s| s.contains(e.slot as usize))
            }
            ScopeTarget::House(h) => self
                .house_tag_index
                .get(i)
                .copied()
                .flatten()
                .and_then(|index| {
                    self.houses
                        .get(h.0 as usize)
                        .map(|house| house.tags.contains(index))
                })
                .unwrap_or(false),
        }
    }
    pub fn counter(&self, target: ScopeTarget, id: CounterId) -> Option<i64> {
        let def = self.rules.counters().get(id.0 as usize)?;
        match (target, def.scope) {
            (ScopeTarget::Entity(e), Scope::Entity) if self.is_alive(e) => Some(
                self.entity_counters[id.0 as usize]
                    .as_ref()
                    .and_then(|s| s.get(e.slot))
                    .copied()
                    .unwrap_or(def.initial),
            ),
            (ScopeTarget::House(h), Scope::House) => self
                .houses
                .get(h.0 as usize)
                .map(|house| house.counters[self.house_counter_index[id.0 as usize].unwrap()]),
            _ => None,
        }
    }
    /// Diagnostics from the most recent attempted frame, in deterministic order.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }
    /// Advances one frame. The first successful step returns frame 1.
    pub fn step(&mut self, commands: &[Command]) -> Result<u64, StepError> {
        if self.halted {
            return Err(StepError::Halted);
        }
        let result = self.step_inner(commands);
        if result.is_err() {
            self.halted = true;
        }
        result
    }
    fn step_inner(&mut self, commands: &[Command]) -> Result<u64, StepError> {
        self.diagnostics.clear();
        self.roots.clear();
        self.frame = self.frame.checked_add(1).ok_or(StepError::FrameOverflow)?;
        for command in commands {
            let root = match *command {
                Command::Spawn {
                    template,
                    house,
                    position,
                } => {
                    if house.0 as usize >= self.houses.len() {
                        return Err(StepError::InvalidHouse(house));
                    }
                    if self.rules.templates().get(template.0 as usize).is_none() {
                        return Err(StepError::InvalidTemplate(template));
                    }
                    let slot = if let Some(slot) = self.free.pop() {
                        slot
                    } else {
                        let slot = u32::try_from(self.live.len())
                            .map_err(|_| StepError::EntityCapacity)?;
                        if slot == u32::MAX {
                            return Err(StepError::EntityCapacity);
                        }
                        self.live.push(false);
                        self.generations.push(0);
                        self.positions.push(position);
                        self.owners.push(house);
                        self.templates.push(template);
                        self.entity_components.push(Components::default());
                        slot
                    };
                    let i = slot as usize;
                    self.live[i] = true;
                    self.positions[i] = position;
                    self.owners[i] = house;
                    self.templates[i] = template;
                    let tag_count = self.rules.templates()[template.0 as usize].tags.len();
                    for index in 0..tag_count {
                        let tag = self.rules.templates()[template.0 as usize].tags[index];
                        self.set_entity_tag(slot, tag, true);
                    }
                    Some(Event {
                        counter: None,
                        entity: Some(EntityHandle {
                            slot,
                            generation: self.generations[i],
                        }),
                        house,
                        depth: 0,
                    })
                }
                Command::Despawn { entity } => {
                    if !self.is_alive(entity) {
                        return Err(StepError::InvalidEntity(entity));
                    }
                    let i = entity.slot as usize;
                    self.live[i] = false;
                    for tag in self.entity_components[i].tags.drain(..) {
                        self.entity_tags[tag as usize]
                            .as_mut()
                            .unwrap()
                            .set(i, false);
                    }
                    for counter in self.entity_components[i].counters.drain(..) {
                        self.entity_counters[counter as usize]
                            .as_mut()
                            .unwrap()
                            .remove(entity.slot);
                    }
                    if let Some(next) = self.generations[i].checked_add(1) {
                        self.generations[i] = next;
                        self.free.push(entity.slot);
                    }
                    None
                }
                Command::AddCounter {
                    target,
                    counter,
                    delta,
                } => {
                    let house = match target {
                        ScopeTarget::Entity(e) => {
                            if !self.is_alive(e) {
                                return Err(StepError::InvalidEntity(e));
                            }
                            self.owners[e.slot as usize]
                        }
                        ScopeTarget::House(h) => {
                            if h.0 as usize >= self.houses.len() {
                                return Err(StepError::InvalidHouse(h));
                            }
                            h
                        }
                    };
                    if self.rules.counters().get(counter.0 as usize).is_none() {
                        return Err(StepError::InvalidCounter(counter));
                    }
                    if self.counter(target, counter).is_none() {
                        return Err(StepError::CounterScopeMismatch(counter));
                    }
                    let entity = match target {
                        ScopeTarget::Entity(e) => Some(e),
                        ScopeTarget::House(_) => None,
                    };
                    self.add_counter(target, counter, delta).then_some(Event {
                        counter: Some(counter),
                        entity,
                        house,
                        depth: 0,
                    })
                }
            };
            if let Some(root) = root {
                self.roots.push(root);
            }
        }
        let mut roots = std::mem::take(&mut self.roots);
        for root in roots.drain(..) {
            self.drain(root);
        }
        self.roots = roots;
        Ok(self.frame)
    }
    fn add_counter(&mut self, target: ScopeTarget, id: CounterId, delta: i64) -> bool {
        let Some(value) = self.counter_candidate(target, id, delta) else {
            return false;
        };
        self.set_counter(target, id, value);
        true
    }
    fn counter_candidate(&self, target: ScopeTarget, id: CounterId, delta: i64) -> Option<i64> {
        let def = &self.rules.counters()[id.0 as usize];
        let old = self.counter(target, id).expect("valid counter target");
        let value = (old as i128 + delta as i128).clamp(def.min as i128, def.max as i128) as i64;
        (value != old).then_some(value)
    }
    fn set_entity_tag(&mut self, slot: u32, tag: TagId, present: bool) {
        if present {
            self.entity_tags[tag.0 as usize]
                .get_or_insert_with(Default::default)
                .set(slot as usize, true);
        } else if let Some(set) = &mut self.entity_tags[tag.0 as usize] {
            set.set(slot as usize, false);
        }
        track(
            &mut self.entity_components[slot as usize].tags,
            tag.0,
            present,
        );
    }
    fn set_counter(&mut self, target: ScopeTarget, id: CounterId, value: i64) {
        let nondefault = value != self.rules.counters()[id.0 as usize].initial;
        match target {
            ScopeTarget::Entity(e) => {
                if nondefault {
                    self.entity_counters[id.0 as usize]
                        .get_or_insert_with(Default::default)
                        .insert(e.slot, value);
                } else if let Some(set) = &mut self.entity_counters[id.0 as usize] {
                    set.remove(e.slot);
                }
                track(
                    &mut self.entity_components[e.slot as usize].counters,
                    id.0,
                    nondefault,
                );
            }
            ScopeTarget::House(h) => {
                let house = &mut self.houses[h.0 as usize];
                house.counters[self.house_counter_index[id.0 as usize].unwrap()] = value;
                track(&mut house.components.counters, id.0, nondefault);
            }
        }
    }
}

#[cfg(test)]
mod tests;
