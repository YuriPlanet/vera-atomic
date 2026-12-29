// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Application-side team and targeted-ability planning.

use std::collections::BTreeSet;

use engine_map::CellCoord;
use engine_schema::{AbilityId, LocomotorMode, TagId};
use engine_sim::{AbilityTarget, Command, EntityId, HouseId, UiAbilityPhase};

use super::config::{Aim, Order};
use super::{Context, Unit, Work};

#[derive(Default)]
pub(super) struct Tactics {
    team: Option<Team>,
    last_cast_target: Option<EntityId>,
}

struct Team {
    members: Vec<EntityId>,
    positions: Vec<CellCoord>,
    progress_frame: u64,
    phase: Phase,
    attempts: u64,
    progressed: bool,
    target_health: Option<i64>,
}

#[derive(Clone, Copy)]
enum Phase {
    Rally(CellCoord),
    Attack(EntityId),
    Engage(EntityId),
    Waiting,
}

impl Tactics {
    pub(super) fn members(&self) -> &[EntityId] {
        self.team
            .as_ref()
            .map_or(&[], |team| team.members.as_slice())
    }

    pub(super) fn plan(
        &mut self,
        context: &Context<'_>,
        order: &Order,
        work: &mut Work,
    ) -> Option<Command> {
        match order {
            Order::Team {
                members,
                rally,
                target,
                replan,
                threat_avoidance_coefficient,
            } => self.team(
                context,
                members,
                *rally,
                *target,
                (*replan, *threat_avoidance_coefficient),
                work,
            ),
            Order::Cast {
                caster,
                ability,
                target,
                aim,
            } => self.cast(context, *caster, *ability, *target, *aim, work),
            _ => None,
        }
    }

