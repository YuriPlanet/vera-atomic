// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{SurfaceTarget, area_effects::AreaMatch};
use engine_map::{SurfaceId, SurfaceNode};
use engine_schema::SearchAreaId;

impl Sim {
    /// Sample with replacement. An empty, disabled or out-of-bounds cell consumes
    /// its draw. Never re-roll until we find an occupant or switch to ground.
    pub(super) fn fill_distribution(
        &self,
        (origin, pose): (CastActor, SpatialPose),
        event: Event,
        rule: EffectOrigin,
        (count, contact, radius): (usize, SearchAreaId, u8),
        budget: &mut WriteBudget,
        (targets, rays): (&[AreaMatch], &mut Vec<crate::PresentationEvent>),
    ) -> BucketResult<Vec<(Event, Option<i64>)>> {
        let mut draws = Vec::new();
        let missing = count.saturating_sub(targets.len());
        let source = self.presentation.as_ref().and_then(|_| {
            let (source, ability) = match rule {
                EffectOrigin::Cast(_, _, a) => (event.entity()?, a),
                EffectOrigin::Ability(a, source) => (source, a),
                EffectOrigin::Event(_) | EffectOrigin::Retirement => return None,
            };
            Some((
                self.registry.id(source)?,
                self.template_slot(source)?,
                ability,
            ))
        });
        let mut record = |target: Option<SlotHandle>, aim: SpatialPose| {
            if let Some((source, source_template, ability)) = source {
                rays.push(crate::PresentationEvent::Distributed {
                    source,
                    source_template,
                    ability,
                    origin: origin.entity().and_then(|o| self.registry.id(o)),
                    source_pose: pose,
                    target: target.and_then(|t| self.registry.id(t)),
                    aim,
                });
            }
        };
        if source.is_some() {
            for hit in targets.iter() {
                if let Some(at) = self.spatial_pose_slot(hit.entity) {
                    record(Some(hit.entity), at);
                }
            }
        }
        if missing == 0 {
            return Ok(draws);
        }
        spend_effect_work(&mut budget.effects, missing, rule)?;
        let center = pose.position.cell_floor();
        let area = self.rules.search_areas[contact.0 as usize];
        let Some(map) = self.map.as_deref() else {
            return Ok(draws);
        };
        let surface = if area.surface_source == engine_schema::AreaSurfaceSource::Support {
            let Some((node, _)) = self
                .support_below(pose, &mut budget.area)
                .map_err(|()| (rule, DiagnosticKind::AreaWorkLimit))?
            else {
                return Ok(draws);
            };
            node.surface
        } else {
            SurfaceId(pose.surface_id)
        };
        let domain = if area.surface_source != engine_schema::AreaSurfaceSource::Fixed {
            let geometry = crate::spatial::SearchArea::world(
                pose,
                i64::from(radius) << 32,
                engine_schema::AreaShape::Square,
            )
            .map_err(|()| (rule, DiagnosticKind::AreaWorkLimit))?;
            let start = SurfaceNode {
                cell: center,
                surface,
            };
            Some(
                crate::spatial::local_domain(
                    map,
                    &self.surface_passability,
                    geometry,
                    start,
                    &mut budget.area,
                )
                .map_err(|()| (rule, DiagnosticKind::AreaWorkLimit))?,
            )
        } else {
            None
        };
        let side = u64::from(radius) * 2 + 1;
        let seed = conditions::event_entropy(self.frame, event, 0);
        for i in targets.len()..count {
            let bits = engine_math::mix_u64(seed.wrapping_add(i as u64));
            let dx = (bits % side) as i32 - i32::from(radius);
            let dy = (bits / side % side) as i32 - i32::from(radius);
            let (Some(x), Some(y)) = (center.x.checked_add(dx), center.y.checked_add(dy)) else {
                continue;
            };
            let cell = crate::CellCoord { x, y };
            let mut node = SurfaceNode { cell, surface };
            if let Some(domain) = &domain
                && !domain.contains(node)
            {
                let other = std::iter::once(SurfaceNode {
                    cell,
                    surface: SurfaceId(0),
                })
                .chain(map.additional_surface_cells_at(cell).map(|s| s.node));
                let mut found = None;
                for alt in other {
                    budget.area = budget
                        .area
                        .checked_sub(1)
                        .ok_or((rule, DiagnosticKind::AreaWorkLimit))?;
                    if domain.contains(alt) {
                        found = Some(alt);
                        break;
                    }
                }
                let Some(connected) = found else { continue };
                node = connected;
            }
            let point = SurfaceTarget {
                node,
                position: Position::at_cell_center(cell),
            };
            let Some(at) = self.surface_target_pose(point) else {
                continue;
            };
            let rebound = Event {
                target: None,
                target_surface: Some(point),
                target_cell: Some(cell),
                ..event
            };
            let hits = self
                .search_area_matches_at(origin, at, rebound, area, &mut budget.area, |_, _| {
                    Ok(true)
                })
                .map_err(|()| (rule, DiagnosticKind::AreaWorkLimit))?;
            // Only one binding per draw. A miss offers the actual sampled
            // surface to cell effects, never a stale entity from the parent.
            let hit = hits.first();
            record(hit.map(|h| h.entity), at);
            draws.push(match hit {
                Some(h) => (
                    Event {
                        target: Some(h.entity),
                        target_cell: None,
                        target_surface: None,
                        ..event
                    },
                    Some((h.distance_squared as u128).isqrt() as i64),
                ),
                None => (rebound, None),
            });
        }
        Ok(draws)
    }
}
