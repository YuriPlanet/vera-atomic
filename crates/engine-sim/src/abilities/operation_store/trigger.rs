// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::{HouseId, SlotHandle, hash::Fnv, weapons::ForceTarget};

/// Trigger identity stays attached to the operation through queue handoff.
#[derive(Clone, Copy)]
pub(crate) enum TriggerContext {
    Manual,
    Auto,
    Enqueue,
    Weapon(WeaponTrigger),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct WeaponTrigger {
    pub(crate) shooter: SlotHandle,
    pub(crate) target: ForceTarget,
    pub(crate) target_owner: Option<HouseId>,
    pub(crate) automatic: bool,
}

impl TriggerContext {
    pub(crate) fn weapon(self) -> Option<WeaponTrigger> {
        if let Self::Weapon(weapon) = self {
            Some(weapon)
        } else {
            None
        }
    }

    pub(crate) fn is_automatic(self) -> bool {
        !matches!(self, Self::Manual)
    }

    pub(crate) fn hash(self, h: &mut Fnv) {
        match self {
            Self::Manual => h.u8(0),
            Self::Auto => h.u8(1),
            Self::Enqueue => h.u8(2),
            Self::Weapon(weapon) => {
                h.u8(3);
                h.u32(weapon.shooter.slot);
                h.u32(weapon.shooter.generation);
                match weapon.target {
                    ForceTarget::Entity(entity) | ForceTarget::HostileEntity(entity) => {
                        h.u8(if matches!(weapon.target, ForceTarget::Entity(_)) {
                            0
                        } else {
                            1
                        });
                        h.u32(entity.slot);
                        h.u32(entity.generation);
                    }
                    ForceTarget::Cell(cell) => {
                        h.u8(2);
                        h.u32(cell.x as u32);
                        h.u32(cell.y as u32);
                    }
                    ForceTarget::Surface(target) => {
                        h.u8(3);
                        h.u32(u32::from(target.node.surface.0));
                        h.u32(target.node.cell.x as u32);
                        h.u32(target.node.cell.y as u32);
                        h.u64(target.position.x.to_bits() as u64);
                        h.u64(target.position.y.to_bits() as u64);
                    }
                }
                if let Some(owner) = weapon.target_owner {
                    h.u8(1);
                    h.u32(owner.0);
                } else {
                    h.u8(0);
                }
                h.u8(weapon.automatic as u8);
            }
        }
    }
}