    fn team(
        &mut self,
        context: &Context<'_>,
        requirements: &[(TagId, u16)],
        rally: TagId,
        target_tag: TagId,
        navigation: (u64, Option<std::num::NonZeroU32>),
        work: &mut Work,
    ) -> Option<Command> {
        let (replan, coefficient) = navigation;
        if self.team.is_none() {
            let members = recruit(context, requirements, work)?;
            let anchor = own_anchor(context, rally, work)?;
            let destination = approach(context, anchor, members[0].cell, 0, work)?;
            let ids: Vec<_> = members.iter().map(|unit| unit.id).collect();
            self.team = Some(Team {
                positions: members.iter().map(|unit| unit.cell).collect(),
                members: ids.clone(),
                progress_frame: context.frame,
                phase: Phase::Rally(destination),
                attempts: 0,
                progressed: false,
                target_health: None,
            });
            return Some(team_move(
                context.house,
                ids,
                destination,
                false,
                coefficient,
            ));
        }

        let team = self.team.as_mut()?;
        let mut ids = Vec::with_capacity(team.members.len());
        let mut positions = Vec::with_capacity(team.members.len());
        let mut ready = true;
        for &id in &team.members {
            if !work.spend() {
                return None;
            }
            if context.sim.owner(id) != Some(context.house) {
                continue;
            }
            let Some(position) = context.sim.position(id) else {
                continue;
            };
            let Some(status) = context.sim.movement_status(id) else {
                continue;
            };
            ids.push(id);
            positions.push(position.cell_floor());
            ready &= status.ready;
        }
        if ids.is_empty() {
            self.team = None;
            return None;
        }
        let lost = ids.len() != team.members.len();
        if positions != team.positions {
            team.progressed = true;
        }
        if lost || positions != team.positions {
            team.progress_frame = context.frame;
            team.positions = positions;
            team.members = ids;
        }
        let target_alive = match team.phase {
            Phase::Rally(_) | Phase::Waiting => false,
            Phase::Attack(id) | Phase::Engage(id) => {
                context
                    .sim
                    .visibility_access(context.house, id, &mut work.0)
                    .is_ok_and(|a| a.visible && a.identified)
                    && context
                        .sim
                        .owner(id)
                        .is_some_and(|house| context.hostile(house))
                    && context
                        .sim
                        .has_tag(engine_sim::ScopeTarget::Entity(id), target_tag)
            }
        };
        let mut damaging_target = false;
        if target_alive && let Phase::Attack(id) | Phase::Engage(id) = team.phase {
            let health = context.sim.health(id).map(|(current, _)| current);
            damaging_target = health
                .zip(team.target_health)
                .is_some_and(|(now, old)| now < old);
            if damaging_target {
                team.progress_frame = context.frame;
            }
            team.target_health = health;
        }
        let stalled = context.frame.saturating_sub(team.progress_frame) >= replan;
        if let Phase::Attack(id) = team.phase
            && target_alive
            && (ready || damaging_target)
            && !lost
        {
            team.phase = Phase::Engage(id);
            team.progress_frame = context.frame;
            return Some(Command::Attack {
                house: context.house,
                entities: team.members.clone(),
                target: id,
            });
        }
        if matches!(team.phase, Phase::Attack(_) | Phase::Engage(_))
            && target_alive
            && !lost
            && !stalled
        {
            return None;
        }
        if let Phase::Rally(destination) = team.phase {
            // Formation assigns nearby cells, not necessarily the exact anchor.
            let radius = (team.members.len().isqrt() as i64).saturating_add(3);
            let gathered = ready
                && (team.progressed
                    || team.positions.iter().all(|cell| {
                        (i64::from(cell.x) - i64::from(destination.x)).abs()
                            + (i64::from(cell.y) - i64::from(destination.y)).abs()
                            <= radius * 2
                    }));
            if !gathered {
                if !stalled {
                    return None;
                }
                let anchor = own_anchor(context, rally, work)?;
                let attempt = team.attempts.saturating_add(1);
                let destination = approach(context, anchor, team.positions[0], attempt, work)?;
                team.phase = Phase::Rally(destination);
                team.attempts = attempt;
                team.progress_frame = context.frame;
                team.progressed = false;
                return Some(team_move(
                    context.house,
                    team.members.clone(),
                    destination,
                    false,
                    coefficient,
                ));
            }
        }
        let Some(target) = hostile_target(context, target_tag, None, work) else {
            if matches!(team.phase, Phase::Attack(_) | Phase::Engage(_))
                && !target_alive
                && work.0 > 0
            {
                team.phase = Phase::Waiting;
                team.progress_frame = context.frame;
                return Some(Command::Guard {
                    retaliate: true,
                    house: context.house,
                    entities: team.members.clone(),
                    target: None,
                });
            }
            return None;
        };
        let attempt = if stalled {
            team.attempts.saturating_add(1)
        } else {
            0
        };
        let destination = approach(context, target, team.positions[0], attempt, work)?;
        team.phase = Phase::Attack(target.id);
        team.target_health = context.sim.health(target.id).map(|(current, _)| current);
        team.progress_frame = context.frame;
        team.attempts = attempt;
        Some(team_move(
            context.house,
            team.members.clone(),
            destination,
            true,
            coefficient,
        ))
    }

    fn cast(
        &mut self,
        context: &Context<'_>,
        caster_tag: TagId,
        ability: AbilityId,
        target_tag: TagId,
        aim: Aim,
        work: &mut Work,
    ) -> Option<Command> {
        // Finish existing casts before starting another caster's charge.
        for waiting in [true, false] {
            for &caster in context.own() {
                if !work.spend() {
                    return None;
                }
                if caster.blueprint || !context.has(caster, caster_tag) {
                    continue;
                }
                let Some(state) = context.mounted(caster, ability, work) else {
                    continue;
                };
                if waiting
                    && state.phase == UiAbilityPhase::WaitingTarget
                    && context.owns_cast(caster.id, state.cast)
                {
                    let cast = state.cast?;
                    let target = hostile_target(context, target_tag, self.last_cast_target, work)?;
                    self.last_cast_target = Some(target.id);
                    let target = match aim {
                        Aim::Cell => AbilityTarget::Cell(target.cell),
                        Aim::Entity => AbilityTarget::Entity(target.id),
                    };
                    return Some(Command::SelectAbilityTarget {
                        stage: state.stage?,
                        attempt: state.attempt?,
                        house: context.house,
                        caster: caster.id.into(),
                        cast,
                        target,
                    });
                }
                if !waiting
                    && context.may_start
                    && state.phase == UiAbilityPhase::Idle
                    && !state.busy
                    && state.upfront_affordable
                {
                    hostile_target(context, target_tag, None, work)?;
                    return Some(Command::RequestAbility {
                        house: context.house,
                        caster: caster.id.into(),
                        ability,
                    });
                }
            }
        }
        None
    }
}

