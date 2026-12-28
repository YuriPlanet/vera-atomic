// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Observer-relative visibility. Authored tags and timers own transitions;
//! this module only resolves whether an observer can see an entity now.
use super::*;
use engine_schema::{AreaShape, EntityDef};

mod identity;
mod signals;
pub use signals::ObservedIntent;

/// An observer's view of a template and its colors. Neither field grants authority.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ObservedIdentity {
    pub template: TemplateId,
    pub owner: Option<HouseId>,
}

/// Current observation only. Last-seen images are owned by the observer.
/// Attack permissions are identity gates, not substitutes for weapon checks.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct VisibilityAccess {
    pub visible: bool,
    pub identified: bool,
    pub appearance: Option<ObservedIdentity>,
    pub controllable: bool,
    pub manual_attack: bool,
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
pub(crate) struct DetectionBounds {
    concealment: Option<i64>,
    identity: Option<i64>,
    intent: Option<i64>,
}

pub(crate) fn detection_bounds(rules: &Rules, index: &spatial::SpatialIndex) -> DetectionBounds {
    let mut bounds = DetectionBounds {
        concealment: None,
        identity: None,
        intent: None,
    };
    for (id, def) in rules.templates().iter().enumerate() {
        let extent = detector_extent(rules, index, id, def);
        bounds.concealment = bounds.concealment.max(extent.concealment);
        bounds.identity = bounds.identity.max(extent.identity);
        bounds.intent = bounds.intent.max(extent.intent);
    }
    bounds
}

fn detector_extent(
    rules: &Rules,
    index: &spatial::SpatialIndex,
    id: usize,
    def: &EntityDef,
) -> DetectionBounds {
    let area = def
        .visibility_detector_area
        .and_then(|n| rules.search_areas.get(n.0 as usize))
        .map(|area| match area.shape {
            AreaShape::Line { half_width, .. } => area.radius.saturating_add(half_width),
            _ => area.radius,
        });
    let cells = |r| (r > 0).then(|| index.cell_lookup_radius(id, r));
    DetectionBounds {
        concealment: area.max(cells(def.vision_sensors)),
        identity: cells(def.identity.radius),
        intent: cells(def.identity.intent_radius),
    }
}

impl Sim {
    pub(crate) fn watch_detector_radius(&self, id: TemplateId) -> Option<u16> {
        let id = id.0 as usize;
        let extent = detector_extent(&self.rules, &self.spatial, id, &self.rules.templates()[id]);
        let r = extent.concealment.max(extent.identity)?;
        Some(u16::try_from(r.saturating_add(i64::from(u32::MAX)) >> 32).unwrap_or(u16::MAX))
    }
}

/// All sensor channels share the spatial index, but have independent grants.
#[derive(Clone, Copy)]
enum Detection {
    Concealment(u32),
    Identity(HouseId),
    Intent(HouseId),
    Status(HouseId, u16),
}

fn sensor_within(center: SpatialPose, target: SpatialPose, radius: u16) -> bool {
    let center = center.position.cell_floor();
    let cell = target.position.cell_floor();
    let dx = i64::from(center.x) - i64::from(cell.x);
    let dy = i64::from(center.y) - i64::from(cell.y);
    let r = i64::from(radius);
    dx.abs() < r && dy.abs() < r && dx * dx + dy * dy < r * r
}

pub(crate) fn supported(rules: &Rules, def: &EntityDef, has_map: bool) -> bool {
    if def.visibility_hidden_tag.is_some() != def.visibility_detector_tag.is_some() {
        return false;
    }
    if def.identity.invalid_for_sensors(def.vision_sensors)
        || def
            .identity
            .active_condition
            .is_some_and(|id| !target_filter::condition_supported(rules, Condition::Ref(id)))
    {
        return false;
    }
    if !has_map
        && (def.visibility_hidden_tag.is_some()
            || def.visibility_detector_area.is_some()
            || def.identity.radius > 0
            || def.identity.intent_radius > 0)
    {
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
        self.access_for_slot(observer, slot, budget)
            .map_err(|()| VisibilityError::BudgetExceeded)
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
        if !self.position_visible(observer, target) {
            return Ok(false);
        }
        self.tracking_permitted_slot(observer, target, budget)
    }

    fn position_visible(&self, observer: HouseId, target: SlotHandle) -> bool {
        let Some(owner) = self.owner_slot(target) else {
            return false;
        };
        let Some(observer_setup) = self.house_setup.get(observer.0 as usize) else {
            return false;
        };
        if self.house_setup[owner.0 as usize].alliance == observer_setup.alliance {
            return true;
        }
        if self.fog.is_some() {
            let Some(pose) = self.spatial_pose_slot(target) else {
                return false;
            };
            let mask = self.fog_allied_mask(observer).expect("validated observer");
            if self.fog_cell_with_mask(mask, pose.position.cell_floor()) != crate::FogCell::Visible
            {
                return false;
            }
        }
        true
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
        self.detected(
            Detection::Concealment(observer_setup.alliance),
            target_pose,
            detectors,
            budget,
        )
    }

    pub(crate) fn status_detected(
        &self,
        observer: HouseId,
        center: SpatialPose,
        visibility: engine_schema::StatusVisibility,
        work: &mut usize,
    ) -> Result<bool, ()> {
        self.detected(
            Detection::Status(observer, visibility.radius),
            center,
            visibility.detector_tag,
            work,
        )
    }

    fn detected(
        &self,
        channel: Detection,
        target_pose: SpatialPose,
        detectors: engine_schema::TagId,
        budget: &mut usize,
    ) -> Result<bool, ()> {
        let bound = match channel {
            Detection::Concealment(_) => self.detection_bounds.concealment,
            Detection::Identity(_) => self.detection_bounds.identity,
            Detection::Intent(_) => self.detection_bounds.intent,
            // Lookup stores anchors. An offset sensor can be within the sphere
            // even when the anchor is outside it along both horizontal axes.
            Detection::Status(_, radius) => Some(
                (i64::from(radius) << 32)
                    .saturating_add(self.spatial.center_margin.saturating_mul(2)),
            ),
        };
        let Some(radius) = bound else {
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
                let id = self.entities.templates[detector.slot as usize].0 as usize;
                let def = &self.rules.templates()[id];
                let (range, area) = match channel {
                    Detection::Intent(observer) if house == observer => {
                        (def.identity.intent_radius, None)
                    }
                    Detection::Status(observer, radius) if house == observer => (radius, None),
                    Detection::Identity(observer) if house == observer => {
                        (def.identity.radius, None)
                    }
                    Detection::Concealment(alliance)
                        if self.house_setup[house.0 as usize].alliance == alliance =>
                    {
                        (
                            def.vision_sensors,
                            def.visibility_detector_area
                                .and_then(|id| self.rules.search_areas.get(id.0 as usize)),
                        )
                    }
                    _ => return Ok(()),
                };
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
                let sensor_inside = range > 0 && {
                    let center = self.spatial.center(id, pose).ok_or(())?;
                    match channel {
                        Detection::Intent(_) | Detection::Status(..) => {
                            let radius = i64::from(range) << 32;
                            spatial::SearchArea::world(center, radius, AreaShape::Sphere)?
                                .distance_squared(target_pose)
                                .is_some_and(|d| {
                                    !matches!(channel, Detection::Status(..))
                                        || d < i128::from(radius).pow(2)
                                })
                        }
                        _ => sensor_within(center, target_pose, range),
                    }
                };
                if area_inside || (sensor_inside && self.sensor_enabled(detector, def, budget)?) {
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
