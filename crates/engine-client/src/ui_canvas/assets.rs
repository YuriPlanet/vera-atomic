// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-only named images, bounded decoding and reusable screen quads.
mod accent;
use super::{
    budget::HudBudget,
    model::{CanvasConfig, ImageMode, ImageSpec, Widget},
};
use crate::{sidebar::SidebarDraw, sprite::SpriteFrame};
use engine_assets::{AssetError, SharedBytes, pal_file::Palette, shp_file::ShpFile};
use std::{collections::BTreeMap, sync::Arc};

const MAX_BYTES: usize = 4 * 1024 * 1024;
const MAX_PIXELS: usize = 4 * 1024 * 1024;
const CACHE_BYTES: usize = 64 * 1024 * 1024;
const MAX_QUADS: usize = 4096;
const MAX_FRAMES: usize = 4096;

/// The application owns the archive order and the lifetime of the underlying sources.
pub trait CanvasAssetSource {
    fn read(
        &self,
        archives: Option<&str>,
        name: &str,
        max_bytes: usize,
    ) -> Result<Option<SharedBytes>, AssetError>;
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct FrameKey {
    group: usize,
    frame: u32,
}

struct ImageGroup {
    archives: Option<String>,
    image: String,
    palette: Option<String>,
    tint: Option<[u8; 4]>,
    accent: Option<[u8; 4]>,
    accent_from: Option<[u8; 3]>,
    frames: Vec<Option<Arc<SpriteFrame>>>,
}

impl ImageGroup {
    fn matches(&self, spec: &ImageSpec) -> bool {
        self.archives == spec.archive
            && Some(self.image.as_str()) == spec.image.as_deref()
            && self.palette == spec.palette
            && self.tint == spec.tint
            && self.accent == spec.accent
            && self.accent_from == spec.accent_from
    }
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct SliceKey {
    source: FrameKey,
    rect: [u32; 4],
}

struct TilePlacement {
    src: [u32; 4],
    dst: [f32; 4],
    clip: [f32; 4],
    scale: f32,
    repeat: [bool; 2],
}

struct NinePlacement {
    insets: [u32; 4],
    dst: [f32; 4],
    clip: [f32; 4],
    scale: f32,
}

/// One cache per loaded canvas/source generation. Recreate after a source change.
#[derive(Default)]
pub struct CanvasAssets {
    groups: Vec<ImageGroup>,
    slices: BTreeMap<SliceKey, Arc<SpriteFrame>>,
    frame_count: usize,
    bytes: usize,
}

impl CanvasAssets {
    /// True only when at least one configured visual can request named art.
    pub fn needs_assets(config: &CanvasConfig) -> bool {
        fn named(spec: &ImageSpec) -> bool {
            spec.image.is_some()
        }
        config.images.values().any(named)
            || config.nodes.iter().any(|node| match &node.widget {
                Widget::Image(spec) => named(spec),
                Widget::Button(button) => button.image.as_ref().is_some_and(named),
                Widget::SlotGrid(grid) => [
                    &grid.row_chrome,
                    &grid.clock_overlay,
                    &grid.hold_badge,
                    &grid.disabled_overlay,
                ]
                .into_iter()
                .flatten()
                .any(named),
                Widget::CounterBar(bar) => bar.image.as_ref().is_some_and(named),
                Widget::Minimap(map) => map.mask.as_ref().is_some_and(named),
                _ => false,
            })
    }

    /// Preload every referenced image group once, then release the source.
    pub fn preload(config: &CanvasConfig, source: &impl CanvasAssetSource) -> Self {
        let mut assets = Self::default();
        // A theme may use the same source art with different color accents.
        for layout in config.layouts.values() {
            if let Some(button) = &layout.dialog.button {
                assets.preload_image(source, button);
            }
        }
        for spec in config.images.values() {
            assets.preload_image(source, spec);
        }
        for node in &config.nodes {
            match &node.widget {
                Widget::Image(spec) => assets.preload_image(source, spec),
                Widget::Button(button) => {
                    if let Some(spec) = &button.image {
                        assets.preload_image(source, spec);
                    }
                }
                Widget::SlotGrid(grid) => {
                    for spec in [
                        &grid.row_chrome,
                        &grid.clock_overlay,
                        &grid.hold_badge,
                        &grid.disabled_overlay,
                    ]
                    .into_iter()
                    .flatten()
                    {
                        assets.preload_image(source, spec);
                    }
                }
                Widget::CounterBar(bar) => {
                    if let Some(spec) = &bar.image {
                        assets.preload_image(source, spec);
                    }
                }
                Widget::Minimap(map) => {
                    if let Some(spec) = &map.mask {
                        assets.preload_image(source, spec);
                    }
                }
                _ => {}
            }
        }
        assets
    }

