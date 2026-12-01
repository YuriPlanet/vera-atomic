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
    ActorSelector, Condition, CounterId, Effect, EventKind, RuleId, RuntimeUnsupported, Scope,
    TagId, TemplateId,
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
    /// Retained for source compatibility; limits are now reported via diagnostics.
    DepthLimit {
        rule: RuleId,
    },
    /// Retained for source compatibility; limits are now reported via diagnostics.
    EventLimit {
        rule: RuleId,
    },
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
    pub rule: RuleId,
    pub kind: DiagnosticKind,
}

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
        if !rules.unsupported_operations().is_empty() {
            return Err(InitError {
                unsupported_operations: rules.unsupported_operations().to_vec(),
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
                    scope: Scope::House,
                    tag,
                    ..
                } = condition
                {
                    house_tag_index[tag.0 as usize] = Some(0);
                }
                if let Condition::HasActorTag(ActorSelector::OwnerHouse, tag) = condition {
                    house_tag_index[tag.0 as usize] = Some(0);
                }
            }
            for effect in &rule.effects {
                if let Effect::SetTag {
                    scope: Scope::House,
                    tag,
                    ..
                } = effect
                {
                    house_tag_index[tag.0 as usize] = Some(0);
                }
                if let Effect::AddTag(ActorSelector::OwnerHouse, tag) = effect {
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
    fn target(&self, event: Event, scope: Scope) -> Option<ScopeTarget> {
        match scope {
            Scope::Entity => event
                .entity
                .filter(|e| self.is_alive(*e))
                .map(ScopeTarget::Entity),
            Scope::House => Some(ScopeTarget::House(event.house)),
            _ => None,
        }
    }
    fn actor_target(&self, event: Event, actor: ActorSelector) -> Option<ScopeTarget> {
        match actor {
            ActorSelector::Self_ => self.target(event, Scope::Entity),
            ActorSelector::OwnerHouse => self.target(event, Scope::House),
            _ => None,
        }
    }
    fn matches(&self, event: Event, condition: &Condition) -> bool {
        match *condition {
            Condition::HasTag {
                scope,
                tag,
                present,
            } => self
                .target(event, scope)
                .is_some_and(|t| self.has_tag(t, tag) == present),
            Condition::CounterAtLeast { counter, value } => self
                .target(event, self.rules.counters()[counter.0 as usize].scope)
                .and_then(|t| self.counter(t, counter))
                .is_some_and(|v| v >= value),
            Condition::Always => true,
            Condition::HasActorTag(actor, tag) => self
                .actor_target(event, actor)
                .is_some_and(|target| self.has_tag(target, tag)),
            Condition::CounterGte(actor, counter, value) => self
                .actor_target(event, actor)
                .and_then(|target| self.counter(target, counter))
                .is_some_and(|v| v >= value),
            _ => false,
        }
    }
    fn drain(&mut self, root: Event) {
        if root.entity.is_some_and(|entity| !self.is_alive(entity)) {
            return;
        }
        if match root.counter {
            None => self.spawn_rules.is_empty(),
            Some(id) => self.counter_rules[id.0 as usize].is_empty(),
        } {
            return;
        }
        let mut queue = std::mem::take(&mut self.chain);
        queue.clear();
        queue.push(root);
        let mut cursor = 0;
        let mut derived = 0usize;
        'chain: while cursor < queue.len() {
            let event = queue[cursor];
            cursor += 1;
            let count = match event.counter {
                None => self.spawn_rules.len(),
                Some(id) => self.counter_rules[id.0 as usize].len(),
            };
            for bucket_index in 0..count {
                let index = match event.counter {
                    None => self.spawn_rules[bucket_index],
                    Some(id) => self.counter_rules[id.0 as usize][bucket_index],
                };
                let rule = &self.rules.rules()[index];
                if (!rule.global
                    && event.entity.is_none_or(|entity| {
                        !rule
                            .templates
                            .contains(&self.templates[entity.slot as usize])
                    }))
                    || !rule.conditions.iter().all(|c| self.matches(event, c))
                {
                    continue;
                }
                let effect_count = rule.effects.len();
                let rule_id = RuleId(index as u32);
                for effect_index in 0..effect_count {
                    let effect = self.rules.rules()[index].effects[effect_index];
                    let effect = match effect {
                        Effect::AddTag(ActorSelector::Self_, tag) => Effect::SetTag {
                            scope: Scope::Entity,
                            tag,
                            present: true,
                        },
                        Effect::AddTag(ActorSelector::OwnerHouse, tag) => Effect::SetTag {
                            scope: Scope::House,
                            tag,
                            present: true,
                        },
                        Effect::AddActorCounter(_, counter, delta) => {
                            Effect::AddCounter { counter, delta }
                        }
                        other => other,
                    };
                    match effect {
                        Effect::SetTag {
                            scope,
                            tag,
                            present,
                        } => {
                            if let Some(target) = self.target(event, scope) {
                                match target {
                                    ScopeTarget::Entity(e) => {
                                        self.set_entity_tag(e.slot, tag, present);
                                    }
                                    ScopeTarget::House(h) => {
                                        let house = &mut self.houses[h.0 as usize];
                                        house.tags.set(
                                            self.house_tag_index[tag.0 as usize].unwrap(),
                                            present,
                                        );
                                        track(&mut house.components.tags, tag.0, present);
                                    }
                                }
                            }
                        }
                        Effect::AddCounter { counter, delta } => {
                            let scope = self.rules.counters()[counter.0 as usize].scope;
                            if let Some(target) = self.target(event, scope)
                                && let Some(value) = self.counter_candidate(target, counter, delta)
                            {
                                let kind = if event.depth >= MAX_EVENT_DEPTH {
                                    Some(DiagnosticKind::DepthLimit)
                                } else if derived >= MAX_DERIVED_EVENTS {
                                    Some(DiagnosticKind::EventLimit)
                                } else {
                                    None
                                };
                                if let Some(kind) = kind {
                                    self.diagnostics.push(Diagnostic {
                                        frame: self.frame,
                                        rule: rule_id,
                                        kind,
                                    });
                                    break 'chain;
                                }
                                self.set_counter(target, counter, value);
                                derived += 1;
                                queue.push(Event {
                                    counter: Some(counter),
                                    depth: event.depth + 1,
                                    ..event
                                });
                            }
                        }
                        _ => unreachable!("unsupported attached effect rejected by try_new"),
                    }
                }
            }
        }
        queue.clear();
        self.chain = queue;
    }
    /// FNV-1a over explicit little-endian fields in canonical slot/ID order.
    pub fn state_hash(&self) -> u64 {
        let mut h = Fnv(0xcbf29ce484222325);
        h.bytes(b"VERA-SIM-STATE\x02");
        h.u64(self.rules_fingerprint);
        h.u64(self.frame);
        h.u8(self.halted as u8);
        h.u64(self.generations.len() as u64);
        for (i, &generation) in self.generations.iter().enumerate() {
            h.u32(generation);
            h.u8(self.live[i] as u8);
            if self.live[i] {
                h.u32(self.owners[i].0);
                h.u32(self.templates[i].0);
                h.i64(self.positions[i].x.to_bits());
                h.i64(self.positions[i].y.to_bits());
                let components = &self.entity_components[i];
                h.u64(components.tags.len() as u64);
                for &id in &components.tags {
                    h.u32(id);
                }
                h.u64(components.counters.len() as u64);
                for &id in &components.counters {
                    h.u32(id);
                    h.i64(
                        *self.entity_counters[id as usize]
                            .as_ref()
                            .unwrap()
                            .get(i as u32)
                            .unwrap(),
                    );
                }
            }
        }
        h.u64(self.free.len() as u64);
        for &slot in &self.free {
            h.u32(slot);
        }
        h.u64(self.houses.len() as u64);
        for house in &self.houses {
            h.u64(house.components.tags.len() as u64);
            for &id in &house.components.tags {
                h.u32(id);
            }
            h.u64(house.components.counters.len() as u64);
            for &id in &house.components.counters {
                h.u32(id);
                h.i64(house.counters[self.house_counter_index[id as usize].unwrap()]);
            }
        }
        h.0
    }
}
struct Fnv(u64);
impl Fnv {
    fn bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x100000001b3);
        }
    }
    fn u8(&mut self, n: u8) {
        self.bytes(&[n]);
    }
    fn u32(&mut self, n: u32) {
        self.bytes(&n.to_le_bytes());
    }
    fn u64(&mut self, n: u64) {
        self.bytes(&n.to_le_bytes());
    }
    fn i64(&mut self, n: i64) {
        self.bytes(&n.to_le_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_schema::compile_ini;
    #[test]
    fn sparse_pages_allocate_only_when_touched_and_swap_removal_updates_indices() {
        let mut set = DenseSparseSet::default();
        set.insert(900_000, 7);
        set.insert(900_001, 8);
        assert_eq!(set.sparse.iter().filter(|p| p.is_some()).count(), 1);
        assert_eq!(set.get(2), None);
        set.remove(900_000);
        assert_eq!(set.get(900_001), Some(&8));
        set.remove(900_001);
        assert_eq!(set.get(900_001), None);
    }
    #[test]
    fn tag_pages_are_allocated_and_released_only_for_present_members() {
        let mut tags = PagedBitSet::default();
        tags.set(900_000, true);
        tags.set(900_001, true);
        assert_eq!(tags.0.iter().filter(|page| page.is_some()).count(), 1);
        tags.set(900_000, false);
        assert!(tags.contains(900_001));
        tags.set(900_001, false);
        assert!(tags.0.iter().all(Option::is_none));
    }

    #[test]
    fn storage_tracks_only_attached_and_nondefault_components() {
        let ini = "[Tag:T]\n[Counter:E]\nScope=Entity\nMin=0\nMax=10\nInitial=1\n[Counter:H]\nScope=House\nMin=0\nMax=10\nInitial=2\n[Entity:Drone]\nTags=T\n";
        let mut sim = Sim::new(compile_ini("test.ini", ini).unwrap().rules, 3);
        assert!(sim.houses.iter().all(|h| h.counters == [2]));
        assert_eq!(sim.house_counter_index, [None, Some(0)]);
        let position = Position {
            x: SimFixed::from_int(0),
            y: SimFixed::from_int(0),
        };
        sim.step(&[Command::Spawn {
            template: TemplateId(0),
            house: HouseId(0),
            position,
        }])
        .unwrap();
        let e = sim.entities().next().unwrap();
        let add = |delta| Command::AddCounter {
            target: ScopeTarget::Entity(e),
            counter: CounterId(0),
            delta,
        };
        sim.step(&[add(2)]).unwrap();
        assert_eq!(sim.entity_components[0].tags, [0]);
        assert_eq!(sim.entity_components[0].counters, [0]);
        sim.step(&[add(-2)]).unwrap();
        assert!(sim.entity_components[0].counters.is_empty());
        assert!(sim.entity_counters[0].as_ref().unwrap().get(0).is_none());
        sim.step(&[add(2), Command::Despawn { entity: e }]).unwrap();
        assert!(sim.entity_components[0].tags.is_empty());
        assert!(sim.entity_components[0].counters.is_empty());
        assert!(!sim.entity_tags[0].as_ref().unwrap().contains(0));
        assert!(sim.entity_counters[0].as_ref().unwrap().get(0).is_none());
    }

    #[test]
    fn twenty_thousand_entities_keep_sparse_memberships() {
        let ini = "[Tag:T]\n[Counter:E]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n[Entity:Empty]\nTags=\n[Entity:Tagged]\nTags=T\n";
        let mut sim = Sim::new(compile_ini("test.ini", ini).unwrap().rules, 1);
        let position = Position {
            x: SimFixed::from_int(0),
            y: SimFixed::from_int(0),
        };
        let commands: Vec<_> = (0..20_000)
            .map(|i| Command::Spawn {
                template: TemplateId(u32::from(i % 1000 == 0)),
                house: HouseId(0),
                position,
            })
            .collect();
        sim.step(&commands).unwrap();
        let entities: Vec<_> = sim.entities().collect();
        let changes: Vec<_> = entities
            .iter()
            .step_by(1000)
            .map(|&entity| Command::AddCounter {
                target: ScopeTarget::Entity(entity),
                counter: CounterId(0),
                delta: 1,
            })
            .collect();
        sim.step(&changes).unwrap();
        assert_eq!(
            sim.entity_components
                .iter()
                .map(|c| c.tags.len())
                .sum::<usize>(),
            20
        );
        assert_eq!(
            sim.entity_components
                .iter()
                .map(|c| c.counters.len())
                .sum::<usize>(),
            20
        );
        assert_eq!(sim.entity_counters[0].as_ref().unwrap().values.len(), 20);
        let before = sim.state_hash();
        assert_eq!(before, sim.state_hash());
        let removals: Vec<_> = entities
            .iter()
            .step_by(1000)
            .map(|&entity| Command::Despawn { entity })
            .collect();
        sim.step(&removals).unwrap();
        assert!(sim.entity_counters[0].as_ref().unwrap().values.is_empty());
        assert!(
            sim.entity_components
                .iter()
                .all(|c| c.tags.is_empty() && c.counters.is_empty())
        );
    }
}
