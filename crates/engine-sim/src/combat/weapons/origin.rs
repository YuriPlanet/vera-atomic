// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
impl Sim {
    /// Only the source of a weapon may borrow the carrier's position.
    /// Passengers remain absent from the spatial index and cannot be targeted.
    pub(crate) fn weapon_pose(&self, shooter: SlotHandle) -> Option<SpatialPose> {
        let owner = if self.is_spatial(shooter) {
            shooter
        } else {
            let (host, _) = self.fire_port(shooter)?;
            self.topology_spatial_handle(host)?
        };
        self.spatial_pose_slot(owner)
    }
    /// Resolve the committed three-dimensional muzzle point for a shot.
    pub(crate) fn weapon_muzzle_pose(&self, shooter: SlotHandle) -> Option<SpatialPose> {
        let (origin, port) = self.weapon_origin_and_port(shooter);
        let pose_owner = self.topology_spatial_handle(origin)?;
        let base = self.spatial_pose_slot(pose_owner)?;
        let template = self.template_slot(origin)?;
        let def = &self.rules.templates()[template.0 as usize];
        let flh = if port.is_some() {
            port.and_then(|seat| {
                let flh = &def.alternate_flh;
                (!flh.is_empty()).then(|| flh[usize::from(seat) % flh.len()])
            })
        } else {
            def.muzzle_flh
        };
        let Some((forward, left, height)) = flh else {
            return Some(base);
        };
        let facing = self.weapon_facing(shooter)?;
        let dir = crate::vector_motion::facing_vector(facing);
        let offset = |distance: i128, component: i64| -> Option<i64> {
            i64::try_from((distance * i128::from(component)) >> 32).ok()
        };
        let dx = offset(i128::from(forward), dir.x)
            .and_then(|v| v.checked_add(offset(i128::from(left), dir.y)?))?;
        let dy = offset(i128::from(forward), dir.y)
            .and_then(|v| v.checked_sub(offset(i128::from(left), dir.x)?))?;
        Some(SpatialPose {
            position: Position {
                x: SimFixed::from_bits(base.position.x.to_bits().checked_add(dx)?),
                y: SimFixed::from_bits(base.position.y.to_bits().checked_add(dy)?),
            },
            z: SimFixed::from_bits(base.z.to_bits().checked_add(height)?),
            ..base
        })
    }
    pub(crate) fn weapon_facing(&self, shooter: SlotHandle) -> Option<u16> {
        let (origin, _) = self.weapon_origin_and_port(shooter);
        let facing_owner = self.topology_spatial_handle(origin)?;
        self.facing_slot(facing_owner)
    }
    pub(super) fn weapon_order(&self, shooter: SlotHandle) -> Option<ForceTarget> {
        let root = self.topology_root(shooter);
        if self.owner_slot(shooter) != self.owner_slot(root) {
            return None;
        }
        self.entities.force_attack.get(root.slot).copied()
    }
    pub(super) fn weapon_radius(&self, shooter: SlotHandle, radius: i64, modifier: i64) -> i128 {
        let base = range_base(radius, modifier);
        self.fire_port(shooter).map_or(base, |(_, bonus)| {
            (base + (i128::from(bonus.range_bonus) << 32)).min(i128::from(area_effects::MAX_RADIUS))
        })
    }
    pub(crate) fn weapon_firepower(&self, shooter: SlotHandle, base: i64) -> i64 {
        let Some((_, ports)) = self.fire_port(shooter) else {
            return base;
        };
        if ports.damage_multiplier == 1_i64 << 32 {
            return base;
        }
        let scaled = (i128::from(base) * i128::from(ports.damage_multiplier)) >> 32;
        scaled.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
    }
    pub(super) fn weapon_origin_and_port(&self, shooter: SlotHandle) -> (SlotHandle, Option<u8>) {
        if let Some((host, _)) = self.fire_port(shooter) {
            let port = self
                .container_children(host)
                .binary_search_by_key(&shooter.slot, |child| child.slot)
                .ok()
                .and_then(|n| u8::try_from(n).ok());
            (host, port)
        } else {
            (shooter, None)
        }
    }
}
