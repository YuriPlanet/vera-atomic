// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Observer-local intent grants. A sensor covering an endpoint grants only
//! the graphic. It cannot reveal a sprite, issue a command or acquire a lock.
use super::*;
use crate::vector_body::VectorGuidance;
use engine_schema::IntentSignal;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ObservedIntent {
    Orders {
        origin: SpatialPose,
        end: SpatialPose,
        owner: HouseId,
    },
    Impact {
        end: SpatialPose,
    },
}

impl Sim {
    pub(crate) fn observed_intent_slot(
        &self,
        observer: HouseId,
        slot: SlotHandle,
        view: &RenderEntityView<'_>,
        budget: &mut usize,
    ) -> Result<Option<ObservedIntent>, VisibilityError> {
        let Some(house) = self.house_setup.get(observer.0 as usize) else {
            return Err(VisibilityError::InvalidObserverOrEntity);
        };
        if self.detection_bounds.intent.is_none()
            || view.blueprint_pending
            || self.house_setup[view.owner.0 as usize].alliance == house.alliance
        {
            return Ok(None);
        }
        let Some(signal) = self.rules.templates()[view.template.0 as usize]
            .identity
            .intent
        else {
            return Ok(None);
        };
        if !self.house_has_tagged_entity(observer, signal.detector()) {
            return Ok(None);
        }
        self.authorized_signal(observer, slot, view, signal, budget)
            .map_err(|()| VisibilityError::BudgetExceeded)
    }

    fn authorized_signal(
        &self,
        observer: HouseId,
        slot: SlotHandle,
        view: &RenderEntityView<'_>,
        signal: IntentSignal,
        budget: &mut usize,
    ) -> Result<Option<ObservedIntent>, ()> {
        spatial::spend(budget)?;
        let end = match signal {
            IntentSignal::Orders(_) => self.order_endpoint(slot, view),
            IntentSignal::Impact(_) => self.impact_endpoint(slot),
        };
        let Some(end) = end else { return Ok(None) };
        if !self.detected(Detection::Intent(observer), end, signal.detector(), budget)? {
            return Ok(None);
        }
        Ok(Some(match signal {
            IntentSignal::Orders(_) => {
                // A mere destination grant cannot pierce concealment or
                // disclose the actual owner of an unrecognized disguise.
                if self.active_face(slot).is_some() {
                    if !self.access_for_slot(observer, slot, budget)?.identified {
                        return Ok(None);
                    }
                } else if !self.tracking_permitted_slot(observer, slot, budget)? {
                    return Ok(None);
                }
                ObservedIntent::Orders {
                    origin: view.pose,
                    end,
                    owner: view.owner,
                }
            }
            IntentSignal::Impact(_) => ObservedIntent::Impact { end },
        }))
    }

    fn order_endpoint(&self, slot: SlotHandle, view: &RenderEntityView<'_>) -> Option<SpatialPose> {
        // Use the same endpoint for admission and drawing. A later covered
        // waypoint must never disclose a different, uncovered attack target.
        if let Some(target) = view.aim_target() {
            return match target {
                RenderAimTarget::Cell(cell) => self.ground_pose_at_cell(cell),
                RenderAimTarget::Surface(point) => self.surface_target_pose(point),
                RenderAimTarget::Entity(id) => {
                    let target = self.registry.get(id)?;
                    let pose = self.spatial_pose_slot(target)?;
                    self.spatial
                        .center(self.template_slot(target)?.0 as usize, pose)
                }
            };
        }
        if let Some((cell, surface, _)) = self.ordered_destinations(slot).next_back() {
            return match surface {
                Some(surface) => self.surface_target_pose(SurfaceTarget {
                    node: engine_map::SurfaceNode { surface, cell },
                    position: Position::at_cell_center(cell),
                }),
                None => self.ground_pose_at_cell(cell),
            };
        }
        let route = self.entities.vector_bodies.get(slot.slot)?.waypoints()?;
        if route.head >= route.len || route.pass.is_some() {
            return None;
        }
        self.ground_pose_at_cell(route.points[usize::from(route.len) - 1])
    }

    fn impact_endpoint(&self, slot: SlotHandle) -> Option<SpatialPose> {
        let body = self.entities.vector_bodies.get(slot.slot)?;
        let (VectorGuidance::Point(p) | VectorGuidance::TrackEntity(p)) = &body.guidance else {
            return None;
        };
        Some(SpatialPose {
            position: p.aim,
            z: p.aim_z,
            layer: if p.aim_surface.is_some() {
                Layer::Ground
            } else {
                Layer::Air
            },
            surface_id: p.aim_surface.unwrap_or(0),
        })
    }
}
