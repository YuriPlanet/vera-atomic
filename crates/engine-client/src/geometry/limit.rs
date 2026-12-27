// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Limit dynamic upload size while preserving the HUD ahead of world effects.
use super::{Draw, Geometry};

impl<'a> Geometry<'a> {
    /// Retain complete triangles and keep overlay geometry before allocating the
    /// remaining allowance to world geometry. Commands retain their paint order.
    pub(crate) fn bounded_vertices(&self, max_vertices: usize) -> (Self, bool) {
        let max_vertices = max_vertices / 3 * 3;
        let boundary = self.world_clip.map_or(self.commands.len(), |(_, index)| {
            index.min(self.commands.len())
        });
        let dynamic_len = |command: &Draw| match command {
            Draw::Dynamic(r)
            | Draw::Effect(r)
            | Draw::SurfaceEffect(r)
            | Draw::WorldEffect(r)
            | Draw::WorldSurfaceEffect(r) => (r.end - r.start) as usize,
            _ => 0,
        };
        let hud_need = self.commands[boundary..]
            .iter()
            .map(dynamic_len)
            .sum::<usize>();
        let mut hud_left = hud_need.min(max_vertices) / 3 * 3;
        let mut world_left = max_vertices - hud_left;
        let mut vertices = Vec::with_capacity(self.vertices.len().min(max_vertices));
        let mut commands = Vec::with_capacity(self.commands.len());
        let mut fog_markers = Vec::with_capacity(vertices.capacity());
        let mut mapped_boundary = 0;
        let mut truncated = false;
        for (index, command) in self.commands.iter().enumerate() {
            if index == boundary {
                mapped_boundary = commands.len();
            }
            let remaining = if index < boundary {
                &mut world_left
            } else {
                &mut hud_left
            };
            let range = match command {
                Draw::Dynamic(range)
                | Draw::Effect(range)
                | Draw::SurfaceEffect(range)
                | Draw::WorldEffect(range)
                | Draw::WorldSurfaceEffect(range) => Some(range),
                _ => None,
            };
            if let Some(range) = range {
                let count = ((range.end - range.start) as usize).min(*remaining) / 3 * 3;
                truncated |= count < (range.end - range.start) as usize;
                *remaining -= count;
                if count == 0 {
                    continue;
                }
                let start = vertices.len() as u32;
                vertices.extend_from_slice(
                    &self.vertices[range.start as usize..range.start as usize + count],
                );
                fog_markers.extend(
                    (range.start as usize..range.start as usize + count)
                        .map(|i| self.fog_markers.get(i).copied().unwrap_or([0.0; 3])),
                );
                let range = start..vertices.len() as u32;
                commands.push(match command {
                    Draw::Dynamic(_) => Draw::Dynamic(range),
                    Draw::Effect(_) => Draw::Effect(range),
                    Draw::SurfaceEffect(_) => Draw::SurfaceEffect(range),
                    Draw::WorldEffect(_) => Draw::WorldEffect(range),
                    Draw::WorldSurfaceEffect(_) => Draw::WorldSurfaceEffect(range),
                    _ => unreachable!(),
                });
            } else {
                commands.push(command.clone());
            }
        }
        if boundary == self.commands.len() {
            mapped_boundary = commands.len();
        }
        let world_effect_vertices = commands
            .iter()
            .map(|command| match command {
                Draw::WorldEffect(range) | Draw::WorldSurfaceEffect(range) => {
                    (range.end - range.start) as usize
                }
                _ => 0,
            })
            .sum();
        (
            Self {
                vertices,
                commands,
                textures: self.textures.clone(),
                sprites: self.sprites,
                depth_range: self.depth_range,
                depth_mode: self.depth_mode,
                highest_band: self.highest_band,
                world_clip: self.world_clip.map(|(rect, _)| (rect, mapped_boundary)),
                vxl_fxaa: self.vxl_fxaa,
                fog: self.fog.clone(),
                light_stamps: self.light_stamps.clone(),
                dropped_stamps: self.dropped_stamps,
                fog_markers,
                waves: self.waves.clone(),
                dropped_waves: self.dropped_waves,
                world_effect_vertices,
            },
            truncated,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{geometry::Vertex, sprite::SpriteScene};

    #[test]
    fn gpu_limit_keeps_complete_hud_triangles_and_valid_ranges() {
        let scene = SpriteScene::default();
        let mut geometry = Geometry::empty(&scene);
        let world = Vertex {
            position: [0.0, 0.0],
            color: [1.0, 0.0, 0.0, 1.0],
            depth: 0.0,
        };
        let hud = Vertex {
            color: [0.0, 1.0, 0.0, 1.0],
            ..world
        };
        geometry.append_overlay(&[world; 6]);
        geometry.set_world_clip([0.0, 0.0, 10.0, 10.0]);
        geometry.append_overlay(&[hud; 6]);
        let (limited, truncated) = geometry.bounded_vertices(6);
        assert!(truncated);
        assert_eq!(limited.vertices, vec![hud; 6]);
        assert_eq!(limited.world_clip.unwrap().1, 0);
        assert_eq!(limited.commands, vec![Draw::Dynamic(0..6)]);
    }
}
