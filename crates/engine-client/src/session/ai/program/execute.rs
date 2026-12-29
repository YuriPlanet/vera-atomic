// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! One observable transition per visit. The simulation owns movement, cargo and weapons.
use super::*;
use engine_sim::{AbilityTarget, UiAbilityPhase};

use super::target::{Side, distance};

fn open_near(
    c: &Context<'_>,
    w: &mut Work,
    cell: CellCoord,
    radius: u32,
    avoid: Option<&std::collections::BTreeSet<CellCoord>>,
) -> Option<CellCoord> {
    let mut best = None;
    let range = i32::try_from(radius).ok()?;
    for x in cell.x.saturating_sub(range)..=cell.x.saturating_add(range) {
        for y in cell.y.saturating_sub(range)..=cell.y.saturating_add(range) {
            if !w.spend() {
                return None;
            }
            let point = CellCoord { x, y };
            if avoid.is_some_and(|denied| denied.contains(&point))
                || !c.map.cell(point).is_some_and(|t| t.allows_surface(1))
                || c.map.is_playable(point) != Some(true)
            {
                continue;
            }
            let key = distance(point, cell);
            if best.is_none_or(|(old, _)| key < old) {
                best = Some((key, point))
            }
        }
    }
    best.map(|(_, point)| point)
}

pub(super) fn dispatch(
    c: &Context<'_>,
    w: &mut Work,
    entities: &[EntityId],
    ability: AbilityId,
    target: Option<EntityId>,
) -> Option<Command> {
    let target = target.map(AbilityTarget::Entity);
    if c.rules.abilities[ability.0 as usize]
        .activation
        .dispatch
        .is_none()
    {
        for &id in entities {
            if !w.spend() {
                return None;
            }
            let admission = c
                .sim
                .observe_ability_admission(c.house, id, ability, &mut w.0);
            if admission == Ok(true)
                && target.is_none_or(|t| {
                    matches!(t, AbilityTarget::Entity(entity)
                if c.sim.context_cast(c.house,id,entity)==Some(ability))
                })
            {
                return Some(Command::RequestAbility {
                    house: c.house,
                    caster: id.into(),
                    ability,
                });
            }
        }
        return None;
    }
    if c.sim
        .observe_dispatch(c.house, entities, ability, target, &mut w.0)
        .is_ok_and(|s| s.ready > 0)
    {
        Some(Command::DispatchAbility {
            house: c.house,
            entities: entities.to_vec(),
            ability,
            target,
        })
    } else {
        None
    }
}
fn can_carry(c: &Context<'_>, id: EntityId) -> bool {
    c.sim.template(id).is_some_and(|id| {
        c.rules.templates()[id.0 as usize]
            .container_capacity
            .is_some()
    })
}

// One previously observed landmark per opponent. No entity handle or
// current ownership is consulted until the cell is seen again.
fn revisit(c: &Context<'_>, from: CellCoord) -> Option<CellCoord> {
    c.contacts
        .iter()
        .flatten()
        .copied()
        .filter(|&cell| c.sim.fog_at(c.house, cell) == Some(engine_sim::FogCell::Fog))
        .min_by_key(|&cell| distance(cell, from))
}

