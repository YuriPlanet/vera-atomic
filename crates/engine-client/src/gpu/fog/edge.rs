// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Immutable edge-frame texture arrays, rebuilt only for a new asset generation.
#[cfg(feature = "app")]
use std::error::Error;
#[cfg(feature = "app")]
use std::sync::Arc;

/// The stock diamond starts with an empty row, then four more texels per
/// row to the equator. Continuous UVs can reach two texels outside each
/// upper shoulder. Extend those edges only for fully opaque diamonds.
/// Irregular, cropped and deliberately transparent masks are left intact.
#[cfg(feature = "app")]
fn diamond_upload(frame: &[u8], width: usize, height: usize) -> std::borrow::Cow<'_, [u8]> {
    use std::borrow::Cow;
    if height < 2 || !height.is_multiple_of(2) || width != 2 * height {
        return Cow::Borrowed(frame);
    }
    let mid = width / 2;
    for (y, row) in frame.chunks_exact(width).enumerate() {
        let radius = 2 * y.min(height - y);
        if row
            .iter()
            .enumerate()
            .any(|(x, &v)| (v != 254) != (mid - radius..mid + radius).contains(&x))
        {
            return Cow::Borrowed(frame);
        }
    }
    let mut pixels = frame.to_vec();
    for y in 0..height / 2 {
        let center = y * width + mid;
        let left = center - 2 * y;
        let right = center + 2 * y;
        pixels[left - 2..left].copy_from_slice(&frame[left + width - 2..left + width]);
        pixels[right..right + 2].copy_from_slice(&frame[right + width..right + width + 2]);
    }
    Cow::Owned(pixels)
}

pub(super) struct EdgeTexture {
    pub texture: wgpu::Texture,
    #[cfg(feature = "app")]
    source: Option<Arc<crate::visuals::FogMask>>,
}
impl EdgeTexture {
    pub fn empty(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let texture = Self::create(device, [1, 1], 1);
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &[254],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(1),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        Self {
            texture,
            #[cfg(feature = "app")]
            source: None,
        }
    }
    fn create(device: &wgpu::Device, size: [u32; 2], layers: u32) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("fog edge frames"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: layers,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        })
    }
    pub fn view(&self) -> wgpu::TextureView {
        self.texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        })
    }
    #[cfg(feature = "app")]
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        source: Option<&Arc<crate::visuals::FogMask>>,
    ) -> Result<bool, Box<dyn Error>> {
        if match (self.source.as_ref(), source) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        } {
            return Ok(false);
        }
        let Some(mask) = source else {
            *self = Self::empty(device, queue);
            return Ok(true);
        };
        let layers = u32::try_from(mask.frames.len())?;
        let size = [mask.width, mask.height];
        if size.contains(&0)
            || layers == 0
            || layers > device.limits().max_texture_array_layers
            || size
                .iter()
                .any(|&v| v > device.limits().max_texture_dimension_2d)
            || mask
                .frames
                .iter()
                .any(|frame| frame.len() as u64 != u64::from(size[0]) * u64::from(size[1]))
        {
            return Err("fog edge image exceeds GPU limits or has invalid frames".into());
        }
        let texture = Self::create(device, size, layers);
        // Frame 15 is the surrounded diamond. Its constant brightness can
        // be above zero (especially in the translucent sheet). Rebase only
        // uniform opaque fills so its edge meets the configured interior.
        let floor = mask
            .frames
            .get(15)
            .and_then(|fill| {
                let mut values = fill.iter().copied().filter(|&n| n != 254);
                let first = values.next()?;
                (first < 127 && values.all(|n| n == first)).then_some(first)
            })
            .unwrap_or(0);
        for (i, frame) in mask.frames.iter().enumerate() {
            let mut data = diamond_upload(frame, size[0] as usize, size[1] as usize);
            if floor != 0 {
                for v in data.to_mut().iter_mut().filter(|v| **v <= 127) {
                    let span = u16::from(127 - floor);
                    *v = ((u16::from(v.saturating_sub(floor)) * 127 + span / 2) / span) as u8;
                }
            }
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: i as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &data,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(size[0]),
                    rows_per_image: Some(size[1]),
                },
                wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
            );
        }
        self.texture = texture;
        self.source = Some(Arc::clone(mask));
        Ok(true)
    }
}
