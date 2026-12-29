// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared bounded area filtering and deterministic candidate ranking.

use crate::CastActor;
use std::collections::BinaryHeap;

use engine_map::{SurfaceId, SurfaceNode};
use engine_schema::{AreaLayer, AreaSort, AreaSurfaceSource, Relation, SearchAreaDef};

use super::{
    Layer, Position, Rules, Sim, SlotHandle, SlotTarget, SpatialPose, events::Event, spatial,
    target_filter,
};

pub(crate) const MAX_RADIUS: i64 = 64 << 32;
const MAX_TARGETS: u16 = 256;

pub(crate) fn supported(rules: &Rules, area: SearchAreaDef) -> bool {
    (0..=MAX_RADIUS).contains(&area.radius)
        && match area.shape {
            engine_schema::AreaShape::Cone { cos_half_angle } => {
                (0..=1_i64 << 32).contains(&cos_half_angle)
            }
            engine_schema::AreaShape::Line { half_width, .. } => {
                (0..=MAX_RADIUS).contains(&half_width)
            }
            _ => true,
        }
        && (1..=MAX_TARGETS).contains(&area.max_targets)
        && area
            .index_tag
            .is_none_or(|tag| (tag.0 as usize) < rules.tag_count())
        && area
            .target_filter
            .is_none_or(|filter| target_filter::supported(rules, filter))
        && (area.surface_source == AreaSurfaceSource::Fixed
            || (area.surface_id.is_none()
                && area.layer.is_none_or(|value| value == AreaLayer::Ground)))
        && match (area.sort_mode, area.priority_profile) {
            (AreaSort::HighestPriority, Some(id)) => rules
                .area_priorities
                .get(id as usize)
                .is_some_and(|profile| {
                    profile
                        .templates
                        .iter()
                        .all(|(id, _)| (id.0 as usize) < rules.templates().len())
                        && profile
                            .tags
                            .iter()
                            .all(|(id, _)| (id.0 as usize) < rules.tag_count())
                }),
            (AreaSort::HighestPriority, None) => false,
            (_, None) => true,
            (_, Some(_)) => false,
        }
}

