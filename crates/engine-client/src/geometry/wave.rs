// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Screen-space offsets with world-space depth and fog anchors.
use super::*;
pub(crate) const MAX_VERTICES: usize = 128 * 12;
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct Sample {
    pub pos: [f32; 4],          // XY, view depth, side
    pub fog_phase: [f32; 4],    // cell XY, phase, fade
    pub displacement: [f32; 4], // lateral amplitude XY, corresponding cell delta
    pub tint: [f32; 4],
}
impl Geometry<'_> {
    pub(crate) fn append_wave(&mut self, polygon: &[Sample]) {
        if self.waves.len() + polygon.len() > MAX_VERTICES
            || self.world_effect_remaining() < polygon.len()
        {
            self.dropped_waves += 1;
            return;
        }
        for p in polygon {
            self.depth_range[0] = self.depth_range[0].min(p.pos[2]);
            self.depth_range[1] = self.depth_range[1].max(p.pos[2]);
        }
        self.world_effect_vertices += polygon.len();
        self.waves.extend_from_slice(polygon);
    }
}