pub(super) fn team_move(
    house: HouseId,
    entities: Vec<EntityId>,
    target: CellCoord,
    attack_move: bool,
    coefficient: Option<std::num::NonZeroU32>,
) -> Command {
    if let Some(coefficient) = coefficient {
        Command::MoveWithThreatAvoidance {
            house,
            entities,
            target,
            append: false,
            attack_move,
            coefficient,
        }
    } else if attack_move {
        Command::AttackMove {
            house,
            entities,
            target,
            append: false,
        }
    } else {
        Command::Move {
            house,
            entities,
            target,
            append: false,
        }
    }
}

fn recruit(
    context: &Context<'_>,
    requirements: &[(TagId, u16)],
    work: &mut Work,
) -> Option<Vec<Unit>> {
    let mut result: Vec<Unit> = Vec::new();
    let mut selected = BTreeSet::new();
    for &(tag, count) in requirements {
        let mut found = 0;
        for &unit in context.own() {
            if !work.spend() {
                return None;
            }
            if unit.blueprint
                || context.sim.exit_tethered(unit.id)
                || !context.has(unit, tag)
                || selected.contains(&unit.id)
                || context.claimed.binary_search(&unit.id).is_ok()
                || !context
                    .sim
                    .movement_status(unit.id)
                    .is_some_and(|status| status.ready)
            {
                continue;
            }
            let def = context.rules.templates().get(unit.template.0 as usize)?;
            let mode = def
                .locomotor
                .and_then(|id| context.rules.locomotors.get(id.0 as usize))
                .and_then(|def| def.mode);
            if !matches!(mode, Some(LocomotorMode::Ground)) {
                continue;
            }
            selected.insert(unit.id);
            result.push(unit);
            found += 1;
            if found == count {
                break;
            }
        }
        if found != count {
            return None;
        }
    }
    (!result.is_empty()).then_some(result)
}

fn own_anchor(context: &Context<'_>, tag: TagId, work: &mut Work) -> Option<Unit> {
    for &unit in context.own() {
        if !work.spend() {
            return None;
        }
        if !unit.blueprint && context.has(unit, tag) {
            return Some(unit);
        }
    }
    None
}

fn hostile_target(
    context: &Context<'_>,
    tag: TagId,
    after: Option<EntityId>,
    work: &mut Work,
) -> Option<Unit> {
    let mut first: Option<Unit> = None;
    let mut seen_previous = false;
    for (index, units) in context.units.iter().enumerate() {
        if !context.hostile(HouseId(index as u32)) {
            continue;
        }
        for &unit in units {
            if !work.spend() {
                return None;
            }
            if unit.blueprint || !context.has(unit, tag) {
                continue;
            }
            if after.is_none() {
                return Some(unit);
            }
            if first.is_none() {
                first = Some(unit);
            }
            if seen_previous {
                return Some(unit);
            }
            seen_previous = after == Some(unit.id);
        }
    }
    first
}

/// Pick a passable cell around the anchor's complete footprint, preferring the
/// near side. Occupancy is a snapshot; the simulation remains authoritative.
pub(super) fn approach(
    context: &Context<'_>,
    anchor: Unit,
    from: CellCoord,
    attempt: u64,
    work: &mut Work,
) -> Option<CellCoord> {
    approach_for(context, anchor, from, attempt, work, None)
}

