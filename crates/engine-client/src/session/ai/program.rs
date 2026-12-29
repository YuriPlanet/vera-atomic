// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Typed, source-independent team programs. Definitions are shared by all commanders.
use super::*;
use std::sync::Arc;

pub(super) mod behavior;
mod control;
mod execute;
mod loss;
mod recruit;
mod select;
mod target;
mod transport;

#[derive(Clone, Debug, Default)]
pub(super) struct Library {
    pub teams: Vec<Team>,
    pub tactics: Vec<Tactic>,
    pub products: BTreeMap<TagId, Vec<AbilityId>>,
    pub targets: Vec<Vec<TagId>>,
    pub actions: Vec<Vec<AbilityId>>,
}

#[derive(Clone, Debug)]
pub(super) struct Policy {
    pub library: Arc<Library>,
    pub candidates: Vec<usize>,
    pub interval: u64,
    pub initial_delay: u64,
    pub retry: u64,
    pub timeout: u64,
    pub empty_timeout: u64,
    pub fallback: Option<LossResponse>,
    pub control: Option<ControlPolicy>,
    pub limit: usize,
    pub defense_limit: usize,
    pub defense_min: usize,
    pub auto_produce: bool,
    pub earliest: u32,
    pub success: i32,
    pub failure: i32,
    pub history: i32,
    pub neutral: Option<TagId>,
    pub reach: u32,
    pub spacing: behavior::Spacing,
    pub threat: Option<ThreatGrid>,
    pub attack_stock: Option<(TagId, engine_schema::CounterId)>,
    pub interactions: Vec<AbilityId>,
    pub scout: Option<TagId>,
    pub remember: Option<TagId>,
    pub starts: Vec<CellCoord>,
}

#[derive(Clone, Debug)]
pub(super) struct ThreatGrid {
    pub width: i32,
    pub edge: u32,
    pub corner: u32,
    pub values: Vec<u32>,
}

