// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Commit movement and bounded contact and yield work in frame order.
use super::*;

impl Sim {
    pub(super) fn commit_ground_frame<const TRACE: bool, const OBSERVE: bool>(
        &mut self,
        frame_derived: &mut usize,
        frame_fused: &mut bool,
        observer: &mut dyn crate::FrameObserver,
        stats: &crate::FrameStats,
    ) {
        crate::frame_observer::detail::<OBSERVE>(observer, crate::FramePhase::GroundMotion, stats);
        self.advance_waiting_yields();
        let mut contact_budget = contact::CONTACT_WORK_PER_FRAME;
        let yield_available = super::super::yielding::MAX_YIELD_WORK.saturating_sub(
            self.movement.work.yield_candidate_checks + self.movement.work.yield_modifier_checks,
        );
        let mut forecast_budget = (contact_budget / 2).min(yield_available / 2);
        let before_forecast = forecast_budget;
        self.movement.work.yield_modifier_checks += before_forecast;
        self.pre_scatter_contacts(&mut forecast_budget);
        self.movement.work.yield_modifier_checks -= forecast_budget;
        contact_budget -= before_forecast - forecast_budget;
        let discovery_work = self.plan_motion();
        let mut deltas = std::mem::take(&mut self.movement.deltas);
        crate::frame_observer::detail::<OBSERVE>(
            observer,
            crate::FramePhase::GroundMotionCommit,
            stats,
        );
        for &delta in &deltas {
            self.commit_motion(delta);
        }
        crate::frame_observer::detail::<OBSERVE>(
            observer,
            crate::FramePhase::GroundContacts,
            stats,
        );
        for MotionDelta { entity, action } in deltas.drain(..) {
            if let MotionAction::Contact {
                targets,
                node,
                via_link,
            } = action
            {
                let yield_available = super::super::yielding::MAX_YIELD_WORK.saturating_sub(
                    self.movement.work.yield_candidate_checks
                        + self.movement.work.yield_modifier_checks,
                );
                let allowance = forecast_budget.min(contact_budget / 2).min(yield_available);
                let mut remaining = allowance;
                self.movement.work.yield_modifier_checks += allowance;
                let pending = self.pre_scatter_contact_pending(entity, node, &mut remaining);
                self.movement.work.yield_modifier_checks -= remaining;
                let spent = allowance - remaining;
                forecast_budget -= spent;
                contact_budget -= spent;
                if !pending {
                    self.dispatch_contact_node::<TRACE>(
                        entity,
                        targets,
                        (node, via_link),
                        &mut contact_budget,
                        frame_derived,
                        frame_fused,
                    );
                }
            }
            if let MotionAction::Blocked(Some(YieldRequest {
                from,
                to,
                blocked,
                lookahead,
            })) = action
                && self.movement.active.contains(entity.slot as usize)
                && self.movement.units.get(entity.slot).is_some_and(|unit| {
                    let Some(waypoint) = unit.path.front_step() else {
                        return false;
                    };
                    if waypoint.node.surface != to.surface
                        || (waypoint.via_link
                            && (waypoint.node != to || !self.walks_link(from, to)))
                        || (!waypoint.via_link && from.surface != to.surface)
                        || self.movement.anchors[entity.slot as usize]
                            .as_ref()
                            .and_then(|anchor| anchor.placement)
                            .map(|lease| lease.node())
                            != Some(from)
                    {
                        return false;
                    }
                    let mut next = None;
                    let position = self.entities.positions[entity.slot as usize];
                    straight::trace(
                        position,
                        straight::center(waypoint.node.cell),
                        &mut 1,
                        |a, b| {
                            if a == from.cell {
                                next = Some(b);
                            }
                            false
                        },
                    );
                    next == Some(to.cell)
                })
            {
                // Protect the actual crossed cells and both sides of each diagonal.
                let mut forbidden = [from.cell; 13];
                forbidden[1] = to.cell;
                let mut count = 2;
                if from.cell.x != to.cell.x && from.cell.y != to.cell.y {
                    forbidden[count] = CellCoord {
                        x: from.cell.x,
                        y: to.cell.y,
                    };
                    forbidden[count + 1] = CellCoord {
                        x: to.cell.x,
                        y: from.cell.y,
                    };
                    count += 2;
                }
                for cell in lookahead.into_iter().flatten() {
                    forbidden[count] = cell;
                    count += 1;
                }
                forbidden[..count].sort_unstable();
                self.request_directional_yield(entity, from, to, blocked, &forbidden[..count]);
            }
        }
        self.movement.deltas = deltas;
        self.movement.work.contact_discovery_checks = discovery_work;
        self.movement.work.contact_dispatch_checks =
            contact::CONTACT_WORK_PER_FRAME - contact_budget;
        self.movement.work.contact_checks = self.movement.work.contact_discovery_checks
            + self.movement.work.contact_dispatch_checks;
    }
}