pub(super) fn approach_for(
    context: &Context<'_>,
    anchor: Unit,
    from: CellCoord,
    attempt: u64,
    work: &mut Work,
    mover: Option<EntityId>,
) -> Option<CellCoord> {
    let mut occupied = BTreeSet::new();
    for units in context.units {
        for &unit in units {
            if !work.spend() {
                return None;
            }
            if unit.blueprint {
                continue;
            }
            let def = context.rules.templates().get(unit.template.0 as usize)?;
            if def.footprint.is_empty() {
                occupied.insert(unit.cell);
            } else {
                for &(x, y) in &def.footprint {
                    if !work.spend() {
                        return None;
                    }
                    if let (Some(x), Some(y)) =
                        (unit.cell.x.checked_add(x), unit.cell.y.checked_add(y))
                    {
                        occupied.insert(CellCoord { x, y });
                    }
                }
            }
        }
    }
    let footprint = &context
        .rules
        .templates()
        .get(anchor.template.0 as usize)?
        .footprint;
    let (mut min_x, mut max_x, mut min_y, mut max_y) =
        (anchor.cell.x, anchor.cell.x, anchor.cell.y, anchor.cell.y);
    for &(dx, dy) in footprint {
        if !work.spend() {
            return None;
        }
        let x = anchor.cell.x.checked_add(dx)?;
        let y = anchor.cell.y.checked_add(dy)?;
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    let bounds = context.map.bounds()?;
    let end_x = bounds.min().x.checked_add(bounds.width() as i32 - 1)?;
    let end_y = bounds.min().y.checked_add(bounds.height() as i32 - 1)?;
    for radius in 1i32..=16 {
        let left = min_x.saturating_sub(radius).max(bounds.min().x);
        let right = max_x.saturating_add(radius).min(end_x);
        let top = min_y.saturating_sub(radius).max(bounds.min().y);
        let bottom = max_y.saturating_add(radius).min(end_y);
        let mut best: Option<(i64, CellCoord)> = None;
        let horizontal =
            (left..=right).flat_map(|x| [CellCoord { x, y: top }, CellCoord { x, y: bottom }]);
        let vertical = (top.saturating_add(1)..bottom)
            .flat_map(|y| [CellCoord { x: left, y }, CellCoord { x: right, y }]);
        for cell in horizontal.chain(vertical) {
            if !work.spend() {
                return None;
            }
            if occupied.contains(&cell)
                || mover.is_some_and(|id| {
                    context
                        .sim
                        .ground_cell_pose(context.house, id, cell)
                        .is_none()
                })
                || context.map.is_playable(cell) == Some(false)
                || mover.is_none()
                    && !context
                        .map
                        .cell(cell)
                        .is_some_and(|tile| tile.allows_surface(1))
            {
                continue;
            }
            let distance = match attempt % 5 {
                0 => {
                    (i64::from(cell.x) - i64::from(from.x)).abs()
                        + (i64::from(cell.y) - i64::from(from.y)).abs()
                }
                1 => i64::from(cell.x),
                2 => -i64::from(cell.x),
                3 => i64::from(cell.y),
                _ => -i64::from(cell.y),
            };
            if best.is_none_or(|(old, _)| distance < old) {
                best = Some((distance, cell));
            }
        }
        if let Some((_, cell)) = best {
            return Some(cell);
        }
    }
    None
}

#[cfg(test)]
mod threat_tests {
    use super::*;
    use std::num::NonZeroU32;

    #[test]
    fn team_movement_emits_ordinary_or_weighted_commands() {
        let house = HouseId(1);
        let target = CellCoord { x: 3, y: 4 };
        for attack_move in [false, true] {
            let ordinary = team_move(house, vec![], target, attack_move, None);
            assert_eq!(
                ordinary,
                if attack_move {
                    Command::AttackMove {
                        house,
                        entities: vec![],
                        target,
                        append: false,
                    }
                } else {
                    Command::Move {
                        house,
                        entities: vec![],
                        target,
                        append: false,
                    }
                }
            );
            let coefficient = NonZeroU32::new(9).unwrap();
            assert_eq!(
                team_move(house, vec![], target, attack_move, Some(coefficient)),
                Command::MoveWithThreatAvoidance {
                    house,
                    entities: vec![],
                    target,
                    append: false,
                    attack_move,
                    coefficient
                }
            );
        }
    }
}