impl Director {
    pub(super) fn explore(&mut self, p: &Policy, c: &Context<'_>, w: &mut Work) -> Option<Command> {
        let tag = p.scout?;
        if c.frame < self.scout_next || p.starts.is_empty() && c.contacts.is_empty() {
            return None;
        }
        self.scout_next = c.frame.saturating_add(p.retry);
        let origin = c.own().first()?.cell;
        let unit = c
            .own()
            .iter()
            .find(|u| Some(u.id) == self.scout && !self.claims().any(|id| id == u.id))
            .or_else(|| {
                c.own().iter().find(|&&u| {
                    w.spend()
                        && !u.blueprint
                        && c.has(u, tag)
                        && !c.sim.exit_tethered(u.id)
                        && !c.claimed.contains(&u.id)
                        && !self.claims().any(|id| id == u.id)
                        && c.sim.movement_status(u.id).is_some_and(|s| s.ready)
                })
            })?;
        if self.scout == Some(unit.id) && c.sim.movement_status(unit.id).is_some_and(|s| !s.ready) {
            return None;
        }
        self.scout = Some(unit.id);
        if let Some(cell) = revisit(c, unit.cell) {
            let target = open_near(c, w, cell, p.reach, None)?;
            return Some(Command::Move {
                house: c.house,
                entities: vec![unit.id],
                target,
                append: false,
            });
        }
        for _ in 0..p.starts.len() {
            let target = p.starts[self.scout_index % p.starts.len()];
            self.scout_index = (self.scout_index + 1) % p.starts.len();
            if distance(origin, target) <= p.reach
                || c.sim.fog_at(c.house, target) == Some(engine_sim::FogCell::Visible)
            {
                continue;
            }
            let target = open_near(c, w, target, p.reach, None)?;
            return Some(Command::Move {
                house: c.house,
                entities: vec![unit.id],
                target,
                append: false,
            });
        }
        None
    }
}

pub(super) enum Search {
    Found(CellCoord),
    Clear,
    Retry,
}

pub(super) fn search_cell(
    p: &Policy,
    c: &Context<'_>,
    w: &mut Work,
    from: CellCoord,
    avoid: Option<&std::collections::BTreeSet<CellCoord>>,
) -> Search {
    let pick = |point, w: &mut Work| {
        open_near(c, w, point, p.reach, avoid).map_or(Search::Retry, Search::Found)
    };
    if let Some(cell) = revisit(c, from) {
        return pick(cell, w);
    }
    let mut best = p
        .starts
        .iter()
        .copied()
        .filter(|&cell| c.sim.fog_at(c.house, cell) != Some(engine_sim::FogCell::Visible))
        .map(|cell| (distance(from, cell), cell))
        .max_by_key(|(d, _)| *d);
    if best.is_none() {
        // Reserve the final local search before sampling unknown ground.
        // Rotate across the public bounds when one scan cannot cover them.
        let Some(bounds) = c.map.bounds() else {
            return Search::Retry;
        };
        let Some(area) = bounds.width().checked_mul(bounds.height()) else {
            return Search::Retry;
        };
        let side = 2 * p.reach as usize + 1;
        let limit = area.min(w.0.saturating_sub(side * side + 1));
        let first = if limit < area {
            ((c.frame / p.retry).wrapping_mul(limit as u64) % area as u64) as usize
        } else {
            0
        };
        for offset in 0..limit {
            if !w.spend() {
                return Search::Retry;
            }
            let i = (first + offset) % area;
            let cell = CellCoord {
                x: bounds.min().x + (i % bounds.width()) as i32,
                y: bounds.min().y + (i / bounds.width()) as i32,
            };
            let Some(terrain) = c.map.cell(cell) else {
                continue;
            };
            if c.map.is_playable(cell) != Some(true)
                || !terrain.allows_surface(1)
                || c.sim.fog_at(c.house, cell) == Some(engine_sim::FogCell::Visible)
            {
                continue;
            }
            let d = distance(from, cell);
            if best.is_none_or(|(old, _)| d > old) {
                best = Some((d, cell))
            }
        }
        if limit == area && best.is_none() {
            return Search::Clear;
        }
    }
    best.map_or(Search::Retry, |(_, target)| pick(target, w))
}
impl Mission {
    fn search(
        &mut self,
        p: &Policy,
        c: &Context<'_>,
        from: CellCoord,
        ids: &[EntityId],
        def: &Team,
        w: &mut Work,
    ) -> Option<Command> {
        if self.dispatched.is_some_and(|f| c.frame - f < p.retry) {
            return None;
        }
        if let Some(target) = self.destination
            && c.sim.fog_at(c.house, target) != Some(engine_sim::FogCell::Visible)
            && ids
                .iter()
                .any(|&id| c.sim.movement_status(id).is_some_and(|s| !s.ready))
        {
            return None;
        }
        let target = match search_cell(p, c, w, from, Some(&self.denied_search)) {
            Search::Found(cell) => cell,
            Search::Clear => {
                self.advance(c.frame);
                return None;
            }
            Search::Retry => {
                if w.0 > 0 {
                    self.denied_search.clear();
                }
                return None;
            }
        };
        self.dispatched = Some(c.frame);
        self.destination = Some(target);
        Some(tactics::team_move(
            c.house,
            ids.to_vec(),
            target,
            !def.ignore_diversions,
            None,
        ))
    }

