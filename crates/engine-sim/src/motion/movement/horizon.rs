// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Only the coordinator publishes a leg. Workers see an immutable target,
//! and movement still acquires every actual lease through the normal handoff.
use super::*;
use crate::search::hierarchy::Gate;
use engine_map::{SurfaceId, SurfaceNode as Node};
use path_search::{PathJob, PathTask};
#[cfg(test)]
#[path = "horizon_tests.rs"]
mod tests;
const LEG: usize = 4;
pub(super) fn long(a: CellCoord, b: CellCoord) -> bool {
    a.x.abs_diff(b.x).max(a.y.abs_diff(b.y)) >= 48
}

#[derive(Clone)]
pub(super) struct Guide {
    goal: Node,
    leg: Node,
    locomotor: usize,
    gates: Vec<Gate>,
    cursor: usize,
}
impl Guide {
    pub(super) fn hash(&self, h: &mut crate::hash::Fnv) {
        h.u8(2);
        h.u64(self.locomotor as u64);
        h.u64(self.cursor as u64);
        h.u64(self.gates.len() as u64);
        for n in [self.goal, self.leg]
            .into_iter()
            .chain(self.gates.iter().flat_map(|g| [g.from, g.to]))
        {
            h.u32(n.cell.x as u32);
            h.u32(n.cell.y as u32);
            h.u32(n.surface.0.into());
        }
    }
}
fn nodes(job: PathJob) -> (Node, Node) {
    let ground = |cell| Node {
        cell,
        surface: SurfaceId(0),
    };
    job.surface
        .map_or((ground(job.start), ground(job.target)), |(a, b, _)| (a, b))
}
fn open(sim: &Sim, entity: SlotHandle, n: Node) -> bool {
    sim.path_cell_playable(entity, n)
        && sim.surface_enabled(n)
        && !(n.surface.0 == 0 && sim.movement.occupancy.is_structural(n.cell))
}
pub(super) fn leg(sim: &Sim, job: PathJob) -> Option<Node> {
    let guide = sim.movement.units.get(job.entity.slot)?.guide.as_ref()?;
    (guide.goal == nodes(job).1 && guide.locomotor == job.locomotor).then_some(guide.leg)
}
pub(super) fn prepare(sim: &mut Sim, jobs: &mut [PathTask]) {
    #[cfg(test)]
    if sim.movement.disable_guidance {
        return;
    }
    let Some(map) = sim.map.clone() else {
        return;
    };
    let mut cache = std::mem::take(&mut sim.movement.zones.hierarchy);
    let mut stats = sim.movement.work.zones;
    for task in jobs {
        let job = task.job;
        let slot = job.entity.slot;
        let (start, goal) = nodes(job);
        let Some(unit) = sim.movement.units.get_mut(slot) else {
            continue;
        };
        let previous = unit.guide.take();
        let loco = &sim.rules.locomotors[job.locomotor];
        if job.projected.is_err()
            || job.nonexclusive
            || job.probe.is_some_and(|p| p.clear)
            || job.target != job.requested
            || unit.replans > 0
            || unit.retries > 0
            || loco.mode != Some(engine_schema::LocomotorMode::Ground)
            || !long(start.cell, goal.cell)
            || sim.movement_threat_avoidance(job.entity) != 0
            || sim.rules.pathfinding.corridor_retry
        {
            continue;
        }
        let mut gates = if let Some(old) = previous.filter(|g| {
            g.goal == goal
                && g.leg == start
                && g.locomotor == job.locomotor
                && g.gates
                    .iter()
                    .all(|e| open(sim, job.entity, e.from) && open(sim, job.entity, e.to))
        }) {
            stats.reused += 1;
            old.gates
        } else {
            let profile = crate::search::SearchProfile {
                surfaces: loco.surfaces.0,
                corner_mode: sim.rules.pathfinding.corner_mode,
                speed_by_land: &loco.speed_by_land,
                nav_clearance: loco.nav_clearance,
            };
            let allowance = job.remaining * 3 / 5;
            let mut work = allowance;
            let outside = sim
                .rules
                .pathfinding
                .outside_playable_tag
                .is_some_and(|tag| sim.has_tag_slot(SlotTarget::Entity(job.entity), tag));
            let result = cache.plan(
                &map,
                start,
                goal,
                &profile,
                outside,
                |n| open(sim, job.entity, n),
                &mut work,
                &mut stats,
            );
            task.job.remaining -= allowance - work;
            sim.movement.work.corridor_checks += allowance - work;
            let Some(gates) = result else {
                continue;
            };
            gates
        };
        // A temporary blocker may be easy to displace, or may force the
        // full congestion solver to escalate. Never turn it into a waypoint.
        if gates.iter().any(|e| {
            sim.movement
                .occupants_node(e.to)
                .into_iter()
                .flatten()
                .any(|other| other != job.entity)
        }) {
            continue;
        }
        if gates.len() <= LEG + 1 {
            continue;
        }
        let leg = gates[LEG - 1].to;
        if leg == start || leg == goal || job.surface.is_none() && leg.surface.0 != 0 {
            continue;
        }
        gates.drain(..LEG);
        task.corridor = None;
        stats.legs += 1;
        sim.movement.units.get_mut(slot).unwrap().guide = Some(Box::new(Guide {
            goal,
            leg,
            locomotor: job.locomotor,
            cursor: slot as usize % gates.len(),
            gates,
        }));
    }
    sim.movement.work.zones = stats;
}

