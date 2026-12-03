// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Application-owned commanders. All resulting actions are standard player commands.
use std::{cmp::Reverse, collections::BTreeMap};

use engine_map::{CellCoord, StaticMap};
use engine_math::mix_u64;
use engine_schema::{AbilityId, CostMode, Rules, TagId, TemplateId};
use engine_sim::{CastId, Command, EntityId, HouseId, HouseOutcome, ScopeTarget, Sim, UiAbility};

mod config;
mod economy;
mod tactics;

#[cfg(test)]
mod tests;

pub use config::AiPlan;
use config::{Commander, Condition, Operation, Order};

const MAX_FRAME_WORK: usize = 65_536;
pub const MAX_CONFIG_BYTES: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AiWork {
    pub observed: usize,
    pub evaluated: usize,
    pub commands: usize,
    pub exhausted_commanders: usize,
}

#[derive(Clone, Copy)]
struct Unit {
    id: EntityId,
    template: TemplateId,
    cell: CellCoord,
    blueprint: bool,
}

#[derive(Clone, Copy)]
struct Context<'a> {
    sim: &'a Sim,
    rules: &'a Rules,
    map: &'a StaticMap,
    house: HouseId,
    units: &'a [Vec<Unit>],
    frame: u64,
    claimed: &'a [EntityId],
    may_start: bool,
    cast: Option<(EntityId, CastId)>,
}

impl Context<'_> {
    fn own(&self) -> &[Unit] {
        &self.units[self.house.0 as usize]
    }

    fn hostile(&self, house: HouseId) -> bool {
        self.sim.houses_are_allied(self.house, house) == Some(false)
            && self.sim.house_outcome(house) == Some(HouseOutcome::Active)
    }

    fn has(&self, unit: Unit, tag: TagId) -> bool {
        self.sim.has_tag(ScopeTarget::Entity(unit.id), tag)
    }

    fn mounted(&self, unit: Unit, ability: AbilityId, work: &mut Work) -> Option<UiAbility> {
        let candidates = self.rules.templates()[unit.template.0 as usize]
            .abilities
            .len();
        if !work.reserve(candidates.max(1)) {
            return None;
        }
        self.sim.observe_ability(self.house, unit.id, ability).ok()
    }

    fn can_prepay(&self, ability: AbilityId) -> bool {
        let Some(def) = self.rules.abilities.get(ability.0 as usize) else {
            return false;
        };
        if def.cost_mode.unwrap_or(CostMode::Prepay) != CostMode::Prepay {
            return true;
        }
        def.cost.is_none_or(|cost| {
            self.sim
                .counter(ScopeTarget::House(self.house), cost.counter)
                .zip(self.rules.counters().get(cost.counter.0 as usize))
                .is_some_and(|(value, counter)| {
                    i128::from(value) - i128::from(cost.amount) >= i128::from(counter.min)
                })
        })
    }

    fn owns_cast(&self, caster: EntityId, cast: Option<CastId>) -> bool {
        self.cast
            .is_some_and(|owned| owned.0 == caster && Some(owned.1) == cast)
    }
}

struct Work(usize);

impl Work {
    fn spend(&mut self) -> bool {
        self.reserve(1)
    }

    fn reserve(&mut self, units: usize) -> bool {
        if let Some(remaining) = self.0.checked_sub(units) {
            self.0 = remaining;
            true
        } else {
            self.0 = 0;
            false
        }
    }
}

struct Candidate {
    index: usize,
    weight: u32,
    may_start: bool,
}

#[derive(Clone, Copy)]
struct CastRequest {
    index: usize,
    caster: EntityId,
    ability: AbilityId,
}

#[derive(Clone, Copy)]
struct OwnedCast {
    caster: EntityId,
    ability: AbilityId,
    cast: CastId,
}

struct Runtime {
    config: Commander,
    priority: Vec<usize>,
    economy: economy::Economy,
    tactics: Vec<tactics::Tactics>,
    eligible: Vec<Candidate>,
    claimed: Vec<EntityId>,
    counts: BTreeMap<TagId, usize>,
    casts: Vec<Option<OwnedCast>>,
    proposed_cast: Option<CastRequest>,
    deferred: Option<u64>,
}

impl Runtime {
    fn new(config: Commander) -> Self {
        let mut priority: Vec<_> = (0..config.orders.len()).collect();
        priority.sort_by_key(|&index| Reverse(config.orders[index].priority));
        Self {
            tactics: (0..config.orders.len())
                .map(|_| tactics::Tactics::default())
                .collect(),
            casts: vec![None; config.orders.len()],
            config,
            priority,
            economy: economy::Economy::default(),
            eligible: Vec::new(),
            claimed: Vec::new(),
            counts: BTreeMap::new(),
            proposed_cast: None,
            deferred: None,
        }
    }

