// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Deterministic application-side production, placement and economy orders.
use std::collections::{BTreeMap, BTreeSet};

use engine_map::CellCoord;
use engine_schema::{AbilityId, RouteCycleSource, Scope, TagId, TileResourceId};
use engine_sim::{AbilityTarget, Command, EntityId, UiAbilityPhase, UiQueueRef};

use super::{Context, Unit, Work, config::Order};

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Economy {
    _private: (),
}

impl Economy {
    pub(super) fn plan(
        &mut self,
        context: &Context<'_>,
        order: &Order,
        work: &mut Work,
    ) -> Option<Command> {
        match *order {
            Order::Request { caster, ability } => request(context, caster, ability, work),
            Order::Place {
                subject,
                ability,
                anchor,
                radius,
                toward,
            } => place(context, subject, ability, anchor, radius, toward, work),
            Order::Gather { unit, resource } => gather(context, unit, resource, work),
            Order::Rally {
                caster,
                target,
                radius,
            } => rally(context, caster, target, radius, work),
            _ => None,
        }
    }
}

fn gather(
    context: &Context<'_>,
    tag: TagId,
    resource: TileResourceId,
    work: &mut Work,
) -> Option<Command> {
    for &unit in context.own() {
        if !work.spend() {
            return None;
        }
        if unit.blueprint || !context.has(unit, tag) {
            continue;
        }
        let cycle = context
            .rules
            .templates()
            .get(unit.template.0 as usize)?
            .route_cycle
            .as_ref();
        if cycle.is_none_or(|cycle| {
            !matches!(&cycle.source, RouteCycleSource::TileResources(resources) if resources.contains(&resource))
        })
            || context.sim.gather_resource(unit.id) == Some(resource)
            || !context.sim.gather_can_retarget(unit.id)
        {
            continue;
        }
        return Some(Command::Gather {
            house: context.house,
            entities: vec![unit.id],
            resource,
            target: None,
        });
    }
    None
}

fn request(
    context: &Context<'_>,
    tag: TagId,
    ability: AbilityId,
    work: &mut Work,
) -> Option<Command> {
    if !work.spend() {
        return None;
    }
    let def = context.rules.abilities.get(ability.0 as usize)?;
    let Some(manager) = def.queue_manager else {
        for &unit in context.own() {
            if !work.spend() {
                return None;
            }
            if unit.blueprint || !context.has(unit, tag) {
                continue;
            }
            let Some(operation) = context.mounted(unit, ability, work) else {
                continue;
            };
            if operation.phase == UiAbilityPhase::Idle
                && !operation.busy
                && operation.upfront_affordable
            {
                return Some(Command::RequestAbility {
                    house: context.house,
                    caster: unit.id.into(),
                    ability,
                });
            }
        }
        return None;
    };
    let scope = context.rules.queue_managers.get(manager.0 as usize)?.scope;
    for &unit in context.own() {
        if !work.spend() {
            return None;
        }
        if unit.blueprint || !context.has(unit, tag) {
            continue;
        }
        let key = match scope {
            Scope::House => UiQueueRef::House { manager },
            Scope::Entity => UiQueueRef::Entity {
                entity: unit.id,
                manager,
            },
            _ => continue,
        };
        if !work.spend() {
            return None;
        }
        let Ok(queue) = context
            .sim
            .observe_production_bounded(context.house, key, &mut work.0)
        else {
            continue;
        };
        // One outstanding order per queue keeps repeat policy evaluations from filling it.
        if !queue.orders.is_empty() {
            continue;
        }
        if !work.spend() {
            return None;
        }
        if context
            .sim
            .observe_production_admission(context.house, unit.id, ability, &mut work.0)
            .ok()
            != Some(true)
        {
            continue;
        }
        return Some(Command::RequestAbility {
            house: context.house,
            caster: unit.id.into(),
            ability,
        });
    }
    None
}

fn resource_cells(
    context: &Context<'_>,
    resource: TileResourceId,
    work: &mut Work,
) -> Option<Vec<CellCoord>> {
    if !work.spend() {
        return None;
    }
    let def = context.rules.tile_resources.get(resource.0 as usize)?;
    let mut cells = Vec::new();
    for &(x, y, _) in &def.cells {
        if !work.spend() {
            return None;
        }
        let cell = CellCoord { x, y };
        if context
            .sim
            .tile_resource(cell, resource)
            .is_some_and(|amount| amount > 0)
        {
            cells.push(cell);
        }
    }
    Some(cells)
}