#[derive(Clone, Debug)]
pub(super) struct LossResponse {
    pub providers: usize,
    pub structures: TagId,
    pub sell: AbilityId,
    pub wait: u64,
    pub target: TagId,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Fate {
    #[default]
    Choose,
    Join,
    Process,
    Garrison,
    Hunt,
    Hold,
}

#[derive(Clone, Debug)]
pub(super) struct ControlPolicy {
    pub units: TagId,
    pub funds: engine_schema::CounterId,
    pub supply: engine_schema::CounterId,
    pub demand: engine_schema::CounterId,
    pub low_funds: i64,
    pub low_health: u32,
    pub weights: [[u32; 5]; 4],
    pub process: (AbilityId, TagId),
    pub garrison: (AbilityId, TagId),
    pub hunt: TagId,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Cohesion {
    pub group: usize,
    pub weight: u32,
    pub divisor: u32,
}

#[derive(Clone, Debug)]
pub(super) struct Team {
    pub level: u16,
    pub country: Option<String>,
    pub engage: bool,
    pub ignore_diversions: bool,
    pub regroup: behavior::Reaction,
    pub focus: bool,
    pub cohesion: Option<Cohesion>,
    pub on_control: Fate,
    pub name: String,
    pub members: Arc<[(TagId, u16)]>,
    pub steps: Arc<[Step]>,
    pub priority: i32,
    pub max: usize,
    pub recruiter: bool,
    pub transferable: bool,
    pub reinforce: bool,
    pub defense: bool,
    pub return_transport: bool,
    pub avoidance: Option<std::num::NonZeroU32>,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Distance {
    LeastThreat,
    MostThreat,
    Near,
    Far,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Target {
    Tag(TagId),
    Set(usize),
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Step {
    Attack(Target, Distance),
    Approach(Target, Distance, bool, u32, bool),
    Guard(u64),
    Jump(usize),
    Hold,
    Deploy(usize),
    Scatter,
    Load(AbilityId),
    AwaitCargo,
    Unload(AbilityId, bool),
    Success,
    Enter(AbilityId, TagId),
    Support(AbilityId, Option<Target>),
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Comparison {
    Less,
    AtMost,
    Equal,
    AtLeast,
    Greater,
    Different,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Gate {
    Always,
    Own(TagId, Comparison, u32),
    Hostile(TagId, Comparison, u32),
    Neutral(TagId, Comparison, u32),
    Opponent,
    Charged(AbilityId, u32),
}

#[derive(Clone, Debug)]
pub(super) struct Tactic {
    pub primary: usize,
    pub secondary: Option<usize>,
    pub faction: Option<String>,
    pub country: Option<String>,
    pub level: u16,
    pub difficulties: u8,
    pub gate: Gate,
    pub priority: i32,
    pub weight: u32,
    pub min: u32,
    pub max: u32,
}

#[derive(Default)]
struct Record {
    weight_twice: i64,
    attempts: u32,
    successes: u32,
}

struct Mission {
    team: usize,
    origin: Option<usize>,
    slots: Vec<(TagId, Option<EntityId>)>,
    orders: Vec<(usize, OperationId)>,
    joined: Vec<(EntityId, EntityId, u64)>,
    formation: behavior::Formation,
    started: bool,
    protected: bool,
    success: bool,
    pc: usize,
    progress: u64,
    dispatched: Option<u64>,
    target: Option<EntityId>,
    destination: Option<CellCoord>,
    denied_search: std::collections::BTreeSet<CellCoord>,
    last_health: Option<i64>,
    cast: Option<(EntityId, CastId)>,
    aim: Option<(AbilityId, EntityId)>,
    done: bool,
}

impl Mission {
    fn new(team: usize, origin: Option<usize>, def: &Team, frame: u64) -> Self {
        Self {
            team,
            origin,
            slots: def
                .members
                .iter()
                .flat_map(|&(tag, count)| std::iter::repeat_n((tag, None), count as usize))
                .collect(),
            orders: Vec::new(),
            joined: Vec::new(),
            formation: Default::default(),
            started: false,
            protected: false,
            success: false,
            pc: 0,
            progress: frame,
            dispatched: None,
            target: None,
            destination: None,
            denied_search: Default::default(),
            last_health: None,
            cast: None,
            aim: None,
            done: false,
        }
    }

    fn members(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.slots
            .iter()
            .filter_map(|&(_, id)| id)
            .chain(self.joined.iter().map(|v| v.0))
    }
    fn advance(&mut self, frame: u64) {
        self.pc += 1;
        self.dispatched = None;
        self.target = None;
        self.destination = None;
        self.denied_search.clear();
        self.last_health = None;
        self.cast = None;
        self.aim = None;
        self.progress = frame;
    }
}

#[derive(Default)]
pub(super) struct Director {
    #[cfg(test)]
    pub(super) departures: Vec<(bool, &'static str)>,
    loss: loss::LossMonitor,
    control: control::Assignments,
    records: Vec<Record>,
    active: Vec<Mission>,
    next: u64,
    scout: Option<EntityId>,
    scout_next: u64,
    scout_index: usize,
    cursor: usize,
    pending: Option<(usize, Option<usize>)>,
    pool: Vec<Candidate>,
}

impl Director {
    #[cfg(test)]
    pub(super) fn history(&self, index: usize) -> (u32, u32) {
        let record = &self.records[index];
        ((record.weight_twice / 2) as u32, record.attempts)
    }
    pub(super) fn snapshot<'a>(
        &'a self,
        house: HouseId,
        p: &'a Policy,
    ) -> impl Iterator<Item = SquadStatus<'a>> + 'a {
        self.active.iter().map(move |m| SquadStatus {
            house,
            squad: &p.library.teams[m.team].name,
            primary: m.origin.is_some(),
            target: m.target.or(m.aim.map(|(_, id)| id)),
            destination: m.destination,
            started: m.started,
            last_progress: m.progress,
            dispatched: m.dispatched,
            #[cfg(test)]
            roster: m.members().collect(),
            step: m.pc,
            members: m.members().count(),
            pending: m.orders.len(),
            success: m.success,
        })
    }
    pub(super) fn claims(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.active
            .iter()
            .flat_map(Mission::members)
            .chain(self.control.claims())
    }

    pub(super) fn committed(&mut self, operation: Option<OperationId>, rejected: bool) {
        self.control.committed(operation, rejected);
        let Some((index, slot)) = self.pending.take() else {
            return;
        };
        let mission = &mut self.active[index];
        if rejected {
            // Keep the retry deadline. Immediate resubmission of a denied
            // command would starve the other tasks sharing this commander.
            // Rejection is an authorized receipt, not terrain knowledge.
            // Keep this one failed approach out of the current search.
            if mission.target.is_none()
                && let Some(dest) = mission.destination
            {
                mission.denied_search.insert(dest);
            }
            mission.aim = None;
            mission.cast = None;
            return;
        }
        mission.denied_search.clear();
        if let Some(operation) = operation {
            match (slot, operation) {
                (
                    Some(slot),
                    OperationId::EntityProduction { .. } | OperationId::HouseProduction { .. },
                ) => mission.orders.push((slot, operation)),
                (
                    None,
                    OperationId::Cast {
                        caster: AbilityCaster::Entity(caster),
                        cast,
                    },
                ) => mission.cast = Some((caster, cast)),
                _ => {}
            }
        }
    }

    pub(super) fn plan(&mut self, p: &Policy, c: &Context<'_>, w: &mut Work) -> Option<Command> {
        if let Some(response) = &p.fallback
            && self.loss.active(response, p, c, w)
        {
            for m in &mut self.active {
                m.done = true;
            }
            self.retire(p, c);
            return self.loss.plan(response, p, c, w);
        }
        self.retire(p, c);
        if let Some(policy) = &p.control {
            self.control.refresh(&mut self.active, policy, p, c, w);
        } else {
            self.control.clear();
        }
        if c.frame >= self.next.max(p.initial_delay) {
            self.choose(p, c, w);
        }
        self.recruit(p, c, w);
        if let Some(policy) = &p.control
            && let Some(cmd) = self.control.plan(policy, p, c, w)
        {
            return Some(cmd);
        }
        let n = self.active.len();
        for offset in 0..n {
            if !w.spend() {
                return None;
            }
            let i = (self.cursor + offset) % n;
            let m = &mut self.active[i];
            let def = &p.library.teams[m.team];
            if !m.started || def.reinforce && !m.protected {
                if m.slots.iter().any(|s| s.1.is_none()) {
                    if m.formation.recalled {
                        let ids = m
                            .members()
                            .filter(|&id| c.sim.position(id).is_some() && !c.sim.exit_tethered(id))
                            .collect::<Vec<_>>();
                        if let Some(behavior::Response::Reassemble(Some(cmd))) =
                            m.coordinate(def, p, c, &ids, w)
                        {
                            self.cursor = (i + 1) % n;
                            return Some(cmd);
                        }
                    }
                    continue;
                }
                m.started = true;
            }
            if let Some(command) = m.execute(def, p, c, w) {
                self.pending = Some((i, None));
                self.cursor = (i + 1) % n;
                return Some(command);
            }
            if w.0 == 0 {
                // A costly failed search must not starve every later squad.
                self.cursor = (i + 1) % n;
                return None;
            }
        }
        self.fill(p, c, w).or_else(|| self.explore(p, c, w))
    }
}
