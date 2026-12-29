// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Transient group behavior lives entirely in the commander. No team
//! property is installed on a simulation entity or read by replay.
use super::*;

#[derive(Clone, Copy, Debug)]
pub(in crate::session::ai) enum Reaction {
    None,
    Any,
    Leader(usize),
}

#[derive(Clone, Copy, Debug)]
pub(in crate::session::ai) struct Spacing {
    pub air_move: u32,
    pub normal: u32,
    pub relaxed: u32,
    pub scale: Option<(usize, u32)>,
    pub excluded: Option<usize>,
}

#[derive(Default)]
pub(super) struct Formation {
    pub(super) recalled: bool,
    rally: Option<CellCoord>,
    next: u64,
}

pub(super) enum Response {
    Continue(CellCoord),
    Reassemble(Option<Command>),
}

impl Team {
    pub(super) fn guard(&self, c: &Context<'_>, mut ids: Vec<EntityId>) -> Option<Command> {
        ids.retain(|&id| c.sim.can_guard_post(c.house, id));
        (!ids.is_empty()).then_some(Command::Guard {
            house: c.house,
            entities: ids,
            target: None,
            retaliate: !self.ignore_diversions,
        })
    }

    pub(super) fn engage_in_transit(&self) -> bool {
        self.engage && !self.ignore_diversions
    }
}

impl Director {
    pub(in crate::session::ai) fn observe_impacts(
        &mut self,
        p: &Policy,
        sim: &Sim,
        impacts: impl Iterator<Item = (EntityId, Option<EntityId>)>,
    ) {
        let mut hits = impacts.peekable();
        if hits.peek().is_none() {
            return;
        }
        let mut owners = BTreeMap::new();
        for (index, m) in self.active.iter().enumerate() {
            if !m.done && !m.protected && !p.library.teams[m.team].ignore_diversions {
                owners.extend(m.members().map(|id| (id, index)));
            }
        }
        for (victim, source) in hits {
            if let Some(loss) = &p.fallback {
                self.loss.observe(sim, loss, victim);
            }
            let Some(&index) = owners.get(&victim) else {
                continue;
            };
            let m = &mut self.active[index];
            // Departure, not instantaneous velocity, controls this branch.
            if !m.started
                || !source.is_some_and(|id| m.target == Some(id) || owners.get(&id) == Some(&index))
            {
                m.formation.recalled = true;
            }
        }
    }
}

const CELL: i64 = 256;
#[derive(Clone, Copy)]
struct Point(i64, i64, i64);

impl Point {
    fn pose(p: engine_sim::SpatialPose) -> Self {
        Self(
            p.position.x.to_bits() >> 24,
            p.position.y.to_bits() >> 24,
            p.z.to_bits() >> 24,
        )
    }
    fn planar(self, other: Self) -> i128 {
        i128::from(self.0 - other.0).pow(2) + i128::from(self.1 - other.1).pow(2)
    }
    fn outside(self, other: Self, radius: u32) -> bool {
        // Truncated integer length > radius, without a square root.
        self.planar(other) + i128::from(self.2 - other.2).pow(2) >= (i128::from(radius) + 1).pow(2)
    }
}

pub(super) fn distance_sq(a: engine_sim::SpatialPose, b: engine_sim::SpatialPose) -> u128 {
    let a = Point::pose(a);
    let b = Point::pose(b);
    (a.planar(b) + i128::from(a.2 - b.2).pow(2)) as u128
}

impl Spacing {
    fn radius(self, relaxed: bool) -> u32 {
        if relaxed { self.relaxed } else { self.normal }
    }

    /// A script's stand-off is measured against the objective. Final
    /// convergence is measured against the actual destination on the terrain.
    pub(super) fn arrived(
        self,
        c: &Context<'_>,
        ids: &[EntityId],
        dest: CellCoord,
        relaxed: bool,
        stand_off: u32,
    ) -> bool {
        use engine_math::SimFixed;
        let middle = |v: i32| SimFixed::from_bits((i64::from(v) << 32) + (1 << 31));
        let position = engine_sim::Position {
            x: middle(dest.x),
            y: middle(dest.y),
        };
        let Some(pose) = c.sim.surface_target_pose(engine_sim::SurfaceTarget {
            node: engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(0),
                cell: dest,
            },
            position,
        }) else {
            return false;
        };
        let goal = Point::pose(pose);
        ids.iter().all(|&id| {
            c.sim.spatial_pose(id).is_some_and(|v| {
                let scale = if v.layer == engine_sim::Layer::Air {
                    self.air_move
                } else {
                    1
                };
                let radius = (self.radius(relaxed) * scale).max(stand_off * CELL as u32);
                !Point::pose(v).outside(goal, radius)
            }) && (stand_off > 0 && relaxed || c.sim.movement_status(id).is_none_or(|s| s.ready))
        })
    }
}

