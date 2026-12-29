// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Validate formation members and authored destination occupancy.
use super::*;

pub(super) struct FormationAdmission {
    pub(super) direct_contact: Option<CellCoord>,
    pub(super) profiles: Vec<engine_schema::LocomotorId>,
    pub(super) target_blocked: Vec<Vec<bool>>,
    pub(super) entry_checks: usize,
}

impl Sim {
    pub(super) fn single_formation_order(
        &self,
        entity: SlotHandle,
        points: Vec<CellCoord>,
        kind: OrderKind,
        surface: Option<engine_map::SurfaceId>,
    ) -> PlannedOrder {
        let armed = self
            .weapons
            .template_has_weapon(self.entities.templates[entity.slot as usize]);
        let kind = if kind == OrderKind::AttackMove && !armed {
            OrderKind::Move
        } else {
            kind
        };
        PlannedOrder {
            entity,
            points,
            kind,
            surface,
        }
    }

    pub(super) fn validate_formation_members(
        &mut self,
        map: &StaticMap,
        house: HouseId,
        entities: &[SlotHandle],
        points: &[CellCoord],
        append: bool,
    ) -> Option<Vec<SlotHandle>> {
        if house.0 as usize >= self.houses.len()
            || entities.is_empty()
            || points.is_empty()
            || points.len() > MAX_WAYPOINTS
            || points.iter().any(|&point| map.cell(point).is_none())
        {
            self.reject_move();
            return None;
        }
        let mut source = entities.to_vec();
        source.sort_unstable();
        if source.windows(2).any(|pair| pair[0] == pair[1])
            || source.iter().any(|&entity| {
                if !self.movement_actor_valid_on_surface(house, entity) {
                    return true;
                }
                let queued = self.movement.units.get(entity.slot).map_or(0, |unit| {
                    unit.orders
                        .iter()
                        .filter(|order| {
                            matches!(
                                order.kind,
                                OrderKind::Move
                                    | OrderKind::Patrol
                                    | OrderKind::AttackMove
                                    | OrderKind::Guard
                                    | OrderKind::Sentry
                            )
                        })
                        .map(|order| order.points.len())
                        .sum::<usize>()
                });
                append && queued + points.len() > MAX_WAYPOINTS
            })
        {
            self.reject_move();
            return None;
        }
        Some(source)
    }

    pub(super) fn formation_admission(
        &mut self,
        members: &[SlotHandle],
        points: &[CellCoord],
        kind: OrderKind,
    ) -> Option<FormationAdmission> {
        // A single explicit Move may aim at an eligible occupant. The normal
        // contact transaction still decides whether that cell can be entered.
        let mut contact_checks = 0;
        let direct_contact = if members.len() == 1
            && points.len() == 1
            && kind == OrderKind::Move
            && self
                .actual_ground_occupants(points[0])
                .iter()
                .any(Option::is_some)
        {
            let mut remaining = FORMATION_LIMIT;
            let candidate = self.contact_candidates(members[0], points[0], &mut remaining);
            contact_checks = FORMATION_LIMIT - remaining;
            match candidate {
                Ok(targets) => targets.map(|_| points[0]),
                Err(()) => {
                    self.movement.work.candidate_checks += contact_checks;
                    self.movement.diagnostics.push(MovementDiagnostic {
                        frame: self.frame,
                        entity: None,
                        kind: MovementDiagnosticKind::FormationBudget,
                    });
                    return None;
                }
            }
        } else {
            None
        };
        let profiles: Vec<_> = members
            .iter()
            .map(|&entity| {
                self.effective_ground_locomotor(entity)
                    .ok()
                    .flatten()
                    .expect("validated actor")
            })
            .collect();
        // Check authored targets with the same hard/soft occupancy rules as
        // the path runner, excluding members of this formation.
        let mut target_blocked = vec![vec![false; members.len()]; points.len()];
        let mut target_budget = FORMATION_LIMIT.saturating_sub(contact_checks);
        let mut target_checks = 0;
        for (point_index, &point) in points.iter().enumerate() {
            for (member_index, (&entity, &id)) in members.iter().zip(&profiles).enumerate() {
                let locomotor = &self.rules.locomotors[id.0 as usize];
                let profile = crate::search::SearchProfile {
                    surfaces: locomotor.surfaces.0,
                    corner_mode: self.rules.pathfinding.corner_mode,
                    speed_by_land: &locomotor.speed_by_land,
                    nav_clearance: locomotor.nav_clearance,
                };
                let context = crate::motion::movement::path_cost::PathCostContext {
                    mover: entity,
                    profile: &profile,
                    nonexclusive: self.nonexclusive_entity(entity),
                    urgency: 0,
                    access: self.ground_access(entity),
                    excluded: members,
                };
                match self.path_goal_blocked(
                    &context,
                    point,
                    &mut target_budget,
                    &mut target_checks,
                ) {
                    Ok(blocked) => target_blocked[point_index][member_index] = blocked,
                    Err(_) => {
                        self.movement.work.path_cost_checks += target_checks;
                        self.movement.diagnostics.push(MovementDiagnostic {
                            frame: self.frame,
                            entity: None,
                            kind: MovementDiagnosticKind::FormationBudget,
                        });
                        return None;
                    }
                }
            }
        }
        self.movement.work.path_cost_checks += target_checks;
        let entry_checks = FORMATION_LIMIT - target_budget;
        Some(FormationAdmission {
            direct_contact,
            profiles,
            target_blocked,
            entry_checks,
        })
    }

    pub(super) fn sort_formation_members(
        &self,
        source: &mut [SlotHandle],
    ) -> (CellCoord, Vec<CellCoord>) {
        let source_cell = |entity: SlotHandle| {
            self.movement.anchors[entity.slot as usize]
                .as_ref()
                .expect("validated anchor")
                .cell()
                .expect("validated cell")
        };
        let (sum_x, sum_y) = source.iter().fold((0_i128, 0_i128), |(x, y), &entity| {
            let cell = source_cell(entity);
            (x + i128::from(cell.x), y + i128::from(cell.y))
        });
        let count = source.len() as i128;
        let &anchor_entity = source
            .iter()
            .min_by_key(|&&entity| {
                let cell = source_cell(entity);
                let dx = i128::from(cell.x) * count - sum_x;
                let dy = i128::from(cell.y) * count - sum_y;
                (dx * dx + dy * dy, cell.y, cell.x, entity)
            })
            .expect("nonempty validated formation");
        let anchor = source_cell(anchor_entity);
        source.sort_unstable_by_key(|&entity| {
            let cell = source_cell(entity);
            let dx = i128::from(cell.x) - i128::from(anchor.x);
            let dy = i128::from(cell.y) - i128::from(anchor.y);
            (dx * dx + dy * dy, cell.y, cell.x, entity)
        });
        (anchor, source.iter().copied().map(source_cell).collect())
    }
}
