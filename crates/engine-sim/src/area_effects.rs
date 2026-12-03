// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared bounded area filtering and deterministic candidate ranking.

use std::collections::BinaryHeap;

use engine_schema::{AreaLayer, AreaSort, Relation, SearchAreaDef};

use super::{
    Layer, Rules, Sim, SlotHandle, SlotTarget, SpatialPose, events::Event, spatial, target_filter,
};

pub(super) const MAX_RADIUS: i64 = 64 << 32;
const MAX_TARGETS: u16 = 256;

pub(super) fn supported(rules: &Rules, area: SearchAreaDef) -> bool {
    (0..=MAX_RADIUS).contains(&area.radius)
        && (1..=MAX_TARGETS).contains(&area.max_targets)
        && area
            .index_tag
            .is_none_or(|tag| (tag.0 as usize) < rules.tag_count())
        && area
            .target_filter
            .is_none_or(|filter| target_filter::supported(rules, filter))
}

pub(super) fn layer(value: AreaLayer) -> Layer {
    match value {
        AreaLayer::Ground => Layer::Ground,
        AreaLayer::Air => Layer::Air,
        AreaLayer::Subterranean => Layer::Subterranean,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct AreaMatch {
    rank: i128,
    pub(super) entity: SlotHandle,
}

impl Sim {
    pub(super) fn visit_area_matches(
        &self,
        origin: SlotHandle,
        event: Event,
        area: SearchAreaDef,
        default_relation: Option<Relation>,
        budget: &mut usize,
        visit: impl FnMut(AreaMatch, Event, SpatialPose, &mut usize) -> Result<(), ()>,
    ) -> Result<(), ()> {
        let Some(pose) = self.spatial_pose_slot(origin) else {
            return Ok(());
        };
        self.visit_area_matches_at(
            (origin, pose),
            event,
            area,
            (default_relation, true),
            budget,
            visit,
        )
    }

    fn visit_area_matches_at(
        &self,
        origin_pose: (SlotHandle, SpatialPose),
        event: Event,
        area: SearchAreaDef,
        mode: (Option<Relation>, bool),
        budget: &mut usize,
        mut visit: impl FnMut(AreaMatch, Event, SpatialPose, &mut usize) -> Result<(), ()>,
    ) -> Result<(), ()> {
        let (default_relation, weapon_footprints) = mode;
        let (origin, pose) = origin_pose;
        let geometry = spatial::SearchArea::world(pose, area.radius, area.shape)?;
        let relation_source = match event.subject {
            SlotTarget::Entity(entity) if self.is_alive_slot(entity) => entity,
            _ => origin,
        };
        let filter = area
            .target_filter
            .map(|id| &self.rules.filters[id.0 as usize]);
        let sort_seed = if area.sort_mode == AreaSort::DeterministicRandom {
            engine_math::mix_u64(
                self.frame ^ (u64::from(origin.slot) << 32) ^ u64::from(origin.generation),
            )
        } else {
            0
        };
        let footprints = weapon_footprints
            && area.layer.is_none_or(|value| layer(value) == Layer::Ground)
            && area.surface_id.is_none_or(|value| value == 0)
            && self.movement.has_footprints();
        let mut process =
            |target: SlotHandle, pose: SpatialPose, distance: i128, budget: &mut usize| {
                if area.layer.is_some_and(|value| layer(value) != pose.layer)
                    || area
                        .surface_id
                        .is_some_and(|expected| expected != pose.surface_id)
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
                };
                visit(
                    AreaMatch {
                        entity: target,
                        rank,
                    },
                    bound,
                    pose,
                    budget,
                )
            };
        self.spatial.visit_area(
            geometry,
            area.index_tag,
            |index| self.indexed_pose(index),
            budget,
            |target, pose, distance, budget| {
                if footprints && self.has_occupied_multi_cell_footprint(target, pose) {
                    return Ok(());
                }
                process(target, pose, distance, budget)
            },
        )?;
        if footprints
            && let Some((first, last)) = self
                .map
                .as_ref()
                .and_then(|map| map.bounds())
                .and_then(|bounds| geometry.clipped_cells(bounds))
        {
            let mut candidates = Vec::new();
            self.movement
                .visit_footprints(first, last, budget, |_, target| {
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
                    candidates.push(target);
                    Ok(())
                })?;
            candidates.sort_unstable();
            candidates.dedup();
            for target in candidates {
                let Some((contact, _)) = self.weapon_contact_pose(pose, target, budget)? else {
                    continue;
                };
                if let Some(distance) = geometry.distance_squared(contact) {
                    process(target, contact, distance, budget)?;
                }
            }
        }
        Ok(())
    }

    /// Keep only the best bounded set and expose it after a complete query.
    pub(super) fn search_area_targets(
        &self,
        origin: SlotHandle,
        event: Event,
        area: SearchAreaDef,
        budget: &mut usize,
    ) -> Result<Vec<SlotHandle>, ()> {
        let Some(pose) = self.spatial_pose_slot(origin) else {
            return Ok(Vec::new());
        };
        self.search_area_targets_at(origin, pose, event, area, budget)
    }
    pub(super) fn search_area_targets_at(
        &self,
        origin: SlotHandle,
        pose: SpatialPose,
        event: Event,
        area: SearchAreaDef,
        budget: &mut usize,
    ) -> Result<Vec<SlotHandle>, ()> {
        let mut matches = BinaryHeap::new();
        let limit = usize::from(area.max_targets);
        self.visit_area_matches_at(
            (origin, pose),
            event,
            area,
            (None, false),
            budget,
            |candidate, _, _, _| {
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
        Ok(matches
            .into_sorted_vec()
            .into_iter()
            .map(|candidate| candidate.entity)
            .collect())
    }
}