fn distance(a: CellCoord, b: CellCoord) -> u64 {
    u64::from(a.x.abs_diff(b.x)) + u64::from(a.y.abs_diff(b.y))
}

fn footprint(context: &Context<'_>, unit: Unit, work: &mut Work) -> Option<Vec<CellCoord>> {
    if !work.spend() {
        return None;
    }
    let offsets = &context
        .rules
        .templates()
        .get(unit.template.0 as usize)?
        .footprint;
    if offsets.is_empty() {
        return Some(vec![unit.cell]);
    }
    let mut cells = Vec::with_capacity(offsets.len());
    for &(x, y) in offsets {
        if !work.spend() {
            return None;
        }
        cells.push(CellCoord {
            x: unit.cell.x.checked_add(x)?,
            y: unit.cell.y.checked_add(y)?,
        });
    }
    Some(cells)
}

const DIRECTIONS: [(i32, i32); 4] = [(0, -1), (-1, 0), (1, 0), (0, 1)];
fn offset(cell: CellCoord, dx: i32, dy: i32) -> Option<CellCoord> {
    Some(CellCoord {
        x: cell.x.checked_add(dx)?,
        y: cell.y.checked_add(dy)?,
    })
}

fn place(
    context: &Context<'_>,
    subject: TagId,
    ability: AbilityId,
    anchor: TagId,
    radius: u16,
    toward: Option<TileResourceId>,
    work: &mut Work,
) -> Option<Command> {
    let resources = match toward {
        Some(id) => resource_cells(context, id, work)?,
        None => Vec::new(),
    };
    for &unit in context.own() {
        if !work.spend() {
            return None;
        }
        if !unit.blueprint || !context.has(unit, subject) {
            continue;
        }
        let Some(operation) = context.mounted(unit, ability, work) else {
            continue;
        };
        let eligible = match operation.phase {
            UiAbilityPhase::Idle => {
                !operation.busy && context.may_start && operation.upfront_affordable
            }
            UiAbilityPhase::WaitingTarget => context.owns_cast(unit.id, operation.cast),
            _ => false,
        };
        if !eligible {
            continue;
        }
        let authored_offsets = &context
            .rules
            .templates()
            .get(unit.template.0 as usize)?
            .footprint;
        let subject_offsets: BTreeSet<_> = if authored_offsets.is_empty() {
            [(0, 0)].into_iter().collect()
        } else {
            let mut offsets = BTreeSet::new();
            for &point in authored_offsets {
                if !work.spend() {
                    return None;
                }
                offsets.insert(point);
            }
            offsets
        };
        // Only an exposed subject edge can touch an anchor without overlapping
        // it. Keep the four directional lists in stable authored-coordinate order.
        let mut subject_edges: [Vec<(i32, i32)>; 4] = Default::default();
        for (index, &(dx, dy)) in DIRECTIONS.iter().enumerate() {
            for &(x, y) in &subject_offsets {
                if !work.spend() {
                    return None;
                }
                let inward = x.checked_sub(dx).zip(y.checked_sub(dy));
                if inward.is_none_or(|point| !subject_offsets.contains(&point)) {
                    subject_edges[index].push((x, y));
                }
            }
        }
        // A candidate may touch several anchors. Retain its closest anchor
        // distance, and evaluate its resource distance and preview only once.
        let mut candidates = BTreeMap::<CellCoord, u64>::new();
        for &base in context.own() {
            if !work.spend() {
                return None;
            }
            if base.blueprint || !context.has(base, anchor) {
                continue;
            }
            let cells: BTreeSet<_> = footprint(context, base, work)?.into_iter().collect();
            for &base_cell in &cells {
                for (index, (dx, dy)) in DIRECTIONS.into_iter().enumerate() {
                    if !work.spend() {
                        return None;
                    }
                    let Some(adjacent) = offset(base_cell, dx, dy) else {
                        continue;
                    };
                    if cells.contains(&adjacent) {
                        continue;
                    }
                    for &(sx, sy) in &subject_edges[index] {
                        if !work.spend() {
                            return None;
                        }
                        let (Ok(x), Ok(y)) = (
                            i32::try_from(i64::from(adjacent.x) - i64::from(sx)),
                            i32::try_from(i64::from(adjacent.y) - i64::from(sy)),
                        ) else {
                            continue;
                        };
                        let candidate = CellCoord { x, y };
                        let d = distance(candidate, base.cell);
                        if d > u64::from(radius) {
                            continue;
                        }
                        candidates
                            .entry(candidate)
                            .and_modify(|old| *old = (*old).min(d))
                            .or_insert(d);
                    }
                }
            }
        }
        let mut ranked = Vec::with_capacity(candidates.len());
        for (candidate, d) in candidates {
            if !work.spend() {
                return None;
            }
            let mut target_distance = 0;
            if !resources.is_empty() {
                target_distance = u64::MAX;
                for &resource in &resources {
                    if !work.spend() {
                        return None;
                    }
                    target_distance = target_distance.min(distance(candidate, resource));
                }
            }
            ranked.push(((target_distance, d, candidate.y, candidate.x), candidate));
        }
        ranked.sort_unstable_by_key(|&(key, _)| key);
        let mut target = None;
        for (_, candidate) in ranked {
            if !work.spend() {
                return None;
            }
            if context
                .sim
                .preview_blueprint_at_bounded(context.house, unit.id, candidate, &mut work.0)
                .is_ok_and(|preview| preview.valid)
            {
                target = Some(candidate);
                break;
            }
        }
        let Some(target) = target else {
            continue;
        };
        return match operation.phase {
            UiAbilityPhase::Idle => Some(Command::RequestAbility {
                house: context.house,
                caster: unit.id.into(),
                ability,
            }),
            UiAbilityPhase::WaitingTarget => Some(Command::SelectAbilityTarget {
                stage: operation.stage?,
                attempt: operation.attempt?,
                house: context.house,
                caster: unit.id.into(),
                cast: operation.cast?,
                target: AbilityTarget::Cell(target),
            }),
            _ => None,
        };
    }
    None
}

