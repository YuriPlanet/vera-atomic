// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded radar fog mask using the same source cells as terrain rasterization.
use super::{Minimap, terrain::Raster};
use crate::sprite::SpriteFrame;
use engine_render_proto::fog::{FogCell, FogView};
use std::sync::Arc;

pub(in crate::window) fn point_visible(
    view: Option<&FogView>,
    point: engine_render_proto::fx::Point,
) -> bool {
    view.is_none_or(|view| {
        view.get((point.x >> 32) as i32, (point.y >> 32) as i32) == FogCell::Visible
    })
}

pub(super) struct Mask {
    observer: u32,
    min: [i32; 2],
    size: [u32; 2],
    cells: Arc<[u8]>,
    image: Arc<SpriteFrame>,
    base: Arc<SpriteFrame>,
}

fn dim_srgb(value: u8) -> u8 {
    let srgb = f32::from(value) / 255.0;
    let linear = if srgb <= 0.04045 {
        srgb / 12.92
    } else {
        ((srgb + 0.055) / 1.055).powf(2.4)
    } * 0.5;
    let dim = if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    (dim * 255.0).round() as u8
}

fn make(raster: &Raster, view: &FogView) -> (Arc<SpriteFrame>, Arc<SpriteFrame>) {
    let width = raster.image.width;
    let height = raster.image.height;
    let mut rgba = vec![0; raster.owners.len() * 4];
    let mut base = raster.image.rgba().to_vec();
    let dim = std::array::from_fn::<_, 256, _>(|index| dim_srgb(index as u8));
    for ((pixel, base), owner) in rgba
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(base.as_chunks_mut::<4>().0)
        .zip(&raster.owners)
    {
        let state = owner
            .checked_sub(1)
            .and_then(|index| raster.cells.get(index as usize))
            .map_or(FogCell::Unexplored, |[x, y]| view.get(*x, *y));
        pixel[3] = match state {
            FogCell::Unexplored => 255,
            FogCell::Fog | FogCell::Visible => 0,
        };
        match state {
            FogCell::Unexplored => *base = [0, 0, 0, 255],
            FogCell::Fog => {
                for channel in &mut base[..3] {
                    *channel = dim[*channel as usize];
                }
            }
            FogCell::Visible => {}
        }
    }
    let image = |rgba| {
        Arc::new(SpriteFrame::new(
            width,
            height,
            0,
            0,
            rgba,
            vec![0.0; raster.owners.len()],
        ))
    };
    (image(rgba), image(base))
}

impl Minimap {
    pub(super) fn fog_mask(&mut self, view: &FogView) -> Arc<SpriteFrame> {
        let cached = self.fog_mask.as_ref().is_some_and(|mask| {
            mask.observer == view.observer
                && mask.min == view.min
                && mask.size == [view.width, view.height]
                && (Arc::ptr_eq(&mask.cells, &view.cells) || mask.cells == view.cells)
        });
        if !cached {
            let (image, base) = make(&self.raster, view);
            self.fog_mask = Some(Mask {
                observer: view.observer,
                min: view.min,
                size: [view.width, view.height],
                cells: Arc::clone(&view.cells),
                image,
                base,
            });
        }
        Arc::clone(&self.fog_mask.as_ref().expect("mask initialized").image)
    }

    pub(super) fn fog_base(&mut self, view: &FogView) -> Arc<SpriteFrame> {
        self.fog_mask(view);
        Arc::clone(&self.fog_mask.as_ref().expect("mask initialized").base)
    }
}