impl Mission {
    pub(super) fn coordinate(
        &mut self,
        def: &Team,
        p: &Policy,
        c: &Context<'_>,
        ids: &[EntityId],
        w: &mut Work,
    ) -> Option<Response> {
        let first = *ids.first()?;
        let tags = |set: Option<usize>| set.map_or(&[][..], |n| p.library.targets[n].as_slice());
        let group = tags(def.cohesion.map(|v| v.group));
        let except = tags(p.spacing.excluded);
        let scaled = tags(p.spacing.scale.map(|v| v.0));
        let has = |id, list: &[TagId]| {
            list.iter()
                .any(|&tag| c.sim.has_tag(ScopeTarget::Entity(id), tag))
        };
        let leader = match def.regroup {
            Reaction::Leader(set) => tags(Some(set)),
            _ => &[],
        };
        if !w.reserve(
            leader.len()
                + ids
                    .len()
                    .saturating_mul(group.len() + except.len() + scaled.len() + 1),
        ) {
            return None;
        }
        let hit = self.formation.recalled
            && (!self.started
                || match def.regroup {
                    Reaction::None => false,
                    Reaction::Any => true,
                    Reaction::Leader(_) => has(first, leader),
                });
        let relaxed = matches!(
            def.steps.get(self.pc),
            Some(Step::Approach(_, _, _, _, true))
        );
        let radius = p.spacing.radius(relaxed);
        let goal = self.destination.map(|v| {
            Point(
                i64::from(v.x) * CELL + CELL / 2,
                i64::from(v.y) * CELL + CELL / 2,
                0,
            )
        });
        let mut closest = None;
        let mut best = i128::MAX;
        let mut sum = (0i128, 0i128, 0i128);
        let mut positions = Vec::with_capacity(ids.len());
        for &id in ids {
            let pose = c.sim.spatial_pose(id)?;
            let pt = Point::pose(pose);
            let slow = has(id, group);
            let weight = def
                .cohesion
                .filter(|_| slow)
                .map_or(1, |v| i128::from(v.weight));
            sum.0 += i128::from(pt.0) * weight;
            sum.1 += i128::from(pt.1) * weight;
            sum.2 += weight;
            let d = goal.map_or(0, |v| pt.planar(v));
            if d < best && !has(id, except) {
                best = d;
                closest = Some((id, pose));
            }
            let scale = p
                .spacing
                .scale
                .filter(|_| has(id, scaled))
                .map_or(1, |v| v.1);
            let divisor = def.cohesion.filter(|_| !slow).map_or(1, |v| v.divisor);
            positions.push((id, pt, radius * scale / divisor));
        }
        let (anchor, pose) = closest.unwrap_or((first, c.sim.spatial_pose(first)?));
        let center = CellCoord {
            x: sum.0.div_euclid(sum.2 * i128::from(CELL)) as i32,
            y: sum.1.div_euclid(sum.2 * i128::from(CELL)) as i32,
        };
        let zone = c
            .sim
            .ground_cell_pose(c.house, anchor, center)
            .filter(|_| c.map.is_playable(center) == Some(true))
            .unwrap_or(pose);
        let at = zone.position.cell_floor();
        // Target selection starts at the leader. The weighted zone is for
        // regrouping, never an alternative search origin.
        let origin = c.sim.position(first)?.cell_floor();
        let f = &mut self.formation;
        f.recalled = false;
        if !hit
            && f.rally.is_none()
            && (def.cohesion.is_none()
                || !matches!(
                    def.steps.get(self.pc),
                    Some(Step::Approach(..) | Step::Attack(..))
                ))
        {
            return Some(Response::Continue(origin));
        }
        let lag = !hit && self.destination.is_some() && f.rally.is_none();
        let (target, point) = if let Some(last) = f.rally.filter(|_| !hit) {
            (
                last,
                Point::pose(
                    c.sim
                        .ground_cell_pose(c.house, anchor, last)
                        .unwrap_or(pose),
                ),
            )
        } else if lag {
            (pose.position.cell_floor(), Point::pose(pose))
        } else {
            (at, Point::pose(zone))
        };
        let movers: Vec<_> = positions
            .iter()
            .filter_map(|&(id, pos, leash)| {
                pos.outside(point, if hit { radius } else { leash })
                    .then_some(id)
            })
            .collect();
        if movers.is_empty() {
            f.rally = None;
            if hit {
                return Some(Response::Reassemble(def.guard(c, ids.to_vec())));
            }
            return Some(Response::Continue(origin));
        }
        f.rally = Some(target);
        if !hit
            && (c.frame < f.next
                || movers
                    .iter()
                    .any(|&id| c.sim.movement_status(id).is_some_and(|s| !s.ready)))
        {
            return Some(Response::Reassemble(None));
        }
        f.next = c.frame.saturating_add(p.retry);
        Some(Response::Reassemble(Some(tactics::team_move(
            c.house,
            movers,
            target,
            false,
            def.avoidance,
        ))))
    }
}

#[test]
fn m11_l3_integer_distance_uses_subcells_diagonals_and_height() {
    let origin = Point(0, 0, 0);
    assert!(!origin.outside(Point(512, 30, 0), 512));
    assert!(origin.outside(Point(512, 33, 0), 512));
    assert!(origin.outside(Point(400, 400, 0), 512));
    assert!(origin.outside(Point(0, 0, 513), 512));
}
