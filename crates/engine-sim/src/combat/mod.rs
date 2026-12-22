// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::*;

pub(crate) mod area_effects;
#[cfg(test)]
mod area_impact_tests;
#[cfg(test)]
mod area_rebound_tests;
#[cfg(test)]
mod area_reuse_tests;
#[cfg(test)]
mod area_sphere_tests;
#[cfg(test)]
mod area_surface_tests;
pub(crate) mod damage;
pub(crate) mod projectile;
pub(crate) mod projectile_math;
#[cfg(test)]
pub(crate) mod projectile_spatial_tests;
pub(crate) mod status;
pub(crate) mod weapons;