    /// Preload a standalone named image when a caller does not own a full canvas.
    pub fn preload_image(&mut self, source: &impl CanvasAssetSource, spec: &ImageSpec) {
        let Some(image) = &spec.image else {
            return;
        };
        if self.groups.iter().any(|group| group.matches(spec)) {
            return;
        }
        let mut group = ImageGroup {
            archives: spec.archive.clone(),
            image: image.clone(),
            palette: spec.palette.clone(),
            tint: spec.tint,
            accent: spec.accent,
            accent_from: spec.accent_from,
            frames: Vec::new(),
        };
        let Some(palette) = &spec.palette else {
            let left = (CACHE_BYTES.saturating_sub(self.bytes) / 8).min(MAX_PIXELS);
            if self.frame_count < MAX_FRAMES
                && left > 0
                && image.to_ascii_lowercase().ends_with(".pcx")
                && let Some(bytes) = source
                    .read(group.archives.as_deref(), image, MAX_BYTES)
                    .ok()
                    .flatten()
                && let Some(mut art) = engine_assets::hud::pcx(&bytes, left)
            {
                accent::apply(&mut art.rgba, spec);
                tint_pixels(&mut art.rgba, spec.tint);
                let pixels = art.rgba.len() / 4;
                let frame =
                    SpriteFrame::new(art.width, art.height, 0, 0, art.rgba, vec![0.; pixels]);
                group.frames.push(Some(Arc::new(frame)));
                self.bytes += pixels * 8;
                self.frame_count += 1;
            }
            self.groups.push(group);
            return;
        };
        let Some(pal) = source
            .read(group.archives.as_deref(), palette, 768)
            .ok()
            .flatten()
            .and_then(|data| Palette::from_bytes(&data).ok())
        else {
            self.groups.push(group);
            return;
        };
        let Some(data) = source
            .read(group.archives.as_deref(), image, MAX_BYTES)
            .ok()
            .flatten()
        else {
            self.groups.push(group);
            return;
        };
        let Ok(shp) = ShpFile::from_bytes_bounded(&data, MAX_PIXELS) else {
            self.groups.push(group);
            return;
        };
        for index in 0..shp
            .frames
            .len()
            .min(MAX_FRAMES.saturating_sub(self.frame_count))
        {
            let Some(frame) = decode_frame(&shp, &pal, index, spec) else {
                continue;
            };
            let cost = frame
                .rgba()
                .len()
                .saturating_add(frame.depth().len().saturating_mul(4));
            if self.bytes.saturating_add(cost) > CACHE_BYTES {
                break;
            }
            self.bytes += cost;
            if group.frames.len() <= index {
                group.frames.resize_with(index + 1, || None);
            }
            group.frames[index] = Some(Arc::new(frame));
            self.frame_count += 1;
        }
        self.groups.push(group);
    }

    fn frame(&self, spec: &ImageSpec, frame: u32) -> Option<(FrameKey, Arc<SpriteFrame>)> {
        let index = self.groups.iter().position(|group| group.matches(spec))?;
        self.groups[index]
            .frames
            .get(frame as usize)
            .and_then(Clone::clone)
            .map(|image| {
                (
                    FrameKey {
                        group: index,
                        frame,
                    },
                    image,
                )
            })
    }

    #[cfg(feature = "window")]
    pub(crate) fn image_size(&self, spec: &ImageSpec) -> Option<[u32; 2]> {
        let image = self.frame(spec, spec.frame)?.1;
        Some([image.width, image.height])
    }

    /// Number of retained frames for this image group, for progress-driven visuals.
    pub fn frame_count(&self, spec: &ImageSpec) -> usize {
        self.groups
            .iter()
            .find(|group| group.matches(spec))
            .map_or(0, |group| group.frames.len())
    }

