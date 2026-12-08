// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! HUD texture preparation and ordered overlay draws.
use super::*;
use crate::gpu::buffer_limit;

impl Sprites {
    pub(in crate::gpu) fn prepare_overlays(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        textures: &[crate::geometry::OverlayTexture],
    ) -> Result<(), Box<dyn Error>> {
        let max_textures = (device.limits().max_buffer_size
            / (6 * std::mem::size_of::<OverlayVertex>()) as u64)
            as usize;
        let visible = textures.len().min(max_textures);
        if visible < textures.len() && !self.warned_overlay_limit {
            eprintln!(
                "HUD textures exceeded the GPU buffer limit; remaining textures were omitted"
            );
            self.warned_overlay_limit = true;
        } else if visible == textures.len() {
            self.warned_overlay_limit = false;
        }
        let count = visible
            .checked_mul(6)
            .ok_or("overlay vertex count overflow")?;
        buffer_limit::bytes_for::<OverlayVertex>(count, device.limits().max_buffer_size)?;
        self.overlay_vertices.clear();
        self.overlay_materials.clear();
        // Keep cached textures while a caller still owns their frames.
        self.overlay_cache
            .entries
            .retain(|_, material| Arc::strong_count(&material.frame) > 1);
        self.overlay_cache.bytes = self
            .overlay_cache
            .entries
            .values()
            .map(|material| material.frame.rgba.len() + material.frame.depth.len() * 4)
            .sum();
        self.overlay_cache
            .begin_frame(textures.iter().take(visible).map(|texture| &texture.frame));
        let mut material_failure = false;
        for (index, texture) in textures.iter().enumerate() {
            if index >= visible {
                self.overlay_materials.push(None);
                continue;
            }
            if texture
                .rect
                .iter()
                .chain(&texture.uv)
                .any(|v| !v.is_finite())
            {
                return Err("invalid overlay texture coordinates".into());
            }
            let max_dimension = device.limits().max_texture_dimension_2d;
            let key = if texture.frame.width > max_dimension || texture.frame.height > max_dimension
            {
                Err("HUD texture exceeds device dimension limit".into())
            } else {
                self.overlay_cache.prepare_frame(&texture.frame, |frame| {
                    Self::material(device, queue, &self.layout, &self.sampler, frame)
                })
            };
            let key = match key {
                Ok(key) => Some(key),
                Err(error) => {
                    material_failure = true;
                    if !self.warned_overlay_material {
                        eprintln!("HUD texture unavailable: {error}");
                        self.warned_overlay_material = true;
                    }
                    None
                }
            };
            self.overlay_materials.push(key);
            let [x0, y0, x1, y1] = texture.rect;
            let [u0, v0, u1, v1] = texture.uv;
            let make = |position, uv| OverlayVertex {
                position,
                uv,
                depth: 0.0,
                opacity: 1.0,
                tint: [1.0; 3],
                lighting: [1.0; 4],
                fog_pos: [0.0; 3],
            };
            let corners = [
                make([x0, y0], [u0, v0]),
                make([x1, y0], [u1, v0]),
                make([x1, y1], [u1, v1]),
                make([x0, y1], [u0, v1]),
            ];
            self.overlay_vertices.extend_from_slice(&[
                corners[0], corners[1], corners[2], corners[0], corners[2], corners[3],
            ]);
        }
        if !material_failure {
            self.warned_overlay_material = false;
        }
        let bytes = bytemuck::cast_slice(&self.overlay_vertices);
        if bytes.len() as u64 > self.overlay_capacity {
            self.overlay_capacity = buffer_limit::capacity(
                bytes.len() as u64,
                self.overlay_capacity,
                device.limits().max_buffer_size,
            )?;
            self.overlay_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("overlay texture vertices"),
                size: self.overlay_capacity,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !bytes.is_empty() {
            queue.write_buffer(&self.overlay_buffer, 0, bytes);
        }
        Ok(())
    }

    pub(in crate::gpu) fn draw_overlay(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        camera: &wgpu::BindGroup,
        index: usize,
    ) {
        let Some(Some(key)) = self.overlay_materials.get(index) else {
            return;
        };
        pass.set_pipeline(&self.overlay);
        pass.set_bind_group(0, camera, &[]);
        pass.set_bind_group(1, &self.overlay_cache.entries[key].bind_group, &[]);
        pass.set_vertex_buffer(0, self.overlay_buffer.slice(..));
        let start = index as u32 * 6;
        pass.draw(start..start + 6, 0..1);
    }
}