pub(crate) fn layer(value: AreaLayer) -> Layer {
    match value {
        AreaLayer::Ground => Layer::Ground,
        AreaLayer::Air => Layer::Air,
        AreaLayer::Subterranean => Layer::Subterranean,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct AreaMatch {
    rank: i128,
    tie_distance: i128,
    pub(crate) entity: SlotHandle,
    pub(crate) distance_squared: i128,
}

impl Sim {
    pub(crate) fn area_geometry(
        &self,
        origin: impl Into<CastActor>,
        pose: SpatialPose,
        event: Event,
        area: SearchAreaDef,
    ) -> Result<spatial::SearchArea, ()> {
        let direction = if matches!(
            area.shape,
            engine_schema::AreaShape::Cone { .. } | engine_schema::AreaShape::Line { .. }
        ) {
            let target = event
                .target_surface
                .map(|target| target.position)
                .or_else(|| event.target_cell.map(Position::at_cell_center))
                .or_else(|| event.target.and_then(|target| self.position_slot(target)));
            let caster = match event.subject {
                SlotTarget::Entity(e) if self.is_alive_slot(e) => Some(e),
                _ => origin.into().entity(),
            };
            Some(
                target
                    .and_then(|point| spatial::Direction::between(pose.position, point))
                    .or_else(|| {
                        caster
                            .and_then(|e| self.facing_slot(e))
                            .map(spatial::Direction::facing)
                    })
                    .ok_or(())?,
            )
        } else {
            None
        };
        spatial::SearchArea::directed(pose, area.radius, area.shape, direction)
    }
    pub(crate) fn visit_area_matches_at(
        &self,
        origin_pose: (impl Into<CastActor>, SpatialPose),
        event: Event,
        area: SearchAreaDef,
        mode: (Option<Relation>, bool),
        budget: &mut usize,
        mut visit: impl FnMut(AreaMatch, Event, SpatialPose, &mut usize) -> Result<(), ()>,
    ) -> Result<(), ()> {
        let (default_relation, weapon_footprints) = mode;
        let (origin, pose) = origin_pose;
        let origin = origin.into();
        let geometry = self.area_geometry(origin, pose, event, area)?;
        let contact_source = area.surface_source != AreaSurfaceSource::Fixed;
        let contact_domain = if contact_source {
            let anchor = if area.surface_source == AreaSurfaceSource::Support {
                self.support_below(pose, budget)?
                    .and_then(|(node, _)| Some((self.map.as_deref()?, node)))
            } else {
                self.map.as_deref().and_then(|map| {
                    let start = event
                        .target_surface
                        .filter(|target| {
                            pose.layer != Layer::Ground
                                || (target.node.cell == pose.position.cell_floor()
                                    && target.node.surface.0 == pose.surface_id)
                        })
                        .map(|target| target.node)
                        .or_else(|| {
                            (pose.layer == Layer::Ground).then(|| SurfaceNode {
                                surface: SurfaceId(pose.surface_id),
                                cell: pose.position.cell_floor(),
                            })
                        })?;
                    map.surface_cell(start)?;
                    Some((map, start))
                })
            };
            match anchor {
                Some((map, start)) => Some(spatial::local_domain(
                    map,
                    &self.surface_passability,
                    geometry,
                    start,
                    budget,
                )?),
                None => None,
            }
        } else {
            None
        };
        let contact_allowed =
            |target: SlotHandle, candidate: SpatialPose, budget: &mut usize| -> Result<bool, ()> {
                if !contact_source {
                    return Ok(true);
                }
                let Some(domain) = contact_domain
                    .as_ref()
                    .filter(|_| candidate.layer == Layer::Ground)
                else {
                    return Ok(false);
                };
                let cell = candidate.position.cell_floor();
                if domain.contains(SurfaceNode {
                    cell,
                    surface: SurfaceId(candidate.surface_id),
                }) {
                    return Ok(true);
                }
                let template = self.entities.templates[target.slot as usize];
                if self.rules.templates()[template.0 as usize].linked_contact {
                    // A remote switch may link the same span but is never a local contact.
                    for id in self.surface_passability.linked(cell) {
                        spatial::spend(budget)?;
                        let span = self.surface_passability.section(id);
                        if span.contains(cell)
                            && domain.contains(SurfaceNode {
                                cell,
                                surface: span.surface,
                            })
                        {
                            return Ok(true);
                        }
                    }
                }
                Ok(false)
            };
        let relation_source = CastActor::from_target(event.subject)
            .filter(|a| a.live(self))
            .unwrap_or(origin);
        let filter = area
            .target_filter
            .map(|id| &self.rules.filters[id.0 as usize]);
        // Only implicit relations are free. Contact domains and explicit
        // relation lists must still consume their original per-candidate budget.
        let early = if contact_source {
            None
        } else {
            self.implicit_relation(relation_source, filter, default_relation)
        };
        let sort_seed = if area.sort_mode == AreaSort::DeterministicRandom {
            engine_math::mix_u64(
                self.frame
                    ^ match origin {
                        CastActor::Entity(e) => (u64::from(e.slot) << 32) ^ u64::from(e.generation),
                        CastActor::House(h) => (u64::from(u32::MAX) << 32) ^ u64::from(h.0),
                    },
            )
        } else {
            0
        };
        let center = area.sample == engine_schema::AreaSample::Center;
        let occupied = match area.sample {
            engine_schema::AreaSample::Occupied => true,
            engine_schema::AreaSample::Anchor | engine_schema::AreaSample::Center => false,
            engine_schema::AreaSample::Auto => {
                weapon_footprints
                    || matches!(
                        area.shape,
                        engine_schema::AreaShape::Cone { .. }
                            | engine_schema::AreaShape::Line { .. }
                    )
            }
        };
        let footprints = occupied
            && area.layer.is_none_or(|value| layer(value) == Layer::Ground)
            && area.surface_id.is_none_or(|value| value == 0)
            && self.movement.has_footprints();
        let mut process =
            |target: SlotHandle, pose: SpatialPose, distance: i128, budget: &mut usize| {
                if area.layer.is_some_and(|value| layer(value) != pose.layer)
                    || area
                        .surface_id
                        .is_some_and(|expected| expected != pose.surface_id)
                    || !contact_allowed(target, pose, budget)?
                {
                    return Ok(());
                }
                let bound = Event {
                    target: Some(target),
                    ..event
                };
                if filter.is_some()
                    && !self.target_filter(
                        filter,
                        bound,
                        relation_source,
                        target,
                        default_relation,
                        budget,
                    )?
                {
                    return Ok(());
                }
                let rank = match area.sort_mode {
                    AreaSort::Nearest => distance,
                    AreaSort::Farthest => -distance,
                    AreaSort::LowestHp => self
                        .entities
                        .health
                        .get(target.slot)
                        .map_or(i128::MAX, |&hp| i128::from(hp)),
                    AreaSort::DeterministicRandom => i128::from(engine_math::mix_u64(
                        sort_seed ^ (u64::from(target.slot) << 32) ^ u64::from(target.generation),
                    )),
                    AreaSort::HighestPriority => {
                        let profile =
                            &self.rules.area_priorities[area.priority_profile.ok_or(())? as usize];
                        let mut score = 0_i128;
                        let template = self.template_slot(target);
                        for &(id, weight) in &profile.templates {
                            spatial::spend(budget)?;
                            if template == Some(id) {
                                score += i128::from(weight);
                            }
                        }
                        for &(id, weight) in &profile.tags {
                            spatial::spend(budget)?;
                            if self.has_tag_slot(SlotTarget::Entity(target), id) {
                                score += i128::from(weight);
                            }
                        }
                        -score
                    }
                };
                visit(
                    AreaMatch {
                        entity: target,
                        rank,
                        tie_distance: if area.sort_mode == AreaSort::HighestPriority {
                            distance
                        } else {
                            0
                        },
                        distance_squared: distance,
                    },
                    bound,
                    pose,
                    budget,
                )
            };
        let lane = match (area.layer, area.surface_id) {
            (Some(AreaLayer::Air | AreaLayer::Subterranean), _) => Some(1),
            (Some(AreaLayer::Ground), Some(0)) => Some(0),
            _ => None,
        };
        let lanes: &[Option<usize>] = if contact_source && area.index_tag.is_none() {
            &[Some(0), Some(1)]
        } else {
            &[lane]
        };
        for &requested_lane in lanes {
            self.spatial.visit_area_in_lane(
                if center {
                    geometry.with_index_margin(self.spatial.center_margin)
                } else {
                    geometry
                },
                area.index_tag,
                requested_lane,
                |index| {
                    if early.is_some_and(|gate| !gate.accepts(self, index)) {
                        return None;
                    }
                    let (entity, pose) = self.indexed_pose(index)?;
                    let sample = if center {
                        self.spatial
                            .center(self.template_slot(entity)?.0 as usize, pose)?
                    } else {
                        pose
                    };
                    Some((entity, sample))
                },
                budget,
                |target, pose, distance, budget| {
                    if footprints && self.has_occupied_multi_cell_footprint(target, pose) {
                        return Ok(());
                    }
                    process(target, pose, distance, budget)
                },
            )?;
        }
        if footprints
            && let Some((first, last)) = self
                .map
                .as_ref()
                .and_then(|map| map.bounds())
                .and_then(|bounds| geometry.clipped_cells(bounds))
        {
            let mut candidates = Vec::new();
            self.movement
                .visit_footprints(first, last, budget, |cell, target, budget| {
                    if early.is_some_and(|gate| !gate.accepts(self, target.slot)) {
                        return Ok(());
                    }
                    let Some((indexed, pose)) = self.indexed_pose(target.slot) else {
                        return Ok(());
                    };
                    if indexed != target
                        || !self.has_occupied_multi_cell_footprint(target, pose)
                        || area.index_tag.map_or_else(
                            || self.entities.health.get(target.slot).is_none(),
                            |tag| !self.has_tag_slot(SlotTarget::Entity(target), tag),
                        )
                    {
                        return Ok(());
                    }
                    let position = Position::at_cell_center(cell);
                    let contact = SpatialPose { position, ..pose };
                    if !contact_allowed(target, contact, budget)? {
                        return Ok(());
                    }
                    if let Some(distance) = geometry.distance_squared(contact) {
                        candidates.push((target, distance, cell.y, cell.x, contact));
                    }
                    Ok(())
                })?;
            candidates
                .sort_unstable_by_key(|&(target, distance, y, x, _)| (target, distance, y, x));
            candidates.dedup_by_key(|entry| entry.0);
            for (target, distance, _, _, contact) in candidates {
                process(target, contact, distance, budget)?;
            }
        }
        Ok(())
    }

    /// Keep only the best bounded set and expose it after a complete query.
    pub(crate) fn search_area_targets_at(
        &self,
        origin: impl Into<CastActor>,
        pose: SpatialPose,
        event: Event,
        area: SearchAreaDef,
        budget: &mut usize,
    ) -> Result<Vec<SlotHandle>, ()> {
        self.search_area_targets_at_filtered(origin, pose, event, area, budget, |_, _| Ok(true))
    }

    /// Filter candidates before applying the authored target limit and ranking.
    pub(crate) fn search_area_targets_at_filtered(
        &self,
        origin: impl Into<CastActor>,
        pose: SpatialPose,
        event: Event,
        area: SearchAreaDef,
        budget: &mut usize,
        include: impl FnMut(SlotHandle, &mut usize) -> Result<bool, ()>,
    ) -> Result<Vec<SlotHandle>, ()> {
        Ok(self
            .search_area_matches_at(origin, pose, event, area, budget, include)?
            .into_iter()
            .map(|candidate| candidate.entity)
            .collect())
    }

    /// A distribution visits each eligible cell once. Compare equal-ranked
    /// contacts in map order before resolving ties between occupants.
    pub(crate) fn distributed_matches_at(
        &self,
        origin: CastActor,
        pose: SpatialPose,
        event: Event,
        area: SearchAreaDef,
        budget: &mut usize,
    ) -> Result<Vec<AreaMatch>, ()> {
        let limit = usize::from(area.max_targets);
        // Reduce batches in place. A discarded cell already has K distinct
        // better cells, so only a new, better occupant can promote it later.
        let reduce = |cells: &mut Vec<((i32, i32, u16), AreaMatch)>| {
            cells.sort_unstable();
            cells.dedup_by_key(|(cell, _)| *cell);
            cells.sort_unstable_by_key(|&(cell, m)| (m.rank, m.tie_distance, cell, m.entity));
            cells.truncate(limit);
        };
        let mut cells = Vec::new();
        let center = pose.position.cell_floor();
        self.visit_area_matches_at(
            (origin, pose),
            event,
            area,
            (None, false),
            budget,
            |candidate, _, at, _| {
                let cell = at.position.cell_floor();
                if cell != center
                    && Some(candidate.entity) != origin.entity()
                    && SlotTarget::Entity(candidate.entity) != event.subject
                {
                    cells.push(((cell.y, cell.x, at.surface_id), candidate));
                    if cells.len() == limit * 2 {
                        reduce(&mut cells);
                    }
                }
                Ok(())
            },
        )?;
        reduce(&mut cells);
        Ok(cells
            .into_iter()
            .take(usize::from(area.max_targets))
            .map(|(_, m)| m)
            .collect())
    }

    pub(crate) fn search_area_matches_at(
        &self,
        origin: impl Into<CastActor>,
        pose: SpatialPose,
        event: Event,
        area: SearchAreaDef,
        budget: &mut usize,
        mut include: impl FnMut(SlotHandle, &mut usize) -> Result<bool, ()>,
    ) -> Result<Vec<AreaMatch>, ()> {
        let mut matches = BinaryHeap::new();
        let limit = usize::from(area.max_targets);
        self.visit_area_matches_at(
            (origin, pose),
            event,
            area,
            (None, false),
            budget,
            |candidate, _, _, remaining| {
                if !include(candidate.entity, remaining)? {
                    return Ok(());
                }
                if matches.len() < limit {
                    matches.push(candidate);
                } else if let Some(mut worst) = matches.peek_mut()
                    && candidate < *worst
                {
                    *worst = candidate;
                }
                Ok(())
            },
        )?;
        Ok(matches.into_sorted_vec())
    }
}
