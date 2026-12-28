// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Per-layer mount geometry, independent of simulated unit poses.
use super::{Animated, VisualLayer};

impl Animated {
    pub fn layer_anchor(&self, layer: &VisualLayer, now: u64, mut position: [f32; 3]) -> [f32; 3] {
        if let Some(recoil) = layer.recoil
            && let Some(elapsed) = self.firing_since.and_then(|start| now.checked_sub(start))
            && elapsed < recoil.duration()
        {
            let facing = if layer.turret_facing {
                self.entity.turret_facing.unwrap_or(self.entity.facing)
            } else {
                self.entity.facing
            };
            let angle = f32::from(facing) * std::f32::consts::TAU / 65_536.0;
            let (sin, cos) = angle.sin_cos();
            let offset = recoil.travel_cells(elapsed);
            position[0] -= cos * offset;
            position[1] -= sin * offset;
        }
        position
    }
}
