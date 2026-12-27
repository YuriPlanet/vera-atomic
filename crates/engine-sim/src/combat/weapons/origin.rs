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
        use engine_schema::MuzzleOffset;
        let offset = if let Some(seat) = port {
            let ports = &def.alternate_flh;
            if ports.is_empty() {
                return Some(base);
            }
            MuzzleOffset::Body(ports[usize::from(seat) % ports.len()])
        } else {
            def.muzzle
        };
        let (dx, dy, height) = match offset {
            MuzzleOffset::Center => return Some(base),
            MuzzleOffset::World(xyz) => xyz,
            MuzzleOffset::Body((forward, left, height)) => {
                let dir = crate::vector_motion::facing_vector(self.weapon_facing(shooter)?);
                let term = |distance: i64, component: i64| {
                    i64::try_from((i128::from(distance) * i128::from(component)) >> 32).ok()
                };
                let dx = term(forward, dir.x)?.checked_add(term(left, dir.y)?)?;
                let dy = term(forward, dir.y)?.checked_sub(term(left, dir.x)?)?;
                (dx, dy, height)
            }
        };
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
