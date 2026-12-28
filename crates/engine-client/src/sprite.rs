// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Client-owned sprite images and world-space instances.
use engine_render_proto::Handle;
use std::sync::Arc;
pub(crate) mod depth;
mod pixels;
use pixels::{Pixels, Storage};

pub(crate) const MAX_SPRITE_FRAME_EXTENT: u32 = 2048;

/// Placeholder-scene view-depth. Use `Geometry::depth_at` for a live scene.
pub fn world_depth([x, y, z]: [f32; 3]) -> f32 {
    (x + y) * 15.0 + z * (15.0 / (13.0 / 32.0))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DepthMode {
    Art,
    Placeholder,
}

impl DepthMode {
    pub(crate) fn at(self, position: [f32; 3]) -> f32 {
        match self {
            Self::Art => (position[0] + position[1]) * 15.0,
            Self::Placeholder => world_depth(position),
        }
    }
}

/// Transform view-depth to wgpu's 0..1 range. Smaller values are nearer.
pub fn gpu_depth(depth: f32, range: [f32; 2]) -> f32 {
    (1.0 - (depth - range[0]) / (range[1] - range[0]).max(1.0)).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpriteBlend {
    Color,
    Darken,
    ProjectedShadow,
    TerrainDarken,
    #[cfg(feature = "window")]
    TerrainColor,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SpriteFrame {
    sort_adjust: i32,
    pub(crate) facing_order: i8,
    vertical_depth: bool,
    /// Standalone art may follow an entity position without sharing its depth plane.
    pub(crate) independent_depth: bool,
    pub(crate) depth_only: bool,
    // Retained after CPU picking, clipping and upload of an already resident VXL.
    pub(crate) voxel: bool,
    writes_depth: bool,
    /// Keep semantic palette colours independent of world and owner tint.
    pub(crate) unlit: bool,
    pub width: u32,
    pub height: u32,
    /// Image origin in pixels relative to the projected entity anchor.
    pub offset_x: i32,
    pub offset_y: i32,
    pixels: Storage,
    depth_range: [f32; 2],
    transparent: bool,
    blend: SpriteBlend,
}

impl SpriteFrame {
    /// Construct an immutable image and compute its opaque depth bounds once.
    pub fn new(
        width: u32,
        height: u32,
        offset_x: i32,
        offset_y: i32,
        rgba: Vec<u8>,
        depth: Vec<f32>,
    ) -> Self {
        let mut depth_range = [0.0_f32, 0.0_f32];
        let mut transparent = false;
        for (&local, pixel) in depth.iter().zip(rgba.as_chunks::<4>().0.iter()) {
            transparent |= pixel[3] > 0 && pixel[3] < 255;
            if pixel[3] != 0 && local.is_finite() {
                depth_range[0] = depth_range[0].min(local);
                depth_range[1] = depth_range[1].max(local);
            }
        }
        Self {
            sort_adjust: 0,
            facing_order: 0,
            vertical_depth: false,
            independent_depth: false,
            depth_only: false,
            voxel: false,
            writes_depth: true,
            unlit: false,
            width,
            height,
            offset_x,
            offset_y,
            pixels: Storage::Ready(Pixels::new(rgba, depth)),
            depth_range,
            transparent,
            blend: SpriteBlend::Color,
        }
    }

    /// Treat alpha as a destination-darkening mask instead of sprite color.
    pub fn with_darken(mut self) -> Self {
        self.blend = SpriteBlend::Darken;
        self
    }

    #[cfg(feature = "app")]
    pub(crate) fn with_terrain_darken(mut self) -> Self {
        self.blend = SpriteBlend::TerrainDarken;
        self
    }

    #[cfg(feature = "window")]
    pub(crate) fn terrain_darken(&self) -> bool {
        matches!(
            self.blend,
            SpriteBlend::TerrainDarken | SpriteBlend::TerrainColor
        )
    }

    #[cfg(feature = "window")]
    pub(crate) fn with_terrain_color(mut self) -> Self {
        self.blend = SpriteBlend::TerrainColor;
        self
    }

    #[cfg(feature = "app")]
    pub(crate) fn with_projected_shadow(mut self) -> Self {
        self.blend = SpriteBlend::ProjectedShadow;
        self
    }
    pub(crate) fn projected_shadow(&self) -> bool {
        self.blend == SpriteBlend::ProjectedShadow
    }
    pub(crate) fn darken(&self) -> bool {
        self.projected_shadow()
            || matches!(self.blend, SpriteBlend::Darken | SpriteBlend::TerrainDarken)
    }

    pub fn rgba(&self) -> &[u8] {
        &self.pixels.get().rgba
    }

    pub(crate) fn with_world_depth(mut self, vertical: bool, writes: bool) -> Self {
        self.vertical_depth = vertical;
        self.writes_depth = writes;
        #[cfg(all(feature = "app", feature = "window"))]
        if !writes && self.valid() {
            self.pixels.index_rows(self.width, self.height);
        }
        self
    }

    pub(crate) fn vertical_depth(&self) -> bool {
        self.vertical_depth
    }
    pub(crate) fn writes_depth(&self) -> bool {
        self.writes_depth
    }
    pub(crate) fn with_sort_adjust(mut self, value: i32) -> Self {
        self.sort_adjust = value;
        self
    }

    pub(crate) fn sort_adjust(&self) -> f32 {
        self.sort_adjust as f32
    }

    pub fn depth(&self) -> &[f32] {
        &self.pixels.get().depth
    }

    pub(crate) fn depth_range(&self) -> [f32; 2] {
        self.depth_range
    }

    pub fn valid(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.width <= MAX_SPRITE_FRAME_EXTENT
            && self.height <= MAX_SPRITE_FRAME_EXTENT
            && self.pixels.valid(self.width, self.height)
    }

    /// Return a copy whose rows at or below `visible_rows` are transparent.
    /// Used by presentation-only sinking; source frames remain untouched.
    #[cfg(feature = "window")]
    pub(crate) fn clipped(&self, visible_rows: u32) -> Self {
        let source = self.pixels.get();
        let mut rgba = source.rgba.clone();
        let mut depth = source.depth.clone();
        let rows = (visible_rows as usize).min(self.height as usize);
        let first = rows * self.width as usize;
        for index in first..rgba.len() / 4 {
            rgba[index * 4 + 3] = 0;
            depth[index] = 0.0;
        }
        let mut out = self.clone();
        out.pixels = Storage::Ready(Pixels::new(rgba, depth));
        out.transparent = false;
        out.depth_range = [0.0, 0.0];
        for (&local, pixel) in out
            .pixels
            .get()
            .depth
            .iter()
            .zip(out.pixels.get().rgba.as_chunks::<4>().0.iter())
        {
            if pixel[3] > 0 {
                out.transparent |= pixel[3] < 255;
                if local.is_finite() {
                    out.depth_range[0] = out.depth_range[0].min(local);
                    out.depth_range[1] = out.depth_range[1].max(local);
                }
            }
        }
        out
    }
}

/// Order independent of map dimensions. Pixels in each band retain their
/// normal terrain-relative depth and the same per-entity painter ordering.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum DisplayBand {
    /// Visible underground transitions precede water-level painters.
    Underground,
    /// Terrain-tested painters submitted before ground structures and movers.
    Surface,
    #[default]
    Ground,
    Air,
    Top,
}

impl DisplayBand {
    /// Lower bands share terrain depth and never raise its depth barrier.
    #[cfg(feature = "window")]
    pub(crate) fn interval(self) -> u8 {
        match self {
            Self::Underground | Self::Surface | Self::Ground => 0,
            Self::Air => 1,
            Self::Top => 2,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SpriteInstance {
    pub entity: Handle,
    pub frame: Arc<SpriteFrame>,
    /// Absolute world x, y, z in cell units.
    pub position: [f32; 3],
    pub opacity: f32,
    /// Presentation-only RGB multiplier; picking and depth are unchanged.
    pub tint: [f32; 3],
    /// Bits set in the lit sRGB channels, before shroud and fog. No palette mutation.
    pub color_mask: [u8; 3],
    /// Map RGB multipliers and scalar intensity, kept independent on the GPU.
    pub lighting: [f32; 4],
    /// Primary artwork anchors entity selection and health bars exactly once.
    pub primary: bool,
    /// A non-pickable part still occludes items behind its visible pixels.
    pub pickable: bool,
    /// Ground decoration is ignored by entity picking.
    pub pick_through: bool,
    /// A body and its attachments share a band, projected shadows do not.
    pub band: DisplayBand,
    /// Presentation-only depth adjustment for mobile artwork.
    pub depth_offset: f32,
    /// Placement previews and observer-owned units admitted in shroud may bypass fog.
    pub ignore_fog: bool,
}

impl SpriteInstance {
    pub(crate) fn pixel_depth(
        &self,
        point: [f32; 2],
        depth_mode: DepthMode,
        bottom: f32,
    ) -> Option<f32> {
        let item = self;
        let projected = crate::project(item.position[0], item.position[1], item.position[2]);
        let x = (point[0] - projected[0] - item.frame.offset_x as f32).floor();
        let y = (point[1] - projected[1] - item.frame.offset_y as f32).floor();
        if x < 0.0 || y < 0.0 || x >= item.frame.width as f32 || y >= item.frame.height as f32 {
            return None;
        }
        let pixel = y as usize * item.frame.width as usize + x as usize;
        if item.frame.rgba().get(pixel * 4 + 3).copied().unwrap_or(0) == 0 {
            return None;
        }
        let depth = depth_mode.at(item.position)
            + item.depth_offset
            + item.frame.depth().get(pixel).copied()?
            + depth::correction(item, y as usize, bottom);
        if !depth.is_finite() {
            return None;
        }
        Some(depth)
    }
    #[cfg(all(feature = "app", feature = "window"))]
    pub(crate) fn static_pixel(&self, point: [f32; 2], mode: DepthMode) -> Option<f32> {
        if self.opacity <= 0. {
            return None;
        }
        self.pixel_depth(point, mode, depth::bottom(self))
    }
    pub(crate) fn depth_writer(&self) -> bool {
        self.band >= DisplayBand::Ground && !self.transparent() && self.frame.writes_depth()
    }

    /// Matches the GPU's material-wide blending classification.
    pub(crate) fn transparent(&self) -> bool {
        self.frame.blend != SpriteBlend::Color || self.frame.transparent || self.opacity < 1.0
    }
}

#[derive(Clone, Debug, Default)]
pub struct SpriteScene {
    pub instances: Vec<SpriteInstance>,
}

/// Pick the last contributing sprite under the same opaque and transparent
/// depth rules and ordering used by the GPU.
pub fn pick(
    camera: &crate::Camera,
    terrain: &crate::terrain::TerrainIndex,
    scene: &SpriteScene,
    screen: [f32; 2],
) -> Option<Handle> {
    let point = camera.world(screen);
    let depth_mode = terrain.depth_mode();
    let references = depth::References::new(scene);
    let ground = terrain
        .visible_depth(camera, screen)
        .unwrap_or(f32::NEG_INFINITY);
    let ground = (DisplayBand::Underground, ground);
    let candidate = |(index, item): (usize, &SpriteInstance)| {
        if item.pick_through
            || !item.opacity.is_finite()
            || item.opacity <= 0.0
            || item.position.iter().any(|p| !p.is_finite())
        {
            return None;
        }
        let depth = item.pixel_depth(point, depth_mode, references.bottom(item))?;
        let depth = (item.band, depth);
        (depth.0 > DisplayBand::Ground || depth.1 >= ground.1).then_some((depth, index))
    };
    // Static opaque pixels write depth; ties follow original submission order.
    let opaque = scene
        .instances
        .iter()
        .enumerate()
        .filter_map(candidate)
        .filter(|(_, index)| scene.instances[*index].depth_writer())
        .max_by(|a, b| {
            if a.0 == b.0 {
                scene.instances[a.1]
                    .frame
                    .sort_adjust()
                    .total_cmp(&scene.instances[b.1].frame.sort_adjust())
                    .then(
                        scene.instances[a.1]
                            .frame
                            .facing_order
                            .cmp(&scene.instances[b.1].frame.facing_order),
                    )
                    .then(a.1.cmp(&b.1))
            } else {
                a.0.partial_cmp(&b.0).expect("finite depth")
            }
        });
    let threshold = opaque.as_ref().map_or(ground, |item| item.0);
    // Mobile and transparent pixels test against static depth without updating it, then
    // blend in anchor-depth and original-index order.
    let transparent = scene
        .instances
        .iter()
        .enumerate()
        .filter_map(candidate)
        .filter(|(depth, index)| !scene.instances[*index].depth_writer() && *depth >= threshold)
        .max_by(|a, b| {
            scene.instances[a.1]
                .band
                .cmp(&scene.instances[b.1].band)
                .then_with(|| {
                    references
                        .sort_key(&scene.instances[a.1], depth_mode)
                        .total_cmp(&references.sort_key(&scene.instances[b.1], depth_mode))
                })
                .then_with(|| {
                    scene.instances[a.1]
                        .frame
                        .facing_order
                        .cmp(&scene.instances[b.1].frame.facing_order)
                })
                .then(a.1.cmp(&b.1))
        });
    let (_, index) = transparent.or(opaque)?;
    let top = &scene.instances[index];
    if top.pickable {
        return Some(top.entity);
    }
    // Decorative pixels may cover their own primary, but must not make the
    // underlying entity unselectable. They never select an unrelated entity.
    scene
        .instances
        .iter()
        .enumerate()
        .filter(|(_, item)| item.pickable && item.entity == top.entity)
        .any(|entry| candidate(entry).is_some())
        .then_some(top.entity)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Camera, terrain::TerrainIndex};
    use engine_render_proto::TerrainPacket;

    fn item(
        id: u64,
        position: [f32; 3],
        offset_y: i32,
        alpha: [u8; 3],
        depth: [f32; 3],
        opacity: f32,
    ) -> SpriteInstance {
        let rgba = alpha.into_iter().flat_map(|a| [255, 0, 0, a]).collect();
        SpriteInstance {
            entity: Handle(id),
            frame: Arc::new(SpriteFrame::new(3, 1, 0, offset_y, rgba, depth.into())),
            position,
            opacity,
            tint: [1.0; 3],
            lighting: [1.0; 4],
            primary: true,
            pickable: true,
            pick_through: false,
            band: Default::default(),
            depth_offset: 0.0,
            color_mask: [0; 3],
            ignore_fog: false,
        }
    }

    #[test]
    fn transparent_pixels_follow_gpu_phase_and_holes() {
        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [20.0; 2],
        };
        let terrain = TerrainIndex::new(&TerrainPacket::default());
        let scene = SpriteScene {
            instances: vec![
                item(1, [0.0; 3], 0, [128, 0, 128], [0.0, 0.0, -1.0], 1.0),
                item(2, [0.0; 3], 0, [255; 3], [0.0; 3], 1.0),
            ],
        };
        assert_eq!(
            pick(&camera, &terrain, &scene, [10.5, 10.5]),
            Some(Handle(1))
        );
        assert_eq!(
            pick(&camera, &terrain, &scene, [11.5, 10.5]),
            Some(Handle(2))
        );
        assert_eq!(
            pick(&camera, &terrain, &scene, [12.5, 10.5]),
            Some(Handle(2))
        );
    }

    #[test]
    fn decorative_parts_occlude_without_picking_and_preserve_own_body_pick() {
        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [20.0; 2],
        };
        let terrain = TerrainIndex::new(&TerrainPacket::default());
        let body = item(1, [0.0; 3], 0, [255; 3], [0.0; 3], 1.0);
        let mut decoration = item(1, [0.0; 3], 0, [255; 3], [2.0; 3], 1.0);
        decoration.primary = false;
        decoration.pickable = false;
        let scene = SpriteScene {
            instances: vec![body, decoration.clone()],
        };
        assert_eq!(
            pick(&camera, &terrain, &scene, [10.5, 10.5]),
            Some(Handle(1))
        );
        let other = item(2, [0.0; 3], 0, [255; 3], [0.0; 3], 1.0);
        let scene = SpriteScene {
            instances: vec![other, decoration.clone()],
        };
        assert_eq!(pick(&camera, &terrain, &scene, [10.5, 10.5]), None);
        decoration.pick_through = true;
        let scene = SpriteScene {
            instances: vec![
                item(2, [0.0; 3], 0, [255; 3], [0.0; 3], 1.0),
                decoration.clone(),
            ],
        };
        assert_eq!(
            pick(&camera, &terrain, &scene, [10.5, 10.5]),
            Some(Handle(2))
        );
        decoration.pick_through = false;
        decoration.pickable = true;
        let scene = SpriteScene {
            instances: vec![decoration],
        };
        assert_eq!(
            pick(&camera, &terrain, &scene, [10.5, 10.5]),
            Some(Handle(1))
        );
    }

    #[test]
    fn transparent_pixels_follow_anchor_order_even_when_pixel_depths_disagree() {
        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [20.0; 2],
        };
        let terrain = TerrainIndex::new(&TerrainPacket::default());
        let scene = SpriteScene {
            instances: vec![
                item(1, [0.0; 3], 0, [255; 3], [100.0; 3], 0.5),
                item(2, [0.5, 0.5, 0.0], -15, [255; 3], [0.0; 3], 0.5),
            ],
        };
        assert_eq!(
            pick(&camera, &terrain, &scene, [10.5, 10.5]),
            Some(Handle(2))
        );
        let tied = SpriteScene {
            instances: vec![
                item(3, [0.0; 3], 0, [255; 3], [100.0; 3], 0.5),
                item(4, [0.0; 3], 0, [255; 3], [-10.0; 3], 0.5),
            ],
        };
        assert_eq!(
            pick(&camera, &terrain, &tied, [10.5, 10.5]),
            Some(Handle(4))
        );
    }

    #[test]
    fn art_ground_and_sprite_share_depth_on_elevated_tiles() {
        use engine_render_proto::{
            Cell,
            terrain_art::{TerrainArt, TileImage},
        };
        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [20.0; 2],
        };
        for height in [0_i16, 1] {
            let terrain = TerrainPacket {
                cells: vec![Cell {
                    x: 0,
                    y: 0,
                    height,
                    blocked: false,
                }],
            };
            let art = TerrainArt {
                palette: None,
                cells: vec![0],
                tiles: vec![TileImage {
                    indices: None,
                    ramp: None,
                    width: 3,
                    height: 1,
                    offset_x: 30,
                    offset_y: 15,
                    rgba: [0, 255, 0, 255].repeat(3),
                    depth: vec![29, 1, 15],
                }],
            };
            let index = TerrainIndex::with_art(&terrain, &art).unwrap();
            let z = f32::from(height) * (13.0 / 32.0);
            let scene = SpriteScene {
                instances: vec![item(1, [0.5, 0.5, z], 0, [255; 3], [0.0; 3], 1.0)],
            };
            let anchor = crate::project(0.5, 0.5, z);
            assert_eq!(
                pick(
                    &camera,
                    &index,
                    &scene,
                    camera.screen([anchor[0] + 0.5, anchor[1] + 0.5])
                ),
                Some(Handle(1))
            );
            assert_eq!(
                pick(
                    &camera,
                    &index,
                    &scene,
                    camera.screen([anchor[0] + 1.5, anchor[1] + 0.5])
                ),
                None
            );
        }
    }

    #[test]
    fn placeholder_depth_retains_height_while_art_compensates_it() {
        let low = [2.5, 3.5, 0.0];
        let high = [2.5, 3.5, 13.0 / 32.0];
        assert_eq!(DepthMode::Art.at(low), DepthMode::Art.at(high));
        assert_eq!(
            DepthMode::Placeholder.at(high) - DepthMode::Placeholder.at(low),
            15.0
        );
    }

    #[test]
    fn mobile_parts_keep_primary_sort_order_and_static_depth_occludes() {
        let camera = Camera {
            center: [0.0; 2],
            zoom: 1.0,
            size: [20.0; 2],
        };
        let terrain = TerrainIndex::new(&TerrainPacket::default());
        let mobile = |id, sort| {
            let mut sprite = item(id, [0.0; 3], 0, [255; 3], [0.0; 3], 1.0);
            sprite.frame = Arc::new(
                (*sprite.frame)
                    .clone()
                    .with_sort_adjust(sort)
                    .with_world_depth(false, false),
            );
            sprite
        };
        let body = mobile(1, 0);
        let other = mobile(2, 0);
        let mut turret = mobile(1, -100);
        turret.primary = false;
        let scene = SpriteScene {
            instances: vec![body, other, turret],
        };
        assert_eq!(
            pick(&camera, &terrain, &scene, [10.5, 10.5]),
            Some(Handle(1))
        );
        let wall = item(3, [0.0; 3], 0, [255; 3], [2.0; 3], 1.0);
        let mut occluded = scene;
        occluded.instances.push(wall);
        assert_eq!(
            pick(&camera, &terrain, &occluded, [10.5, 10.5]),
            Some(Handle(3))
        );
        for sprite in &mut occluded.instances[..3] {
            sprite.depth_offset = 3.0;
        }
        assert_eq!(
            pick(&camera, &terrain, &occluded, [10.5, 10.5]),
            Some(Handle(1))
        );
    }

    #[test]
    #[cfg(all(feature = "app", feature = "window"))]
    fn invalid_and_static_frames_do_not_allocate_support_rows() {
        let invalid = SpriteFrame::new(1, u32::MAX, 0, 0, Vec::new(), Vec::new())
            .with_world_depth(true, false);
        assert!(!invalid.valid());
        assert!(invalid.support_rows().is_empty());
        let static_frame =
            SpriteFrame::new(1, 1, 0, 0, vec![255; 4], vec![0.0]).with_world_depth(true, true);
        assert!(static_frame.support_rows().is_empty());
        let moving =
            SpriteFrame::new(1, 1, 0, 0, vec![255; 4], vec![0.0]).with_world_depth(true, false);
        assert_eq!(moving.support_rows(), vec![Some((0, 1, 0.0))]);
    }
}