fn open(context: &Context<'_>, cell: CellCoord, ignore: EntityId, work: &mut Work) -> Option<bool> {
    if !work.spend() {
        return None;
    }
    if context
        .map
        .cell(cell)
        .is_none_or(|terrain| !terrain.allows_surface(1))
    {
        return Some(false);
    }
    for group in context.units {
        for &unit in group {
            if !work.spend() {
                return None;
            }
            if unit.blueprint || unit.id == ignore {
                continue;
            }
            if footprint(context, unit, work)?.contains(&cell) {
                return Some(false);
            }
        }
    }
    Some(true)
}

fn rally(
    context: &Context<'_>,
    caster_tag: TagId,
    target_tag: TagId,
    radius: u16,
    work: &mut Work,
) -> Option<Command> {
    for &caster in context.own() {
        if !work.spend() {
            return None;
        }
        if caster.blueprint || !context.has(caster, caster_tag) {
            continue;
        }
        // Match the simulation's rally contract: a spatial owned entity must
        // have at least one mounted ability associated with a queue manager.
        let Some(template) = context.rules.templates().get(caster.template.0 as usize) else {
            continue;
        };
        let mut factory = false;
        for &ability in &template.abilities {
            if !work.spend() {
                return None;
            }
            if context
                .rules
                .abilities
                .get(ability.0 as usize)
                .is_some_and(|def| def.queue_manager.is_some())
            {
                factory = true;
                break;
            }
        }
        if !factory {
            continue;
        }
        let mut best: Option<((u64, i32, i32), CellCoord)> = None;
        for &target in context.own() {
            if !work.spend() {
                return None;
            }
            if target.blueprint || !context.has(target, target_tag) {
                continue;
            }
            for cell in footprint(context, target, work)? {
                for (dx, dy) in DIRECTIONS {
                    let Some(candidate) = offset(cell, dx, dy) else {
                        continue;
                    };
                    if !work.spend() {
                        return None;
                    }
                    let d = distance(target.cell, candidate);
                    if d > u64::from(radius) {
                        continue;
                    }
                    let key = (distance(caster.cell, candidate), candidate.y, candidate.x);
                    if best.is_some_and(|(old, _)| old <= key) {
                        continue;
                    }
                    if open(context, candidate, caster.id, work)? {
                        best = Some((key, candidate));
                    }
                }
            }
        }
        if let Some((_, target)) = best
            && context.sim.factory_rally_point(caster.id) != Some(target)
        {
            return Some(Command::SetRallyPoint {
                house: context.house,
                factories: vec![caster.id],
                target,
            });
        }
    }
    None
}