    fn due(&self, frame: u64, sim: &Sim) -> Option<u64> {
        if sim.house_outcome(self.config.house) != Some(HouseOutcome::Active) {
            return None;
        }
        self.deferred.or_else(|| {
            frame
                .wrapping_add(u64::from(self.config.house.0))
                .is_multiple_of(self.config.period)
                .then_some(frame)
        })
    }

    fn plan(
        &mut self,
        ctx: &Context<'_>,
        work: &mut Work,
        human_requests: &[EntityId],
    ) -> Option<Command> {
        self.counts.clear();
        self.claimed.clear();
        for tactics in &self.tactics {
            let members = tactics.members();
            if !work.reserve(members.len()) {
                return None;
            }
            self.claimed.extend_from_slice(members);
        }
        self.claimed.sort_unstable();
        self.claimed.dedup();
        let orders = &self.config.orders;
        for group in self
            .priority
            .chunk_by(|a, b| orders[*a].priority == orders[*b].priority)
        {
            self.eligible.clear();
            for &index in group {
                let Operation {
                    weight, conditions, ..
                } = &orders[index];
                if !work.spend() {
                    return None;
                }
                let owned = &mut self.casts[index];
                if let Some(existing) = *owned {
                    let Some(template) = ctx.sim.template(existing.caster) else {
                        *owned = None;
                        continue;
                    };
                    let abilities = ctx.rules.templates()[template.0 as usize].abilities.len();
                    if !work.reserve(abilities.max(1)) {
                        return None;
                    }
                    if ctx
                        .sim
                        .observe_ability(ctx.house, existing.caster, existing.ability)
                        .ok()
                        .and_then(|op| op.cast)
                        != Some(existing.cast)
                    {
                        *owned = None;
                    }
                }
                let may_start = owned.is_none()
                    && conditions
                        .iter()
                        .all(|condition| test_condition(ctx, condition, &mut self.counts, work));
                // Selection continues with the existing cast even if its start
                // requirements changed while the caster was being charged.
                if may_start || owned.is_some() {
                    self.eligible.push(Candidate {
                        index,
                        weight: *weight,
                        may_start,
                    });
                }
            }
            let key = ctx.frame ^ (u64::from(ctx.house.0) << 32);
            while let Some(Candidate {
                index, may_start, ..
            }) = draw(&mut self.eligible, key, work)
            {
                let order = &orders[index].order;
                let ctx = Context {
                    may_start,
                    claimed: &self.claimed,
                    cast: self.casts[index].map(|owned| (owned.caster, owned.cast)),
                    ..*ctx
                };
                let command = match order {
                    Order::Team { .. } | Order::Cast { .. } => {
                        self.tactics[index].plan(&ctx, order, work)
                    }
                    _ => self.economy.plan(&ctx, order, work),
                };
                if matches!(order, Order::Place { .. } | Order::Cast { .. })
                    && let Some(Command::RequestAbility {
                        caster, ability, ..
                    }) = &command
                {
                    if human_requests.binary_search(caster).is_ok() {
                        continue;
                    }
                    self.proposed_cast = Some(CastRequest {
                        index,
                        caster: *caster,
                        ability: *ability,
                    });
                }
                if command.is_some() || work.0 == 0 {
                    return command;
                }
            }
        }
        None
    }

    fn bind_cast(&mut self, sim: &Sim) {
        let Some(request) = self.proposed_cast.take() else {
            return;
        };
        if let Some(cast) = sim
            .observe_ability(self.config.house, request.caster, request.ability)
            .ok()
            .and_then(|operation| operation.cast)
        {
            self.casts[request.index] = Some(OwnedCast {
                caster: request.caster,
                ability: request.ability,
                cast,
            });
        }
    }
}

fn draw(eligible: &mut Vec<Candidate>, key: u64, work: &mut Work) -> Option<Candidate> {
    if eligible.is_empty() || !work.reserve(2 * eligible.len()) {
        return None;
    }
    let total: u64 = eligible.iter().map(|entry| u64::from(entry.weight)).sum();
    let mut ticket = mix_u64(key ^ (eligible.len() as u64).rotate_left(49)) % total;
    let index = eligible
        .iter()
        .position(|entry| {
            let weight = u64::from(entry.weight);
            if ticket < weight {
                return true;
            }
            ticket -= weight;
            false
        })
        .expect("positive weights cover the ticket");
    Some(eligible.remove(index))
}

