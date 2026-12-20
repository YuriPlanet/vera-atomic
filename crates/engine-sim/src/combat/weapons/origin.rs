// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
impl Sim {
    /// Only the source of a weapon may borrow the carrier's position.
    /// Passengers remain absent from the spatial index and cannot be targeted.
    pub(crate) fn weapon_pose(&self, shooter: SlotHandle) -> Option<SpatialPose> {
        self.spatial_pose_slot(shooter).or_else(|| {
            let (host, _) = self.fire_port(shooter)?;
            self.spatial_pose_slot(host)
        })
    }
    pub(super) fn weapon_order(&self, shooter: SlotHandle) -> Option<ForceTarget> {
        let source = self.fire_port(shooter).map_or(shooter, |(host, _)| host);
        self.entities.force_attack.get(source.slot).copied()
    }
    pub(super) fn weapon_radius(&self, shooter: SlotHandle, radius: i64, modifier: i64) -> i128 {
        let base = range_base(radius, modifier);
        self.fire_port(shooter).map_or(base, |(_, bonus)| {
            (base + (i128::from(bonus.range_bonus) << 32)).min(i128::from(area_effects::MAX_RADIUS))
        })
    }
}