    pub(super) fn execute(
        &mut self,
        def: &Team,
        p: &Policy,
        c: &Context<'_>,
        w: &mut Work,
    ) -> Option<Command> {
        if !w.reserve(self.slots.len() + self.joined.len()) {
            return None;
        }
        let step = *def.steps.get(self.pc)?;
        let house = c.house;
        if let Some((ability, target)) = self.aim.take()
            && let Some((actor, cast)) = self.cast.take()
            && c.sim.owner(actor) == Some(house)
            && let Ok(view) = c.sim.observe_ability(house, actor, ability)
        {
            if view.cast == Some(cast) {
                self.aim = Some((ability, target));
                self.cast = Some((actor, cast));
                if view.phase == UiAbilityPhase::WaitingTarget {
                    self.dispatched = None;
                    return Some(Command::SelectAbilityTarget {
                        house,
                        caster: actor.into(),
                        cast,
                        stage: view.stage?,
                        attempt: view.attempt?,
                        target: AbilityTarget::Entity(target),
                    });
                }
                return None;
            }
            // A context action may complete without destroying its target
            // (for example, copying a visible unit's appearance). Only the
            // actual transition to cooldown confirms this kind of completion.
            if matches!(step, Step::Attack(..)) && view.phase == UiAbilityPhase::Cooldown {
                self.advance(c.frame);
                return None;
            }
        }
        let ids: Vec<_> = self
            .members()
            .filter(|&id| c.sim.position(id).is_some() && !c.sim.exit_tethered(id))
            .collect();
        if let Step::Enter(ability, tag) = step {
            // Reconcile even the final rider after it leaves the map.
            if self
                .dispatched
                .is_none_or(|f| c.frame.saturating_sub(f) >= p.retry)
                || ids.is_empty()
            {
                return self.enter(c, w, &ids, ability, tag);
            }
            return None;
        }
        let from = if !self.protected
            && (matches!(step, Step::Approach(..) | Step::Attack(..)) || self.formation.recalled)
        {
            match self.coordinate(def, p, c, &ids, w)? {
                behavior::Response::Continue(cell) => cell,
                behavior::Response::Reassemble(command) => {
                    self.dispatched = None;
                    return command;
                }
            }
        } else {
            c.sim.position(*ids.first()?)?.cell_floor()
        };
        let enemy = Side::enemy(def.focus);
        let ready = self
            .dispatched
            .is_none_or(|f| c.frame.saturating_sub(f) >= p.retry);
        match step {
            Step::Success => {
                self.success = true;
                self.advance(c.frame);
            }
            Step::Jump(to) => {
                self.advance(c.frame);
                self.pc = to;
            }
            Step::Guard(_) | Step::Hold => {
                if let Some(since) = self.dispatched {
                    if let Step::Guard(time) = step
                        && c.frame - since >= time
                    {
                        self.advance(c.frame)
                    }
                } else {
                    self.dispatched = Some(c.frame);
                    return def.guard(c, ids);
                }
            }
            Step::Deploy(list) => {
                if self.dispatched.is_some() {
                    self.advance(c.frame);
                    return None;
                }
                for &ability in &p.library.actions[list] {
                    if let Some(cmd) = dispatch(c, w, &ids, ability, None) {
                        self.dispatched = Some(c.frame);
                        return Some(cmd);
                    }
                }
            }
            Step::Scatter => {
                // Visit members in roster order. If the last one was lost,
                // restart with live IDs rather than indexing the old roster.
                let i = self
                    .target
                    .and_then(|last| ids.iter().position(|&id| id == last))
                    .map_or(0, |index| index + 1);
                let Some(&id) = ids.get(i) else {
                    // A subsequent Guard would cancel a vehicle still turning
                    // into its scatter move, before it leaves the original cell.
                    if ids
                        .iter()
                        .all(|&id| c.sim.movement_status(id).is_some_and(|s| s.ready))
                    {
                        self.advance(c.frame);
                    }
                    return None;
                };
                let anchor = *c.own().iter().find(|u| u.id == id)?;
                let dest = tactics::approach(c, anchor, anchor.cell, i as u64, w)?;
                self.target = Some(id);
                self.dispatched = Some(c.frame);
                return Some(Command::Move {
                    house,
                    entities: vec![id],
                    target: dest,
                    append: false,
                });
            }
            Step::Enter(..) => unreachable!("entry reconciled before spatial selection"),
            Step::Load(_) | Step::AwaitCargo => {
                let carriers: Vec<_> = ids.iter().copied().filter(|&id| can_carry(c, id)).collect();
                if carriers.is_empty() {
                    return None;
                }
                for &id in &carriers {
                    if c.sim.spatial_pose(id)?.layer == engine_sim::Layer::Air {
                        return self.land(id, from, p, c, w);
                    }
                }
                let mut riders: Vec<_> = ids
                    .iter()
                    .copied()
                    .filter(|id| !carriers.contains(id))
                    .collect();
                if !riders.is_empty() {
                    let n = riders.len();
                    riders.rotate_left(((c.frame - self.progress) / p.retry) as usize % n);
                }
                let aboard: usize = carriers
                    .iter()
                    .map(|&u| c.sim.container_templates(u).count())
                    .sum();
                let all = self
                    .members()
                    .filter(|id| !carriers.contains(id))
                    .all(|id| {
                        carriers.iter().any(|&host| {
                            (0..c.sim.container_templates(host).count())
                                .any(|i| c.sim.seat_handle(host, i) == Some(id))
                        })
                    });
                if all && aboard > 0 {
                    self.protected = true;
                    self.advance(c.frame);
                } else if let Step::Load(ability) = step
                    && ready
                {
                    for host in carriers {
                        if let Some(cmd) = transport::board(c, w, &riders, ability, host) {
                            self.aim = Some((ability, host));
                            self.protected = true;
                            self.dispatched = Some(c.frame);
                            return Some(cmd);
                        }
                    }
                }
            }
            Step::Unload(ability, release) => {
                let mut occupied = false;
                for &id in &ids {
                    if c.sim.container_templates(id).next().is_none() {
                        continue;
                    }
                    occupied = true;
                    if c.sim.spatial_pose(id)?.layer == engine_sim::Layer::Air {
                        return self.land(id, from, p, c, w);
                    }
                    if ready && let Some(cmd) = dispatch(c, w, &[id], ability, None) {
                        self.dispatched = Some(c.frame);
                        return Some(cmd);
                    }
                }
                if !occupied && self.dispatched.is_some() {
                    self.protected = false;
                    if release || def.return_transport {
                        self.slots
                            .retain(|&(_, id)| id.is_none_or(|id| !can_carry(c, id)));
                    }
                    self.advance(c.frame)
                }
            }
            Step::Approach(query, order, friendly, radius, relaxed) => {
                // Autonomous cargo routes already own delivery and docking. A
                // rally at their provider must not discard an active load.
                if friendly && ids.iter().all(|&id| c.sim.gather_resource(id).is_some()) {
                    self.advance(c.frame);
                    return None;
                }
                if self.protected
                    && def.steps[self.pc..]
                        .iter()
                        .any(|s| matches!(s, Step::Unload(..)))
                    && !ids
                        .iter()
                        .any(|&id| c.sim.container_templates(id).next().is_some())
                {
                    self.done = true;
                    return None;
                }
                if self.target.is_some()
                    && self
                        .destination
                        .is_some_and(|dest| p.spacing.arrived(c, &ids, dest, relaxed, 0))
                {
                    self.advance(c.frame);
                    return None;
                }
                if !ready {
                    return None;
                }
                let Some(target) = query.find(
                    p,
                    c,
                    w,
                    ids[0],
                    order,
                    if friendly { Side::Own } else { enemy },
                ) else {
                    if w.0 == 0 {
                        return None;
                    }
                    if friendly {
                        self.advance(c.frame);
                        return None;
                    }
                    // Keep an observed approach point until arrival. A lost
                    // sight line must not redirect cargo to a public start.
                    if self.target.is_some()
                        && let Some(dest) = self.destination
                    {
                        if ids
                            .iter()
                            .any(|&id| c.sim.movement_status(id).is_some_and(|s| !s.ready))
                        {
                            return None;
                        }
                        self.dispatched = Some(c.frame);
                        return Some(tactics::team_move(
                            house,
                            ids,
                            dest,
                            def.engage_in_transit() && !self.protected,
                            def.avoidance,
                        ));
                    }
                    return self.search(p, c, from, &ids, def, w);
                };
                if p.spacing.arrived(c, &ids, target.cell, relaxed, radius) {
                    self.advance(c.frame);
                    return None;
                }
                // Hold the assigned rendezvous while the building is unchanged.
                // A new search would continually displace the group as it fills
                // the adjacent cells. Only recall the members still outside.
                let flying_transport = ids.iter().any(|&id| {
                    can_carry(c, id)
                        && c.sim
                            .spatial_pose(id)
                            .is_some_and(|pose| pose.layer == engine_sim::Layer::Air)
                });
                if friendly
                    && !flying_transport
                    && self.target == Some(target.id)
                    && let Some(dest) = self.destination
                {
                    let lagging: Vec<_> = ids
                        .iter()
                        .copied()
                        .filter(|&id| {
                            c.sim.movement_status(id).is_none_or(|s| s.ready)
                                && !p.spacing.arrived(c, &[id], dest, relaxed, 0)
                        })
                        .collect();
                    if lagging.is_empty() {
                        return None;
                    }
                    self.dispatched = Some(c.frame);
                    return Some(tactics::team_move(
                        house,
                        lagging,
                        dest,
                        false,
                        def.avoidance,
                    ));
                }
                let mover = (friendly && !c.sim.uses_flight_orders(ids[0])).then_some(ids[0]);
                let Some(dest) = tactics::approach_for(c, target, from, 0, w, mover) else {
                    if friendly && w.0 > 0 {
                        self.advance(c.frame);
                    }
                    return None;
                };
                // Do not chase the column's own new occupancy. An
                // airborne carrier may still need a free landing cell.
                if self.target == Some(target.id)
                    && self.dispatched.is_some()
                    && ids
                        .iter()
                        .any(|&id| c.sim.movement_status(id).is_some_and(|s| !s.ready))
                    && (self.destination == Some(dest) || !flying_transport)
                {
                    return None;
                }
                self.dispatched = Some(c.frame);
                self.destination = Some(dest);
                self.target = Some(target.id);
                return Some(tactics::team_move(
                    house,
                    ids,
                    dest,
                    def.engage_in_transit() && !self.protected,
                    def.avoidance,
                ));
            }
            Step::Attack(query, order) => {
                if let Some((tag, stock)) = p.attack_stock
                    && ids.iter().all(|&id| {
                        let who = ScopeTarget::Entity(id);
                        c.sim.has_tag(who, tag) && c.sim.counter(who, stock) == Some(0)
                    })
                {
                    self.advance(c.frame);
                    return None;
                }
                if let Some(target) = self.target
                    && ids.iter().any(|&id| {
                        c.sim
                            .sustained_target(Some(house), id)
                            .is_some_and(|(_, t)| t == target)
                    })
                {
                    self.progress = c.frame;
                    return None;
                }
                let neutral = self.origin.is_some_and(|i| {
                    matches!((p.library.tactics[i].gate,query),
                    (Gate::Neutral(tag,..),Target::Tag(t)) if t==tag)
                });
                let enemy = if neutral { Side::Neutral } else { enemy };
                let known = self.target.and_then(|id| {
                    c.units
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| {
                            if neutral {
                                p.neutral(c, HouseId(*i as u32))
                            } else {
                                c.hostile(HouseId(*i as u32))
                            }
                        })
                        .flat_map(|(_, units)| units)
                        .find(|u| u.id == id)
                        .copied()
                });
                if self.target.is_some() && known.is_none() {
                    if let Some(cell) = self.destination
                        && c.sim.fog_at(house, cell) == Some(engine_sim::FogCell::Visible)
                    {
                        self.advance(c.frame);
                    } else if ready && let Some(target) = self.destination {
                        self.dispatched = Some(c.frame);
                        return Some(tactics::team_move(
                            house,
                            ids,
                            target,
                            !def.ignore_diversions,
                            None,
                        ));
                    }
                    return None;
                }
                let Some(target) = known.or_else(|| query.find(p, c, w, ids[0], order, enemy))
                else {
                    return self.search(p, c, from, &ids, def, w);
                };
                let hp = c.sim.health(target.id).map(|(v, _)| v);
                if hp != self.last_health {
                    self.progress = c.frame;
                    self.last_health = hp;
                }
                if !ready {
                    return None;
                }
                let continuing = self.target == Some(target.id) && self.dispatched.is_some();
                self.target = Some(target.id);
                self.destination = Some(target.cell);
                self.dispatched = Some(c.frame);
                for &ability in &p.interactions {
                    if let Some(cmd) = dispatch(c, w, &ids, ability, Some(target.id)) {
                        self.aim = Some((ability, target.id));
                        return Some(cmd);
                    }
                }
                if neutral {
                    return None;
                }
                let mut shooters = Vec::new();
                for id in ids {
                    if !w.spend() {
                        return None;
                    }
                    if continuing && c.sim.ordered_weapon(house, id).is_some() {
                        continue;
                    }
                    if c.sim
                        .preview_order_weapon(house, id, AbilityTarget::Entity(target.id), false)
                        .is_some()
                    {
                        shooters.push(id);
                    }
                }
                if !shooters.is_empty() {
                    return Some(Command::Attack {
                        house,
                        entities: shooters,
                        target: target.id,
                    });
                }
            }
            Step::Support(ability, query) => {
                if let Some((caster, cast)) = self.cast {
                    let view = c.sim.observe_ability(house, caster, ability).ok()?;
                    if view.cast != Some(cast) {
                        self.advance(c.frame);
                        return None;
                    }
                    if view.phase == UiAbilityPhase::WaitingTarget {
                        let stage = view.stage?;
                        let cell = if stage == 0 { from } else { self.destination? };
                        return Some(Command::SelectAbilityTarget {
                            house,
                            caster: caster.into(),
                            cast,
                            stage,
                            attempt: view.attempt?,
                            target: AbilityTarget::Cell(cell),
                        });
                    }
                } else if ready {
                    // Resolve a two-stage cast before reserving the device.
                    // Keep the observed landing point through both selections.
                    // Relocation on an occupied anchor leaves the lead unit behind.
                    let destination = if let Some(query) = query {
                        let target = query.find(p, c, w, ids[0], Distance::Near, enemy)?;
                        Some(tactics::approach(c, target, from, 0, w)?)
                    } else {
                        None
                    };
                    for &u in c.own() {
                        if !w.spend() {
                            return None;
                        }
                        if c.rules.templates()[u.template.0 as usize]
                            .abilities
                            .contains(&ability)
                            && !u.blueprint
                            && c.sim
                                .observe_ability_admission(house, u.id, ability, &mut w.0)
                                == Ok(true)
                        {
                            self.destination = destination;
                            self.dispatched = Some(c.frame);
                            return Some(Command::RequestAbility {
                                house,
                                caster: u.id.into(),
                                ability,
                            });
                        }
                    }
                }
            }
        }
        None
    }
}