fn test_condition(
    ctx: &Context<'_>,
    condition: &Condition,
    counts: &mut BTreeMap<TagId, usize>,
    work: &mut Work,
) -> bool {
    if !work.spend() {
        return false;
    }
    if let Condition::Named(id) = *condition {
        return match ctx.sim.observe_house_condition(ctx.house, id, &mut work.0) {
            Ok(value) => value,
            Err(engine_sim::UiObservationError::BudgetExceeded) => {
                work.0 = 0;
                false
            }
            Err(_) => false,
        };
    }
    let counter = |id| ctx.sim.counter(ScopeTarget::House(ctx.house), id);
    let mut count = |tag| {
        if let Some(&count) = counts.get(&tag) {
            return Some(count);
        }
        let mut result = 0;
        for &unit in ctx.own() {
            if !work.spend() {
                return None;
            }
            result += usize::from(ctx.has(unit, tag));
        }
        counts.insert(tag, result);
        Some(result)
    };
    match *condition {
        Condition::Named(_) => unreachable!("named conditions are handled above"),
        Condition::CounterAtLeast(id, minimum) => counter(id).is_some_and(|value| value >= minimum),
        Condition::CounterBelow(id, maximum) => counter(id).is_some_and(|value| value < maximum),
        Condition::OwnAtLeast(tag, minimum) => {
            count(tag).is_some_and(|value| value >= usize::from(minimum))
        }
        Condition::OwnBelow(tag, maximum) => {
            count(tag).is_some_and(|value| value < usize::from(maximum))
        }
        Condition::PowerAtLeast {
            supply,
            demand,
            reserve,
        } => counter(supply)
            .zip(counter(demand))
            .is_some_and(|(supply, demand)| {
                i128::from(supply) - i128::from(demand) >= i128::from(reserve)
            }),
    }
}

pub(super) struct Controller {
    runtime: Vec<Runtime>,
    units: Vec<Vec<Unit>>,
    generated: Vec<Command>,
    combined: Vec<Command>,
    cursor: usize,
    due: Vec<(u64, usize)>,
    human_requests: Vec<EntityId>,
    pub(super) work: AiWork,
}

impl Controller {
    pub(super) fn new(plan: AiPlan, rules: &Rules, house_count: usize) -> Option<Self> {
        if plan.fingerprint != rules.fingerprint() || plan.house_count != house_count {
            return None;
        }
        Some(Self {
            runtime: plan.commanders.into_iter().map(Runtime::new).collect(),
            units: (0..house_count).map(|_| Vec::new()).collect(),
            generated: Vec::new(),
            combined: Vec::new(),
            cursor: 0,
            due: Vec::new(),
            human_requests: Vec::new(),
            work: AiWork::default(),
        })
    }

    pub(super) fn commands<'a>(
        &'a mut self,
        human: &'a [Command],
        sim: &Sim,
        rules: &Rules,
        map: &StaticMap,
    ) -> &'a [Command] {
        self.work = AiWork::default();
        self.generated.clear();
        self.combined.clear();
        for runtime in &mut self.runtime {
            runtime.proposed_cast = None;
        }
        let frame = sim.frame().saturating_add(1);
        self.due.clear();
        for offset in 0..self.runtime.len() {
            let index = (self.cursor + offset) % self.runtime.len();
            if let Some(due) = self.runtime[index].due(frame, sim) {
                self.due.push((due, index));
            }
        }
        if self.due.is_empty() {
            return human;
        }
        self.due.sort_by_key(|&(frame, _)| frame);
        self.human_requests.clear();
        self.human_requests
            .extend(human.iter().filter_map(|command| match *command {
                Command::RequestAbility { caster, .. } => Some(caster),
                _ => None,
            }));
        self.human_requests.sort_unstable();
        for units in &mut self.units {
            units.clear();
        }
        for id in sim.entities() {
            self.work.observed += 1;
            if let Some(position) = sim.position(id)
                && let Some(owner) = sim.owner(id)
                && let Some(template) = sim.template(id)
            {
                self.units[owner.0 as usize].push(Unit {
                    id,
                    template,
                    cell: position.cell_floor(),
                    blueprint: sim.is_blueprint_pending(id) == Some(true),
                });
            }
        }
        let mut total = MAX_FRAME_WORK;
        for &(due, index) in &self.due {
            let runtime = &mut self.runtime[index];
            let context = Context {
                sim,
                rules,
                map,
                house: runtime.config.house,
                units: &self.units,
                frame,
                claimed: &[],
                may_start: true,
                cast: None,
            };
            let available = total.min(runtime.config.work);
            let mut work = Work(available);
            let command = runtime.plan(&context, &mut work, &self.human_requests);
            let exhausted = command.is_none() && work.0 == 0;
            runtime.deferred = (exhausted && available < runtime.config.work).then_some(due);
            self.work.exhausted_commanders += usize::from(exhausted);
            let used = available - work.0;
            total -= used;
            self.work.evaluated += used;
            if let Some(command) = command {
                self.generated.push(command);
            }
        }
        self.cursor = (self.cursor + 1) % self.runtime.len();
        self.work.commands = self.generated.len();
        if self.generated.is_empty() {
            human
        } else if human.is_empty() {
            &self.generated
        } else {
            self.combined.extend_from_slice(human);
            self.combined.append(&mut self.generated);
            &self.combined
        }
    }

    pub(super) fn observe_committed_commands(&mut self, sim: &Sim) {
        for runtime in &mut self.runtime {
            runtime.bind_cast(sim);
        }
    }
}
