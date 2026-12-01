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
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HouseId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AllianceId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SideId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct SlotHandle {
    pub slot: u32,
    pub generation: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ScopeTarget<E = EntityId> {
    Entity(E),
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
    tags: storage::ScopedTags,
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
pub enum Command<E = EntityId> {
    Spawn {
        template: TemplateId,
        house: HouseId,
        position: Position,
    },
    Despawn {
        entity: E,
    },
    AddCounter {
        target: ScopeTarget<E>,
        counter: CounterId,
        delta: i64,
    },
    SetAlliance {
        house: HouseId,
        alliance: u32,
    },
    Move {
        house: HouseId,
        entities: Vec<E>,
        target: CellCoord,
        append: bool,
    },
    Patrol {
        house: HouseId,
        entities: Vec<E>,
        points: Vec<CellCoord>,
        append: bool,
    },
}

/// A historical v1 recording reference for offline compatibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LegacyEntityRef {
    pub slot: u32,
    pub generation: u32,
}
pub type LegacyCommand = Command<LegacyEntityRef>;
pub type LegacyScopeTarget = ScopeTarget<LegacyEntityRef>;
type SlotCommand = Command<SlotHandle>;
type SlotTarget = ScopeTarget<SlotHandle>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepError {
    Halted,
    FrameOverflow,
    InvalidHouse(HouseId),
    InvalidEntity(EntityId),
    InvalidLegacyEntity(LegacyEntityRef),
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
mod identity;
pub use identity::EntityId;
mod movement;
pub use movement::{
    MovementDiagnostic, MovementDiagnosticKind, MovementStatus, MovementWork, PATHS_PER_FRAME,
};
mod path_queue;
mod resolve;
mod scopes;
mod search;
mod storage;
use storage::{EntityStore, House, track};

#[derive(Clone, Copy)]
struct Event {
    counter: Option<CounterId>,
    entity: Option<SlotHandle>,
    house: Option<HouseId>,
    alliance: Option<AllianceId>,
    depth: u8,
}

pub struct Sim {
    rules: Rules,
    rules_fingerprint: u64,
    frame: u64,
    halted: bool,
    entities: EntityStore,
    registry: identity::EntityRegistry,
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
            entities: EntityStore::new(tag_count, counter_count),
            registry: identity::EntityRegistry::default(),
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
    pub fn entities(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.slot_handles()
            .map(|handle| self.registry.id(handle).expect("registered live entity"))
    }
    pub fn is_alive(&self, id: EntityId) -> bool {
        self.registry.get(id).is_some_and(|e| self.is_alive_slot(e))
    }
    pub fn position(&self, id: EntityId) -> Option<Position> {
        self.position_slot(self.registry.get(id)?)
    }
    pub fn owner(&self, id: EntityId) -> Option<HouseId> {
        self.owner_slot(self.registry.get(id)?)
    }
    pub fn template(&self, id: EntityId) -> Option<TemplateId> {
        self.template_slot(self.registry.get(id)?)
    }
    pub fn facing(&self, id: EntityId) -> Option<u16> {
        self.facing_slot(self.registry.get(id)?)
    }
    pub fn has_tag(&self, target: ScopeTarget, tag: TagId) -> bool {
        self.resolve_target(target)
            .is_some_and(|t| self.has_tag_slot(t, tag))
    }
    pub fn counter(&self, target: ScopeTarget, id: CounterId) -> Option<i64> {
        self.counter_slot(self.resolve_target(target)?, id)
    }
    fn resolve_target(&self, target: ScopeTarget) -> Option<SlotTarget> {
        Some(match target {
            ScopeTarget::Entity(e) => SlotTarget::Entity(self.registry.get(e)?),
            ScopeTarget::House(h) => SlotTarget::House(h),
            ScopeTarget::Ally(a) => SlotTarget::Ally(a),
            ScopeTarget::Side(s) => SlotTarget::Side(s),
            ScopeTarget::Global => SlotTarget::Global,
        })
    }
    fn slot_handles(&self) -> impl Iterator<Item = SlotHandle> + '_ {
        self.entities
            .live
            .iter()
            .enumerate()
            .filter(|(_, live)| **live)
            .map(|(slot, _)| SlotHandle {
                slot: slot as u32,
                generation: self.entities.generations[slot],
            })
    }
    fn is_alive_slot(&self, entity: SlotHandle) -> bool {
        self.entities
            .live
            .get(entity.slot as usize)
            .copied()
            .unwrap_or(false)
            && self.entities.generations[entity.slot as usize] == entity.generation
    }
    fn position_slot(&self, entity: SlotHandle) -> Option<Position> {
        self.is_alive_slot(entity)
            .then(|| self.entities.positions[entity.slot as usize])
    }
    pub fn frame(&self) -> u64 {
        self.frame
    }
    fn owner_slot(&self, entity: SlotHandle) -> Option<HouseId> {
        self.is_alive_slot(entity)
            .then(|| self.entities.owners[entity.slot as usize])
    }
    fn template_slot(&self, entity: SlotHandle) -> Option<TemplateId> {
        self.is_alive_slot(entity)
            .then(|| self.entities.templates[entity.slot as usize])
    }
    fn facing_slot(&self, entity: SlotHandle) -> Option<u16> {
        self.is_alive_slot(entity)
            .then(|| self.movement.facing(entity))
    }
    fn has_tag_slot(&self, target: SlotTarget, tag: TagId) -> bool {
        let i = tag.0 as usize;
        match target {
            SlotTarget::Entity(e) => {
                self.is_alive_slot(e)
                    && self
                        .entities
                        .entity_tags
                        .get(i)
                        .and_then(Option::as_ref)
                        .is_some_and(|s| s.contains(e.slot as usize))
            }
            SlotTarget::House(h) => self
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
                .is_some_and(|group| group.tags.contains(tag.0 as usize)),
        }
    }
    fn counter_slot(&self, target: SlotTarget, id: CounterId) -> Option<i64> {
        let def = self.rules.counters().get(id.0 as usize)?;
        match (target, def.scope) {
            (SlotTarget::Entity(e), Scope::Entity) if self.is_alive_slot(e) => Some(
                self.entities.entity_counters[id.0 as usize]
                    .as_ref()
                    .and_then(|s| s.get(e.slot))
                    .copied()
                    .unwrap_or(def.initial),
            ),
            (SlotTarget::House(h), Scope::House) => self
                .houses
                .get(h.0 as usize)
                .map(|house| house.counters[self.house_counter_index[id.0 as usize].unwrap()]),
            (target @ SlotTarget::Ally(_), Scope::Ally)
            | (target @ SlotTarget::Global, Scope::Global) => {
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
        self.step_resolved(commands)
    }
    /// Apply archived v1 commands at their original per-command commit points.
    /// New player inputs use opaque IDs through [`Self::step`].
    pub fn step_legacy(&mut self, commands: &[LegacyCommand]) -> Result<u64, StepError> {
        self.step_resolved(commands)
    }
    fn step_resolved<E: resolve::EntityReference>(
        &mut self,
        commands: &[Command<E>],
    ) -> Result<u64, StepError> {
        if self.halted {
            return Err(StepError::Halted);
        }
        let result = self.step_inner(commands);
        if result.is_err() {
            self.halted = true;
        }
        result
    }
    fn step_inner<E: resolve::EntityReference>(
        &mut self,
        commands: &[Command<E>],
    ) -> Result<u64, StepError> {
        self.diagnostics.clear();
        self.movement.clear_diagnostics();
        self.roots.clear();
        self.frame = self.frame.checked_add(1).ok_or(StepError::FrameOverflow)?;
        for command in commands {
            let command = self.resolve_command(command)?;
            let root = match command {
                SlotCommand::Spawn {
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
                    if !self.registry.can_allocate() {
                        return Err(StepError::EntityCapacity);
                    }
                    let entity = self.entities.allocate(template, house, position)?;
                    self.registry.insert(entity).expect("capacity checked");
                    let slot = entity.slot;
                    if self.map.is_some() {
                        self.movement.spawn(entity, position);
                    }
                    let tag_count = self.rules.templates()[template.0 as usize].tags.len();
                    for index in 0..tag_count {
                        let tag = self.rules.templates()[template.0 as usize].tags[index];
                        self.set_entity_tag(slot, tag, true);
                    }
                    Some(Event {
                        counter: None,
                        entity: Some(entity),
                        house: Some(house),
                        alliance: None,
                        depth: 0,
                    })
                }
                SlotCommand::Despawn { entity } => {
                    debug_assert!(self.is_alive_slot(entity));
                    self.movement.despawn(entity);
                    self.registry.remove(entity);
                    self.entities.despawn(entity);
                    None
                }
                SlotCommand::AddCounter {
                    target,
                    counter,
                    delta,
                } => {
                    let (house, alliance) = match target {
                        SlotTarget::Entity(e) => {
                            debug_assert!(self.is_alive_slot(e));
                            (Some(self.entities.owners[e.slot as usize]), None)
                        }
                        SlotTarget::House(h) => {
                            if h.0 as usize >= self.houses.len() {
                                return Err(StepError::InvalidHouse(h));
                            }
                            (Some(h), None)
                        }
                        SlotTarget::Ally(id) => (None, Some(id)),
                        SlotTarget::Side(_) | SlotTarget::Global => (None, None),
                    };
                    if self.rules.counters().get(counter.0 as usize).is_none() {
                        return Err(StepError::InvalidCounter(counter));
                    }
                    if self.counter_slot(target, counter).is_none() {
                        return Err(StepError::CounterScopeMismatch(counter));
                    }
                    let entity = match target {
                        SlotTarget::Entity(e) => Some(e),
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
                SlotCommand::SetAlliance { house, alliance } => {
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
                SlotCommand::Move {
                    house,
                    ref entities,
                    target,
                    append,
                } => {
                    self.issue_movement(house, entities, &[target], append, false);
                    None
                }
                SlotCommand::Patrol {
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
    fn add_counter(&mut self, target: SlotTarget, id: CounterId, delta: i64) -> bool {
        let Some(value) = self.counter_candidate(target, id, delta) else {
            return false;
        };
        self.set_counter(target, id, value);
        true
    }
    fn counter_candidate(&self, target: SlotTarget, id: CounterId, delta: i64) -> Option<i64> {
        let def = &self.rules.counters()[id.0 as usize];
        let old = self.counter_slot(target, id).expect("valid counter target");
        let value = (old as i128 + delta as i128).clamp(def.min as i128, def.max as i128) as i64;
        (value != old).then_some(value)
    }
    fn set_entity_tag(&mut self, slot: u32, tag: TagId, present: bool) {
        self.entities.set_tag(slot, tag.0, present);
    }
    fn set_counter(&mut self, target: SlotTarget, id: CounterId, value: i64) {
        let nondefault = value != self.rules.counters()[id.0 as usize].initial;
        match target {
            SlotTarget::Entity(e) => {
                self.entities.set_counter(e.slot, id.0, value, nondefault);
            }
            SlotTarget::House(h) => {
                let house = &mut self.houses[h.0 as usize];
                house.counters[self.house_counter_index[id.0 as usize].unwrap()] = value;
                track(&mut house.components.counters, id.0, nondefault);
            }
            target => {
                if let SlotTarget::Ally(AllianceId(group)) = target {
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
