// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! The broad phase bounds any reachable candidate. One exact geometry is
//! shared by acquisition, pursuit, point orders and entity fire checks.

use super::*;
use engine_math::TERRAIN_LEVEL_Q32;
use engine_schema::{AbilityDef, AreaShape, RangeElevation, SearchAreaDef};

pub(super) fn lowest_ground(rules: &Rules, map: Option<&engine_map::StaticMap>) -> i16 {
    let Some(map) = map.filter(|_| {
        rules
            .abilities
            .iter()
            .any(|ability| ability.activation.elevation.is_some())
    }) else {
        return 0;
    };
    map.cells()
        .map(|(_, cell)| cell.height)
        .chain(map.surface_levels().iter().copied())
        .min()
        .unwrap_or_default()
}

fn distance_bonus(policy: RangeElevation, levels: i64) -> i64 {
    let steps = levels.max(0) / i64::from(policy.levels);
    let planar = steps.saturating_mul(policy.increment).min(policy.cap);
    if !policy.spatial || levels <= 0 {
        return planar;
    }
    // Add a slant distance to a spatial radius. Only the planar component
    // is capped. Work in Q64.64 until the integer square root.
    let vertical = i128::from(levels) * i128::from(TERRAIN_LEVEL_Q32);
    (vertical * vertical + i128::from(planar) * i128::from(planar)).isqrt() as i64
}

fn add_bonus(radius: i64, bonus: i64) -> i64 {
    radius.saturating_add(bonus).min(area_effects::MAX_RADIUS)
}

impl Sim {
    pub(super) fn weapon_scan_radius(
        &self,
        ability: &AbilityDef,
        base: i128,
        source: SpatialPose,
    ) -> i64 {
        let radius = elevation_radius(base, self.weapons.maximum_elevation_range);
        let Some(policy) = ability
            .activation
            .elevation
            .filter(|_| source.layer == Layer::Ground)
        else {
            return radius;
        };
        let above = source.z.to_bits().div_euclid(TERRAIN_LEVEL_Q32)
            - i64::from(self.weapons.lowest_ground);
        add_bonus(radius, distance_bonus(policy, above))
    }

    pub(super) fn weapon_target_area(
        &self,
        ability: &AbilityDef,
        mut area: SearchAreaDef,
        base: i128,
        source: SpatialPose,
        target: SpatialPose,
    ) -> SearchAreaDef {
        let factor = elevation_factor(
            &self.rules.elevation_model.range_by_delta,
            source.z,
            target.z,
        );
        area.radius = elevation_radius(base, factor);
        if let Some(policy) = ability.activation.elevation
            && source.layer == Layer::Ground
            && target.layer == Layer::Ground
        {
            let levels = source.z.to_bits().div_euclid(TERRAIN_LEVEL_Q32)
                - target.z.to_bits().div_euclid(TERRAIN_LEVEL_Q32);
            area.radius = add_bonus(area.radius, distance_bonus(policy, levels));
            area.shape = if policy.spatial {
                AreaShape::Sphere
            } else {
                AreaShape::Cylinder
            };
        }
        area
    }
}
