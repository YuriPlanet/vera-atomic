// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! SHP and synthetic images are immediate. Posed VXLs retain the recipe
//! until a CPU consumer actually asks for coverage or local depth.
use super::SpriteFrame;
#[cfg(feature = "app")]
use crate::visuals::voxel::{VoxelError, VoxelImage};
#[cfg(feature = "app")]
use std::sync::{Arc, OnceLock};

#[cfg(all(feature = "app", feature = "window"))]
type Row = Option<(u32, u32, f32)>;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Pixels {
    pub rgba: Vec<u8>,
    pub depth: Vec<f32>,
    #[cfg(all(feature = "app", feature = "window"))]
    support_rows: Vec<Row>,
}

impl Pixels {
    pub(super) fn new(rgba: Vec<u8>, depth: Vec<f32>) -> Self {
        Self {
            rgba,
            depth,
            #[cfg(all(feature = "app", feature = "window"))]
            support_rows: Vec::new(),
        }
    }

    #[cfg(all(feature = "app", feature = "window"))]
    fn index_rows(&mut self, width: u32, height: u32) {
        self.support_rows = vec![None; height as usize];
        for (index, (&local, pixel)) in self
            .depth
            .iter()
            .zip(self.rgba.as_chunks::<4>().0.iter())
            .enumerate()
        {
            if pixel[3] == 0 {
                continue;
            }
            let row = index / width as usize;
            let column = (index % width as usize) as u32;
            match &mut self.support_rows[row] {
                Some((start, end, min)) => {
                    *start = (*start).min(column);
                    *end = (*end).max(column + 1);
                    *min = f32::min(*min, local);
                }
                entry @ None => *entry = Some((column, column + 1, local)),
            }
        }
    }
}

#[cfg(feature = "app")]
pub(super) struct Deferred {
    image: VoxelImage,
    pixels: OnceLock<Pixels>,
}

#[derive(Clone)]
pub(super) enum Storage {
    Ready(Pixels),
    #[cfg(feature = "app")]
    Voxel(Arc<Deferred>),
}

impl std::fmt::Debug for Storage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ready(p) => p.fmt(f),
            #[cfg(feature = "app")]
            Self::Voxel(d) => f
                .debug_struct("Voxel")
                .field("resident", &d.pixels.get().is_some())
                .finish(),
        }
    }
}

impl PartialEq for Storage {
    fn eq(&self, other: &Self) -> bool {
        #[cfg(feature = "app")]
        if let (Self::Voxel(a), Self::Voxel(b)) = (self, other)
            && Arc::ptr_eq(a, b)
        {
            return true;
        }
        self.get() == other.get()
    }
}

impl Storage {
    pub(super) fn get(&self) -> &Pixels {
        match self {
            Self::Ready(pixels) => pixels,
            #[cfg(feature = "app")]
            Self::Voxel(d) => d.pixels.get_or_init(|| {
                // Plan::prepare proved the full work bound and validated
                // geometry before this frame entered the cache.
                let f = d.image.rasterize().expect("prevalidated voxel projection");
                #[cfg(all(feature = "app", feature = "window"))]
                {
                    let mut pixels = Pixels::new(f.rgba, f.depth);
                    pixels.index_rows(f.width, f.height);
                    pixels
                }
                #[cfg(not(feature = "window"))]
                Pixels::new(f.rgba, f.depth)
            }),
        }
    }

    pub(super) fn valid(&self, width: u32, height: u32) -> bool {
        match self {
            Self::Ready(p) => {
                let len = width as usize * height as usize;
                p.depth.len() == len
                    && p.rgba.len() == len * 4
                    && p.depth
                        .iter()
                        .zip(p.rgba.as_chunks::<4>().0.iter())
                        .all(|(&z, rgba)| rgba[3] == 0 || z.is_finite())
            }
            #[cfg(feature = "app")]
            Self::Voxel(d) => {
                d.image.plan.width == width as usize && d.image.plan.height == height as usize
            }
        }
    }

    #[cfg(all(feature = "app", feature = "window"))]
    pub(super) fn index_rows(&mut self, width: u32, height: u32) {
        if let Self::Ready(p) = self {
            p.index_rows(width, height);
        }
    }
}

impl SpriteFrame {
    #[cfg(feature = "app")]
    pub(crate) fn from_voxel(image: VoxelImage) -> Result<Self, VoxelError> {
        let [offset_x, offset_y] = image.offset;
        let plan = &image.plan;
        if !plan.can_defer() {
            let cpu = image.rasterize()?;
            let mut image = Self::new(
                cpu.width, cpu.height, offset_x, offset_y, cpu.rgba, cpu.depth,
            );
            image.voxel = true;
            return Ok(image);
        }
        let width = plan.width as u32;
        let height = plan.height as u32;
        // Bound every possibly covered row without forcing a CPU image
        // just for view-depth normalization.
        let top = image.row_depth(0);
        let bottom = image.row_depth(plan.height - 1);
        let mut depth_range = [top.min(bottom).min(0.), top.max(bottom).max(0.)];
        if let Some(surface) = image.mount() {
            depth_range[1] = depth_range[1].max(surface.upper(offset_y + height as i32 - 1));
        }
        let pixels = Storage::Voxel(Arc::new(Deferred {
            image,
            pixels: OnceLock::new(),
        }));
        Ok(Self {
            width,
            height,
            offset_x,
            offset_y,
            depth_range,
            pixels,
            sort_adjust: 0,
            facing_order: 0,
            vertical_depth: false,
            independent_depth: false,
            depth_only: false,
            voxel: true,
            writes_depth: true,
            unlit: false,
            transparent: false,
            blend: super::SpriteBlend::Color,
        })
    }

    #[cfg(all(feature = "app", feature = "window"))]
    pub(crate) fn voxel_request(&self) -> Option<&VoxelImage> {
        if let Storage::Voxel(d) = &self.pixels
            && d.pixels.get().is_none()
        {
            Some(&d.image)
        } else {
            None
        }
    }

    #[cfg(all(feature = "app", feature = "window"))]
    pub(crate) fn has_support(&self) -> bool {
        !self.writes_depth
            && match &self.pixels {
                Storage::Ready(p) => !p.support_rows.is_empty(),
                Storage::Voxel(_) => true,
            }
    }

    #[cfg(all(feature = "app", feature = "window"))]
    pub(crate) fn support_rows(&self) -> &[Row] {
        &self.pixels.get().support_rows
    }

    #[cfg(any(feature = "app", feature = "window"))]
    pub(crate) fn texture_bytes(&self) -> usize {
        self.width as usize * self.height as usize * 8
    }

    #[cfg(feature = "app")]
    pub(crate) fn cached_bytes(&self) -> usize {
        match &self.pixels {
            Storage::Ready(p) => {
                let bytes = p.rgba.capacity() + p.depth.capacity() * size_of::<f32>();
                #[cfg(feature = "window")]
                let bytes = bytes + p.support_rows.capacity() * size_of::<Row>();
                bytes
            }
            Storage::Voxel(d) => {
                // Budget even unmaterialized pixels, so a later pick never
                // exceeds the LRU's admission charge.
                let bytes = self.texture_bytes() + size_of::<Deferred>() + d.image.retained_bytes();
                #[cfg(feature = "window")]
                let bytes = bytes + self.height as usize * size_of::<Row>();
                bytes
            }
        }
    }
}