    fn slice(
        &mut self,
        key: &FrameKey,
        image: &Arc<SpriteFrame>,
        rect: [u32; 4],
    ) -> Option<Arc<SpriteFrame>> {
        if rect == [0, 0, image.width, image.height] {
            return Some(Arc::clone(image));
        }
        let slice = SliceKey { source: *key, rect };
        if let Some(image) = self.slices.get(&slice) {
            return Some(Arc::clone(image));
        }
        let [left, top, right, bottom] = rect;
        if left >= right || top >= bottom || right > image.width || bottom > image.height {
            return None;
        }
        let width = right - left;
        let height = bottom - top;
        let pixels = (width as usize).checked_mul(height as usize)?;
        let cost = pixels.checked_mul(8)?;
        if self.bytes.saturating_add(cost) > CACHE_BYTES {
            return None;
        }
        let mut rgba = Vec::with_capacity(pixels * 4);
        for y in top..bottom {
            let start = ((y * image.width + left) * 4) as usize;
            let end = start + width as usize * 4;
            rgba.extend_from_slice(&image.rgba()[start..end]);
        }
        let frame = Arc::new(SpriteFrame::new(
            width,
            height,
            0,
            0,
            rgba,
            vec![0.0; pixels],
        ));
        self.bytes += cost;
        self.slices.insert(slice, Arc::clone(&frame));
        Some(frame)
    }

    /// Draw one visual in input order. Invalid or absent resources use its fallback color.
    /// `pixel_scale` maps source pixels to screen pixels for tiled and sliced art.
    pub fn draw(
        &mut self,
        spec: &ImageSpec,
        frame: Option<u32>,
        rect: [f32; 4],
        clip: [f32; 4],
        pixel_scale: f32,
    ) -> Vec<SidebarDraw> {
        self.draw_budgeted(
            spec,
            frame,
            rect,
            clip,
            pixel_scale,
            &mut HudBudget::new(MAX_QUADS),
        )
    }