// One future crossing per active order and tick. Never discard an active
// reservation, ongoing curve, or timed transit to act on a distant change.
pub(super) fn look_ahead(sim: &mut Sim, entity: SlotHandle) -> bool {
    #[cfg(test)]
    if sim.movement.disable_forecast {
        return false;
    }
    let Some(unit) = sim.movement.units.get(entity.slot) else {
        return false;
    };
    if unit.path.is_empty()
        || unit.request.is_some()
        || unit.retreat()
        || unit.combat_paused()
        || unit.surface_paused()
    {
        return false;
    }
    let mut inspected = 1;
    let clear = if let Some(guide) = &unit.guide {
        let gate = guide.gates[guide.cursor];
        open(sim, entity, gate.from) && open(sim, entity, gate.to)
    } else {
        // A clear direct ray needs no cached corridor. Recheck at most
        // one local horizon every eight frames, staggered by actor slot.
        if !unit.straight()
            || unit.reserved().is_some()
            || !sim.movement.occupancy.has_structural()
            || (sim.frame.wrapping_add(u64::from(entity.slot)) & 7) != 0
        {
            return false;
        }
        let current = sim.entities.positions[entity.slot as usize];
        let Some(target) = unit.path.front_step() else {
            return false;
        };
        let cell = current.cell_floor();
        if target.node.surface.0 != 0 || !long(cell, target.node.cell) {
            return false;
        }
        let mut remains = 32;
        let mut blocked = false;
        straight::trace(
            current,
            straight::center(target.node.cell),
            &mut remains,
            |_, to| {
                blocked = sim.movement.occupancy.is_structural(to);
                !blocked
            },
        );
        inspected = 32 - remains;
        !blocked
    };
    let movement = &mut sim.movement;
    movement.work.zones.inspected += inspected;
    let unit = movement.units.get_mut(entity.slot).unwrap();
    if clear {
        if let Some(guide) = unit.guide.as_mut() {
            guide.cursor = (guide.cursor + 1) % guide.gates.len();
        }
        return false;
    }
    if unit.reserved().is_some()
        || unit.arc().is_some()
        || movement.work.zones.rerouted >= PATHS_PER_FRAME / 4
    {
        movement.work.zones.deferred += 1;
        return false;
    }
    unit.guide = None;
    unit.path.clear();
    unit.set_straight(false);
    let request = (sim.frame, entity);
    unit.request = Some(request);
    movement.requests.insert(request);
    movement.work.zones.rerouted += 1;
    true
}
