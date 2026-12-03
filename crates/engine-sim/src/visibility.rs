// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Observer-relative visibility. Authored tags and timers own transitions;
//! this module only resolves whether an observer can see an entity now.
use super::*;
use engine_schema::{AreaShape, EntityDef};

/// A bounded visibility observation could not be completed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VisibilityError {
    InvalidObserverOrEntity,
    BudgetExceeded,
}

/// Maximum possible radius, including detectors whose tags are set at runtime.
pub(super) fn max_detector_radius(rules: &Rules) -> Option<i64> {
    rules
        .templates()
        .iter()
        .filter_map(|entity| {
            entity
                .visibility_detector_area
                .and_then(|id| rules.search_areas.get(id.0 as usize))
                .map(|area| area.radius)
        })
        .max()
}

pub(super) fn supported(rules: &Rules, def: &EntityDef, has_map: bool) -> bool {
    if def.visibility_hidden_tag.is_some() != def.visibility_detector_tag.is_some() {
        return false;
    }
    if !has_map && (def.visibility_hidden_tag.is_some() || def.visibility_detector_area.is_some()) {
        return false;
    }
    def.visibility_detector_area.is_none_or(|id| {
        rules.search_areas.get(id.0 as usize).is_some_and(|area| {
            (0..=area_effects::MAX_RADIUS).contains(&area.radius)
                && area.index_tag.is_none()
                && area.target_filter.is_none()
                && area.layer.is_none()
                && area.surface_id.is_none()
                && area.sort_mode == engine_schema::AreaSort::Nearest
                && area.max_targets == 1
        })
    })
}

impl Sim {
    /// Check current visibility for a trusted observer, consuming spatial work.
    pub fn visible_to(
        &self,
        observer: HouseId,
        entity: EntityId,
        budget: &mut usize,
    ) -> Result<bool, VisibilityError> {
        if self.house_setup.get(observer.0 as usize).is_none() {
            return Err(VisibilityError::InvalidObserverOrEntity);
        }
        let slot = self
            .registry
            .get(entity)
            .ok_or(VisibilityError::InvalidObserverOrEntity)?;
        self.visible_to_slot(observer, slot, budget)
            .map_err(|()| VisibilityError::BudgetExceeded)
    }

    pub(crate) fn visible_to_slot(
        &self,
        observer: HouseId,
        target: SlotHandle,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let Some(owner) = self.owner_slot(target) else {
            return Ok(false);
        };
        let Some(observer_setup) = self.house_setup.get(observer.0 as usize) else {
            return Ok(false);
        };
        if self.house_setup[owner.0 as usize].alliance == observer_setup.alliance {
            return Ok(true);
        }
        let template = self.entities.templates[target.slot as usize];
        let def = &self.rules.templates()[template.0 as usize];
        let (Some(hidden), Some(detectors)) =
            (def.visibility_hidden_tag, def.visibility_detector_tag)
        else {
            return Ok(true);
        };
        if !self.has_tag_slot(SlotTarget::Entity(target), hidden) {
            return Ok(true);
        }
        let Some(radius) = self.visibility_detector_radius else {
            return Ok(false);
        };
        spatial::spend(budget)?;
        let Some(target_pose) = self.spatial_pose_slot(target) else {
            return Ok(false);
        };
        let search = spatial::SearchArea::new(target_pose.position, radius)?;
        let mut detected = false;
        let result = self.spatial.visit_area(
            search,
            Some(detectors),
            |index| self.indexed_pose(index),
            budget,
            |detector, pose, distance, budget| {
                spatial::spend(budget)?;
                let Some(house) = self.owner_slot(detector) else {
                    return Ok(());
                };
                if self.house_setup[house.0 as usize].alliance != observer_setup.alliance {
                    return Ok(());
                }
                let def = &self.rules.templates()
                    [self.entities.templates[detector.slot as usize].0 as usize];
                let Some(area) = def
                    .visibility_detector_area
                    .and_then(|id| self.rules.search_areas.get(id.0 as usize))
                else {
                    return Ok(());
                };
                let distance = if area.shape == AreaShape::Sphere {
                    let dz = i128::from(pose.z.to_bits()) - i128::from(target_pose.z.to_bits());
                    dz.checked_mul(dz).and_then(|z| distance.checked_add(z))
                } else {
                    Some(distance)
                };
                if distance.is_some_and(|d| d <= i128::from(area.radius).pow(2)) {
                    detected = true;
                    return Err(()); // Stop scanning as soon as exposure is established.
                }
                Ok(())
            },
        );
        if detected {
            Ok(true)
        } else {
            result.map(|()| false)
        }
    }
}