    /// Expand an image against the caller's shared per-frame allowance.
    pub fn draw_budgeted(
        &mut self,
        spec: &ImageSpec,
        frame: Option<u32>,
        rect: [f32; 4],
        clip: [f32; 4],
        pixel_scale: f32,
        budget: &mut HudBudget,
    ) -> Vec<SidebarDraw> {
        if rect.iter().chain(&clip).any(|v| !v.is_finite())
            || !pixel_scale.is_finite()
            || pixel_scale <= 0.0
            || rect[2] <= rect[0]
            || rect[3] <= rect[1]
        {
            return Vec::new();
        }
        if budget.remaining() == 0 {
            budget.take(1);
            return Vec::new();
        }
        let selected = frame.unwrap_or(spec.frame);
        let Some((key, image)) = self.frame(spec, selected).or_else(|| {
            (selected != spec.frame)
                .then(|| self.frame(spec, spec.frame))
                .flatten()
        }) else {
            return if budget.take(1) == 1 {
                fallback(rect, clip, spec.fallback_color)
            } else {
                Vec::new()
            };
        };
        if image.width > crate::sprite::MAX_SPRITE_FRAME_EXTENT
            && spec.mode != ImageMode::SplitStretchX
        {
            return if budget.take(1) == 1 {
                fallback(rect, clip, spec.fallback_color)
            } else {
                Vec::new()
            };
        }
        match spec.mode {
            ImageMode::Native => {
                if budget.take(1) == 0 {
                    return Vec::new();
                }
                vec![SidebarDraw::Texture {
                    rect: [
                        rect[0],
                        rect[1],
                        rect[0] + image.width as f32 * pixel_scale,
                        rect[1] + image.height as f32 * pixel_scale,
                    ],
                    clip: intersect(clip, rect),
                    image,
                }]
            }
            ImageMode::Image => {
                let scale = ((rect[2] - rect[0]) / image.width as f32)
                    .min((rect[3] - rect[1]) / image.height as f32);
                let width = image.width as f32 * scale;
                let height = image.height as f32 * scale;
                let x = rect[0] + (rect[2] - rect[0] - width) * 0.5;
                let y = rect[1] + (rect[3] - rect[1] - height) * 0.5;
                if budget.take(1) == 0 {
                    return Vec::new();
                }
                vec![SidebarDraw::Texture {
                    rect: [x, y, x + width, y + height],
                    clip: intersect(clip, rect),
                    image,
                }]
            }
            ImageMode::TileX | ImageMode::TileXInset | ImageMode::TileY => self
                .tile(
                    &key,
                    &image,
                    TilePlacement {
                        src: [0, 0, image.width, image.height],
                        dst: if spec.mode == ImageMode::TileXInset {
                            [
                                rect[0],
                                rect[1],
                                (rect[2] - spec.insets[2] as f32 * pixel_scale).max(rect[0]),
                                rect[3],
                            ]
                        } else {
                            rect
                        },
                        clip,
                        scale: pixel_scale,
                        repeat: [spec.mode != ImageMode::TileY, spec.mode == ImageMode::TileY],
                    },
                    budget,
                )
                .unwrap_or_else(|| {
                    if budget.take(1) == 1 {
                        fallback(rect, clip, spec.fallback_color)
                    } else {
                        Vec::new()
                    }
                }),
            ImageMode::NineSlice => self
                .nine(
                    &key,
                    &image,
                    NinePlacement {
                        insets: spec.insets,
                        dst: rect,
                        clip,
                        scale: pixel_scale,
                    },
                    budget,
                )
                .unwrap_or_else(|| {
                    if budget.take(1) == 1 {
                        fallback(rect, clip, spec.fallback_color)
                    } else {
                        Vec::new()
                    }
                }),
            ImageMode::SplitStretchX => {
                let split = spec.insets[0];
                let end = (rect[2] - spec.insets[2] as f32 * pixel_scale).max(rect[0]);
                let width = end - rect[0];
                let native_width = image.width as f32 * pixel_scale;
                let clip = intersect(clip, [rect[0], rect[1], end, rect[3]]);
                if split == 0 || split >= image.width || width <= 0.0 {
                    return Vec::new();
                }
                let bottom = rect[1] + image.height as f32 * pixel_scale;
                // A wide source is retained on CPU only. Reusable, source-aligned
                // pages avoid viewport-sized cache entries and oversized GPU frames.
                let mut out = Vec::new();
                let mut append = |from: u32, to: u32, start: f32, stop: f32| {
                    let step = (stop - start) / (to - from) as f32;
                    let mut left = from;
                    while left < to {
                        let right = to.min(left + crate::sprite::MAX_SPRITE_FRAME_EXTENT);
                        let x = start + (left - from) as f32 * step;
                        let r = if right == to {
                            stop
                        } else {
                            start + (right - from) as f32 * step
                        };
                        if r > clip[0] && x < clip[2] && budget.take(1) == 1 {
                            let Some(page) =
                                self.slice(&key, &image, [left, 0, right, image.height])
                            else {
                                return false;
                            };
                            out.push(SidebarDraw::Texture {
                                rect: [x, rect[1], r, bottom],
                                clip,
                                image: page,
                            });
                        }
                        left = right;
                    }
                    true
                };
                let complete = if width <= native_width {
                    append(0, image.width, rect[0], rect[0] + native_width)
                } else {
                    let middle = rect[0] + split as f32 * pixel_scale;
                    append(0, split, rect[0], middle) && append(split, image.width, middle, end)
                };
                if !complete {
                    out.clear()
                }
                out
            }
        }
    }

    fn tile(
        &mut self,
        key: &FrameKey,
        image: &Arc<SpriteFrame>,
        placement: TilePlacement,
        budget: &mut HudBudget,
    ) -> Option<Vec<SidebarDraw>> {
        let TilePlacement {
            src,
            dst,
            clip,
            scale,
            repeat: [repeat_x, repeat_y],
        } = placement;
        let slice = self.slice(key, image, src)?;
        let tile_w = slice.width as f32 * scale;
        let tile_h = slice.height as f32 * scale;
        if tile_w <= 0.0 || tile_h <= 0.0 {
            return None;
        }
        let columns = if repeat_x {
            ((dst[2] - dst[0]) / tile_w).ceil() as usize
        } else {
            1
        };
        let rows = if repeat_y {
            ((dst[3] - dst[1]) / tile_h).ceil() as usize
        } else {
            1
        };
        let count = budget.take(columns.saturating_mul(rows));
        let clip = intersect(clip, dst);
        let mut out = Vec::with_capacity(count);
        for index in 0..count {
            let row = index / columns;
            let col = index % columns;
            let x = if repeat_x {
                dst[0] + col as f32 * tile_w
            } else {
                dst[0] + (dst[2] - dst[0] - tile_w) * 0.5
            };
            let y = if repeat_y {
                dst[1] + row as f32 * tile_h
            } else {
                dst[1] + (dst[3] - dst[1] - tile_h) * 0.5
            };
            out.push(SidebarDraw::Texture {
                rect: [x, y, x + tile_w, y + tile_h],
                clip,
                image: Arc::clone(&slice),
            });
        }
        Some(out)
    }

