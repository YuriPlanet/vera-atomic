//! Deterministic, single-writer fixed-step simulation.
//!
//! A step applies commands in order, then processes their root events in order.
//! Invalid inputs are fail-stop: a step may have committed changes
//! before returning an error, and no subsequent step is accepted. Discard or
//! restore the simulation after an error.

#![forbid(unsafe_code)]

use engine_map::{CellCoord, StaticMap};
use engine_math::SimFixed;
pub use engine_schema::Rules;
use engine_schema::{
    ActorSelector, Component, Condition, CounterComparison, CounterId, Effect, EventId, EventKind,
    Scope, TagId, TemplateId,
};
use std::collections::BTreeSet;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HouseId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AllianceId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SideId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EntityHandle {
    pub slot: u32,
    pub generation: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ScopeTarget {
    Entity(EntityHandle),
    House(HouseId),
    Ally(AllianceId),
    Side(SideId),
    Global,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HouseSetup {
    pub side: u32,
    pub alliance: u32,
}
#[derive(Default)]
struct Group {
    tags: BTreeSet<TagId>,
    counters: Vec<(CounterId, i64)>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub x: SimFixed,
    pub y: SimFixed,
}
impl Position {
    /// Convert fixed-point coordinates to a cell, rounding toward negative infinity.
    pub fn cell_floor(self) -> CellCoord {
        CellCoord {
            x: (self.x.to_bits() >> 32) as i32,
            y: (self.y.to_bits() >> 32) as i32,
        }
    }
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
    SetAlliance {
        house: HouseId,
        alliance: u32,
    },
    Move {
        house: HouseId,
        entities: Vec<EntityHandle>,
        target: CellCoord,
        append: bool,
    },
    Patrol {
        house: HouseId,
        entities: Vec<EntityHandle>,
        points: Vec<CellCoord>,
        append: bool,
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
    InvalidPosition,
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
    pub player_limit_exceeded: bool,
}

pub const MAX_PLAYERS: u32 = 32;
pub const MAX_ENTITIES: usize = 20_000;
pub const MAX_WAYPOINTS: usize = 8;
pub const MAX_EVENT_DEPTH: u8 = 16;
pub const MAX_DERIVED_EVENTS: usize = 256;
pub const MAX_FRAME_DERIVED_EVENTS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticKind {
    DepthLimit,
    EventLimit,
    FrameEventLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub frame: u64,
    pub rule: EventId,
    pub kind: DiagnosticKind,
}

mod events;
mod hash;
mod movement;
pub use movement::{
    MovementDiagnostic, MovementDiagnosticKind, MovementStatus, MovementWork, PATHS_PER_FRAME,
};
mod path_queue;
mod scopes;
mod search;
mod storage;
use storage::{Components, DenseSparseSet, House, PagedBitSet, track};

#[derive(Clone, Copy)]
struct Event {
    counter: Option<CounterId>,
    entity: Option<EntityHandle>,
    house: Option<HouseId>,
    alliance: Option<AllianceId>,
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
    house_setup: Vec<HouseSetup>,
    alliances: Vec<(u32, Group)>,
    sides: Vec<(u32, Group)>,
    global: Group,
    map: Option<Arc<StaticMap>>,
    map_fingerprint: Option<u64>,
    movement: movement::Movement,
    house_tag_index: Vec<Option<usize>>,
    house_counter_index: Vec<Option<usize>>,
    roots: Vec<Event>,
    chain: Vec<Event>,
    diagnostics: Vec<Diagnostic>,
    spawn_rules: Vec<usize>,
    counter_rules: Vec<Vec<usize>>,
    template_rules: Vec<Vec<(Option<u32>, Vec<usize>)>>,
    event_writes: Vec<events::PendingWrite>,
}

impl Sim {
    pub fn new(rules: Rules, house_count: u32) -> Self {
        Self::try_new(rules, house_count).expect("simulation rules contain unsupported operations")
    }
    /// Rejects attached operations that this simulation cannot execute.
    pub fn try_new(rules: Rules, house_count: u32) -> Result<Self, InitError> {
        if house_count > MAX_PLAYERS {
            return Err(InitError {
                unsupported_operations: Vec::new(),
                player_limit_exceeded: true,
            });
        }
        let setups = (0..house_count)
            .map(|alliance| HouseSetup { side: 0, alliance })
            .collect();
        Self::try_new_inner(rules, setups, None)
    }
    pub fn try_new_on_map(
        rules: Rules,
        houses: Vec<HouseSetup>,
        map: Arc<StaticMap>,
    ) -> Result<Self, InitError> {
        if houses.len() > MAX_PLAYERS as usize {
            return Err(InitError {
                unsupported_operations: Vec::new(),
                player_limit_exceeded: true,
            });
        }
        Self::try_new_inner(rules, houses, Some(map))
    }
    fn try_new_inner(
        rules: Rules,
        setups: Vec<HouseSetup>,
        map: Option<Arc<StaticMap>>,
    ) -> Result<Self, InitError> {
        let house_count = setups.len() as u32;
        let unsupported_operations = events::compute_unsupported(&rules, map.is_some());
        if !unsupported_operations.is_empty() {
            return Err(InitError {
                unsupported_operations,
                player_limit_exceeded: false,
            });
        }
        let tag_count = rules.tag_count();
        let counter_count = rules.counters().len();
        let mut spawn_rules = Vec::new();
        let mut counter_rules = vec![Vec::new(); counter_count];
        let mut template_rules: Vec<Vec<(Option<u32>, Vec<usize>)>> =
            vec![Vec::new(); rules.templates().len()];
        for (i, rule) in rules.rules().iter().enumerate() {
            let counter = match rule.event {
                EventKind::Spawn => None,
                EventKind::CounterChanged(id) => Some(id.0),
                _ => continue,
            };
            if rule.global {
                match counter {
                    None => spawn_rules.push(i),
                    Some(id) => counter_rules[id as usize].push(i),
                }
            } else {
                for template in &rule.templates {
                    let buckets = &mut template_rules[template.0 as usize];
                    let position = buckets
                        .binary_search_by_key(&counter, |(event, _)| *event)
                        .unwrap_or_else(|position| {
                            buckets.insert(position, (counter, Vec::new()));
                            position
                        });
                    let entries = &mut buckets[position].1;
                    if entries.last() != Some(&i) {
                        entries.push(i);
                    }
                }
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
        let map_fingerprint = map.as_ref().map(|map| map.fingerprint());
        let movement = movement::Movement::new(map.as_deref());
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
            alliances: scopes::new_groups(setups.iter().map(|h| h.alliance)),
            sides: scopes::new_groups(setups.iter().map(|h| h.side)),
            house_setup: setups,
            global: Group::default(),
            map,
            map_fingerprint,
            movement,
            house_tag_index,
            house_counter_index,
            roots: Vec::new(),
            chain: Vec::new(),
            diagnostics: Vec::new(),
            spawn_rules,
            counter_rules,
            template_rules,
            event_writes: Vec::new(),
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
    pub fn frame(&self) -> u64 {
        self.frame
    }
    pub fn owner(&self, entity: EntityHandle) -> Option<HouseId> {
        self.is_alive(entity)
            .then(|| self.owners[entity.slot as usize])
    }
    pub fn template(&self, entity: EntityHandle) -> Option<TemplateId> {
        self.is_alive(entity)
            .then(|| self.templates[entity.slot as usize])
    }
    pub fn facing(&self, entity: EntityHandle) -> Option<u16> {
        self.is_alive(entity).then(|| self.movement.facing(entity))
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
            target => self
                .group(target)
                .is_some_and(|group| group.tags.contains(&tag)),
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
            (target @ ScopeTarget::Ally(_), Scope::Ally)
            | (target @ ScopeTarget::Global, Scope::Global) => {
                Some(self.group(target).map_or(def.initial, |group| {
                    group
                        .counters
                        .binary_search_by_key(&id, |entry| entry.0)
                        .ok()
                        .map_or(def.initial, |i| group.counters[i].1)
                }))
            }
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
        self.movement.clear_diagnostics();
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
                    if !self.movement.can_spawn(self.map.as_deref(), position) {
                        return Err(StepError::InvalidPosition);
                    }
                    let slot = if let Some(slot) = self.free.pop() {
                        slot
                    } else {
                        let slot = u32::try_from(self.live.len())
                            .map_err(|_| StepError::EntityCapacity)?;
                        if self.live.len() >= MAX_ENTITIES {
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
                    if self.map.is_some() {
                        self.movement.spawn(
                            EntityHandle {
                                slot,
                                generation: self.generations[i],
                            },
                            position,
                        );
                    }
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
                        house: Some(house),
                        alliance: None,
                        depth: 0,
                    })
                }
                Command::Despawn { entity } => {
                    if !self.is_alive(entity) {
                        return Err(StepError::InvalidEntity(entity));
                    }
                    let i = entity.slot as usize;
                    self.movement.despawn(entity);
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
                    let (house, alliance) = match target {
                        ScopeTarget::Entity(e) => {
                            if !self.is_alive(e) {
                                return Err(StepError::InvalidEntity(e));
                            }
                            (Some(self.owners[e.slot as usize]), None)
                        }
                        ScopeTarget::House(h) => {
                            if h.0 as usize >= self.houses.len() {
                                return Err(StepError::InvalidHouse(h));
                            }
                            (Some(h), None)
                        }
                        ScopeTarget::Ally(id) => (None, Some(id)),
                        ScopeTarget::Side(_) | ScopeTarget::Global => (None, None),
                    };
                    if self.rules.counters().get(counter.0 as usize).is_none() {
                        return Err(StepError::InvalidCounter(counter));
                    }
                    if self.counter(target, counter).is_none() {
                        return Err(StepError::CounterScopeMismatch(counter));
                    }
                    let entity = match target {
                        ScopeTarget::Entity(e) => Some(e),
                        _ => None,
                    };
                    self.add_counter(target, counter, delta).then_some(Event {
                        counter: Some(counter),
                        entity,
                        house,
                        alliance,
                        depth: 0,
                    })
                }
                Command::SetAlliance { house, alliance } => {
                    let Some(setup) = self.house_setup.get_mut(house.0 as usize) else {
                        return Err(StepError::InvalidHouse(house));
                    };
                    let old_alliance = setup.alliance;
                    setup.alliance = alliance;
                    scopes::ensure_group(&mut self.alliances, alliance);
                    if old_alliance != alliance
                        && !self.house_setup.iter().any(|h| h.alliance == old_alliance)
                    {
                        scopes::remove_empty_group(&mut self.alliances, old_alliance);
                    }
                    None
                }
                Command::Move {
                    house,
                    ref entities,
                    target,
                    append,
                } => {
                    self.issue_movement(house, entities, &[target], append, false);
                    None
                }
                Command::Patrol {
                    house,
                    ref entities,
                    ref points,
                    append,
                } => {
                    self.issue_movement(house, entities, points, append, true);
                    None
                }
            };
            if let Some(root) = root {
                self.roots.push(root);
            }
        }
        let mut roots = std::mem::take(&mut self.roots);
        let mut frame_derived = 0;
        let mut frame_fused = false;
        for root in roots.drain(..) {
            if !frame_fused {
                self.drain(root, &mut frame_derived, &mut frame_fused);
            }
        }
        self.roots = roots;
        self.advance_movement();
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
            target => {
                if let ScopeTarget::Ally(AllianceId(group)) = target {
                    scopes::ensure_group(&mut self.alliances, group);
                }
                let group = self.group_mut(target).expect("valid group");
                match (
                    group.counters.binary_search_by_key(&id, |entry| entry.0),
                    nondefault,
                ) {
                    (Ok(i), true) => group.counters[i].1 = value,
                    (Err(i), true) => group.counters.insert(i, (id, value)),
                    (Ok(i), false) => {
                        group.counters.remove(i);
                    }
                    (Err(_), false) => {}
                }
                self.prune_unreferenced_group(target);
            }
        }
    }
}

#[cfg(test)]
mod tests;
