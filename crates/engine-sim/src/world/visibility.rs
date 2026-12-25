// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Observer-relative visibility. Authored tags and timers own transitions;
//! this module only resolves whether an observer can see an entity now.
use super::*;
use engine_schema::{AreaShape, EntityDef};

/// Observer-relative permissions separated by consumer. Identity and automatic
/// targeting require current sight; tracking only requires concealment exposure
/// once a projectile or order already exists.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VisibilityAccess {
    pub visible: bool,
    pub identified: bool,
    pub auto_attack: bool,
    pub tracking: bool,
}

/// A bounded visibility observation could not be completed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VisibilityError {
    InvalidObserverOrEntity,
    BudgetExceeded,
}

/// Maximum possible radius, including detectors whose tags are set at runtime.
pub(crate) fn max_detector_radius(rules: &Rules) -> Option<i64> {
    let area = rules
        .templates()
        .iter()
        .filter_map(|entity| {
            entity
                .visibility_detector_area
                .and_then(|id| rules.search_areas.get(id.0 as usize))
                .map(|area| match area.shape {
                    AreaShape::Line { half_width } => area.radius.saturating_add(half_width),
                    _ => area.radius,
                })
        })
        .max();
    let sensor = rules
        .templates()
        .iter()
        .filter(|entity| entity.vision_sensors > 0)
        .map(|entity| i64::from(entity.vision_sensors) << 32)
        .max();
    area.zip(sensor).map(|(a, s)| a.max(s)).or(area).or(sensor)
}

/// Original sensor coverage is strictly inside the radius squared.
fn sensor_within(origin: SpatialPose, target: SpatialPose, radius: u16) -> bool {
    let radius = i128::from(radius) << 32;
    let dx = i128::from(target.position.x.to_bits()) - i128::from(origin.position.x.to_bits());
    let dy = i128::from(target.position.y.to_bits()) - i128::from(origin.position.y.to_bits());
    let Some(distance) = dx
        .checked_mul(dx)
        .and_then(|x| dy.checked_mul(dy).and_then(|y| x.checked_add(y)))
    else {
        return false;
    };
    distance < radius * radius
}

pub(crate) fn supported(rules: &Rules, def: &EntityDef, has_map: bool) -> bool {
    if def.visibility_hidden_tag.is_some() != def.visibility_detector_tag.is_some() {
        return false;
    }
    if !has_map && (def.visibility_hidden_tag.is_some() || def.visibility_detector_area.is_some()) {
        return false;
    }
    def.visibility_detector_area.is_none_or(|id| {
        rules.search_areas.get(id.0 as usize).is_some_and(|area| {
            area_effects::supported(rules, *area)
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

    /// Resolve all observer-facing permissions from one consistent pre-state.
    pub fn visibility_access(
        &self,
        observer: HouseId,
        entity: EntityId,
        budget: &mut usize,
    ) -> Result<VisibilityAccess, VisibilityError> {
        if self.house_setup.get(observer.0 as usize).is_none() {
            return Err(VisibilityError::InvalidObserverOrEntity);
        }
        let slot = self
            .registry
            .get(entity)
            .ok_or(VisibilityError::InvalidObserverOrEntity)?;
        let visible = self
            .visible_to_slot(observer, slot, budget)
            .map_err(|()| VisibilityError::BudgetExceeded)?;
        let tracking = self
            .tracking_permitted_slot(observer, slot, budget)
            .map_err(|()| VisibilityError::BudgetExceeded)?;
        Ok(VisibilityAccess {
            visible,
            identified: visible,
            auto_attack: visible,
            tracking,
        })
    }
    /// Projectile lock permission after launch: dry terrain and fog do not
    /// cancel tracking, but an undisclosed cloaked target still does.
    pub fn tracking_permitted(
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
        self.tracking_permitted_slot(observer, slot, budget)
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
        if self.fog.is_some() {
            let Some(pose) = self.spatial_pose_slot(target) else {
                return Ok(false);
            };
            let mask = self.fog_allied_mask(observer).expect("validated observer");
            if self.fog_cell_with_mask(mask, pose.position.cell_floor()) != crate::FogCell::Visible
            {
                return Ok(false);
            }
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
        let Some(target_pose) = self.spatial_pose_slot(target) else {
            return Ok(false);
        };
        self.hidden_detected(observer_setup.alliance, target_pose, detectors, budget)
    }

    /// Detection permission used by a projectile after launch: ordinary fog
    /// and vision are not required, but a hidden target must still be exposed
    /// by an allied detector or sensor.
    pub(crate) fn tracking_permitted_slot(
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
        let Some(target_pose) = self.spatial_pose_slot(target) else {
            return Ok(false);
        };
        self.hidden_detected(observer_setup.alliance, target_pose, detectors, budget)
    }

    fn hidden_detected(
        &self,
        alliance: u32,
        target_pose: SpatialPose,
        detectors: engine_schema::TagId,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let Some(radius) = self.visibility_detector_radius else {
            return Ok(false);
        };
        spatial::spend(budget)?;
        let search = spatial::SearchArea::new(target_pose.position, radius)?;
        let mut detected = false;
        let result = self.spatial.visit_area(
            search,
            Some(detectors),
            |index| self.indexed_pose(index),
            budget,
            |detector, pose, _, budget| {
                spatial::spend(budget)?;
                let Some(house) = self.owner_slot(detector) else {
                    return Ok(());
                };
                if self.house_setup[house.0 as usize].alliance != alliance {
                    return Ok(());
                }
                let def = &self.rules.templates()
                    [self.entities.templates[detector.slot as usize].0 as usize];
                let area = def
                    .visibility_detector_area
                    .and_then(|id| self.rules.search_areas.get(id.0 as usize));
                let area_inside = if let Some(area) = area {
                    let direction =
                        matches!(area.shape, AreaShape::Cone { .. } | AreaShape::Line { .. }).then(
                            || {
                                spatial::Direction::facing(
                                    self.facing_slot(detector).expect("live detector"),
                                )
                            },
                        );
                    let geometry =
                        spatial::SearchArea::directed(pose, area.radius, area.shape, direction)?;
                    geometry.distance_squared(target_pose).is_some()
                } else {
                    false
                };
                let sensor_inside =
                    def.vision_sensors > 0 && sensor_within(pose, target_pose, def.vision_sensors);
                if area_inside || sensor_inside {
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