    fn nine(
        &mut self,
        key: &FrameKey,
        image: &Arc<SpriteFrame>,
        placement: NinePlacement,
        budget: &mut HudBudget,
    ) -> Option<Vec<SidebarDraw>> {
        let NinePlacement {
            insets,
            dst,
            clip,
            scale,
        } = placement;
        let [left, top, right, bottom] = insets;
        if left.checked_add(right)? >= image.width || top.checked_add(bottom)? >= image.height {
            return None;
        }
        let width = dst[2] - dst[0];
        let height = dst[3] - dst[1];
        let scale = scale
            .min(width / (left + right).max(1) as f32)
            .min(height / (top + bottom).max(1) as f32);
        let sx = [0, left, image.width - right, image.width];
        let sy = [0, top, image.height - bottom, image.height];
        let dx = [
            dst[0],
            dst[0] + left as f32 * scale,
            dst[2] - right as f32 * scale,
            dst[2],
        ];
        let dy = [
            dst[1],
            dst[1] + top as f32 * scale,
            dst[3] - bottom as f32 * scale,
            dst[3],
        ];
        let mut out = Vec::new();
        for y in 0..3 {
            for x in 0..3 {
                if sx[x] == sx[x + 1]
                    || sy[y] == sy[y + 1]
                    || dx[x] >= dx[x + 1]
                    || dy[y] >= dy[y + 1]
                {
                    continue;
                }
                out.extend(self.tile(
                    key,
                    image,
                    TilePlacement {
                        src: [sx[x], sy[y], sx[x + 1], sy[y + 1]],
                        dst: [dx[x], dy[y], dx[x + 1], dy[y + 1]],
                        clip,
                        scale,
                        repeat: [x == 1, y == 1],
                    },
                    budget,
                )?);
            }
        }
        Some(out)
    }
}

use super::layout::intersect;

fn fallback(rect: [f32; 4], clip: [f32; 4], color: Option<[u8; 4]>) -> Vec<SidebarDraw> {
    let rect = intersect(rect, clip);
    match color {
        Some(color) if rect[0] < rect[2] && rect[1] < rect[3] => vec![SidebarDraw::Rect {
            rect,
            color: color.map(|value| f32::from(value) / 255.0),
        }],
        _ => Vec::new(),
    }
}

fn tint_pixels(rgba: &mut [u8], tint: Option<[u8; 4]>) {
    if let Some(tint) = tint {
        for pixel in rgba.as_chunks_mut::<4>().0 {
            for channel in 0..4 {
                pixel[channel] =
                    ((u16::from(pixel[channel]) * u16::from(tint[channel]) + 127) / 255) as u8;
            }
        }
    }
}

fn decode_frame(
    shp: &ShpFile,
    palette: &Palette,
    index: usize,
    spec: &ImageSpec,
) -> Option<SpriteFrame> {
    let frame = shp.frames.get(index)?;
    let (width, height) = (usize::from(shp.width), usize::from(shp.height));
    let pixels = width.checked_mul(height)?;
    if width == 0
        || height == 0
        || width > 8192
        || height > crate::sprite::MAX_SPRITE_FRAME_EXTENT as usize
        || pixels > MAX_PIXELS
        || usize::from(frame.frame_x) + usize::from(frame.frame_width) > width
        || usize::from(frame.frame_y) + usize::from(frame.frame_height) > height
    {
        return None;
    }
    let mut rgba = shp.frame_to_rgba(index, palette).ok()?;
    accent::apply(&mut rgba, spec);
    tint_pixels(&mut rgba, spec.tint);
    let mut canvas = vec![0; pixels * 4];
    let row = usize::from(frame.frame_width) * 4;
    for y in 0..usize::from(frame.frame_height) {
        let at = ((usize::from(frame.frame_y) + y) * width + usize::from(frame.frame_x)) * 4;
        canvas[at..at + row].copy_from_slice(&rgba[y * row..(y + 1) * row]);
    }
    Some(SpriteFrame::new(
        width as u32,
        height as u32,
        0,
        0,
        canvas,
        vec![0.0; pixels],
    ))
}

#[cfg(test)]
#[path = "assets_tests.rs"]
mod tests;
