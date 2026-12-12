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
            / std::mem::size_of::<OverlayInstance>() as u64) as usize;
        let visible = textures.len().min(max_textures);
        if visible < textures.len() && !self.warned_overlay_limit {
            eprintln!(
                "HUD textures exceeded the GPU buffer limit; remaining textures were omitted"
            );
            self.warned_overlay_limit = true;
        } else if visible == textures.len() {
            self.warned_overlay_limit = false;
        }
        buffer_limit::bytes_for::<OverlayInstance>(visible, device.limits().max_buffer_size)?;
        self.overlay_instances.clear();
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
        // Protect and resolve each contiguous material once, even for large selections.
        let runs = textures[..visible].chunk_by(|a, b| Arc::ptr_eq(&a.frame, &b.frame));
        self.overlay_cache
            .begin_frame(runs.clone().map(|run| &run[0].frame));
        let mut material_failure = false;
        for run in runs {
            let texture = &run[0];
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
            self.overlay_materials
                .extend(std::iter::repeat_n(key, run.len()));
            for texture in run {
                let rect = texture.rect;
                let uv = texture.uv;
                if !(rect.into_iter().all(f32::is_finite) && uv.into_iter().all(f32::is_finite)) {
                    return Err("invalid overlay texture coordinates".into());
                }
                self.overlay_instances.push(OverlayInstance { rect, uv });
            }
        }
        if !material_failure {
            self.warned_overlay_material = false;
        }
        let bytes = bytemuck::cast_slice(&self.overlay_instances);
        if bytes.len() as u64 > self.overlay_capacity {
            self.overlay_capacity = buffer_limit::capacity(
                bytes.len() as u64,
                self.overlay_capacity,
                device.limits().max_buffer_size,
            )?;
            self.overlay_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("overlay texture instances"),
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
        run: std::ops::Range<usize>,
    ) {
        let Some(Some(key)) = self.overlay_materials.get(run.start) else {
            return;
        };
        pass.set_pipeline(&self.overlay);
        pass.set_bind_group(0, camera, &[]);
        pass.set_bind_group(1, &self.overlay_cache.entries[key].bind_group, &[]);
        pass.set_vertex_buffer(0, self.overlay_buffer.slice(..));
        let end = run.end.min(self.overlay_instances.len());
        pass.draw(0..6, run.start as u32..end as u32);
    }
}
