// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded scene-lifetime source decoding and presentation-frame caching.
// The asset-only tests exercise the same animation inputs without a GPU.
#[cfg(any(feature = "window", test))]
mod animations;
mod building;
mod fog;
mod frame_cache;
#[cfg(test)]
mod inspection;
mod load;
mod overlay;
mod resolve;
mod resolve_entities;

use super::{
    VisualDef, VisualError,
    building_depth::{BuildingDepth, DepthShape},
    config::ShpDepthMode,
};
use crate::sprite::SpriteFrame;
use engine_assets::{
    hva_file::HvaFile,
    pal_file::Palette,
    shp_file::{ShpFile, ShpFrame},
    vpl_file::VplFile,
};
pub use fog::FogMask;
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Copy, Debug)]
pub struct AssetLimits {
    pub max_asset_bytes: usize,
    pub max_source_bytes: usize,
    /// Shared decoded SHP pixel and VPL table-byte allowance.
    pub max_decoded_pixels: usize,
    pub max_decoded_voxels: usize,
    pub max_decoded_columns: usize,
    pub max_decoded_spans: usize,
    pub max_hva_matrices: usize,
    pub max_frame_pixels: usize,
    pub max_cached_frames: usize,
    pub max_cached_bytes: usize,
}
impl Default for AssetLimits {
    fn default() -> Self {
        Self {
            max_asset_bytes: 16 * 1024 * 1024,
            max_source_bytes: 128 * 1024 * 1024,
            max_decoded_pixels: 256 * 1024 * 1024,
            max_decoded_voxels: 1_000_000,
            max_decoded_columns: 2_000_000,
            max_decoded_spans: 2_000_000,
            max_hva_matrices: 65_536,
            max_frame_pixels: 512 * 512,
            max_cached_frames: 8192,
            max_cached_bytes: 128 * 1024 * 1024,
        }
    }
}

#[derive(Clone)]
pub struct ResolvedVisual {
    #[cfg_attr(not(feature = "window"), allow(dead_code))]
    pub(crate) frame_index: u32,
    pub frame: Arc<SpriteFrame>,
    pub opacity: f32,
    pub shadow: Option<Arc<SpriteFrame>>,
}

/// Optional observed client presentation inputs for a voxel draw.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VoxelOverrides {
    pub orientation: Option<(u16, i16, i16)>,
    /// Presentation-only model-axis ground gradients scaled by 8192.
    pub ground_gradient: Option<[i16; 2]>,
    /// Height above the local receiving plane in 1/256 cell. A stand-alone preview uses Z.
    pub height_above_ground: Option<u32>,
    /// Body-relative presentation pitch and roll in 1/65536 turns.
    pub body_rock: Option<[i16; 2]>,
    pub firer: Option<(u32, u32)>,
    pub scale_percent: Option<u16>,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct MaterialKey {
    /// Interned VXL/HVA pair, independent of colour, depth and house remap.
    shape_id: u32,
    y_sort: i32,
    front_arc: Option<[u8; 2]>,
    image: String,
    palette: String,
    primary_palette: Option<Box<str>>,
    palette_style: super::config::palette::PaletteStyle,
    hva: Option<String>,
    vpl: Option<String>,
    anchor: [i32; 2],
    center_anchor: bool,
    depth_mode: ShpDepthMode,
    depth_bias: i32,
    building_depth: Option<BuildingDepth>,
}

impl MaterialKey {
    fn matches_shape(&self, def: &VisualDef) -> bool {
        def.anchor == self.anchor
            && def.center_anchor == self.center_anchor
            && def.depth_mode == self.depth_mode
            && def.depth_bias == self.depth_bias
            && def.y_sort == self.y_sort
            && def.front_arc == self.front_arc
    }
}

#[derive(Clone)]
struct MaterialBinding {
    id: u32,
    authored_image: String,
    discovery: Option<super::config::discovery::DiscoveryMode>,
}
impl MaterialBinding {
    fn matches(&self, def: &VisualDef) -> bool {
        self.authored_image.eq_ignore_ascii_case(&def.image) && self.discovery == def.discovery
    }
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct FrameKey {
    depth_only: bool,
    writes_depth: bool,
    material: u32,
    frame: u32,
    heading: u16,
    remap: Option<[u8; 48]>,
    voxel_pose: Option<super::voxel::pose::VoxelPose>,
    voxel_lighting: super::voxel::LightingMode,
    palette_id: u32,
}

#[derive(Default)]
struct Bindings {
    #[cfg(feature = "window")]
    seat_layers: Vec<u64>,
    asset_profile: Option<super::config::discovery::AssetProfile>,
    material_by_template: Vec<Option<MaterialBinding>>,
    material_by_alternate: Vec<Option<MaterialBinding>>,
    material_by_layer: Vec<Vec<Option<MaterialBinding>>>,
    material_by_resource: Vec<Option<MaterialBinding>>,
    material_by_smudge: Vec<Option<MaterialBinding>>,
    material_by_map_overlay: Vec<Option<MaterialBinding>>,
    material_by_animation: Vec<Option<MaterialBinding>>,
}
impl Bindings {
    fn new(config: &super::VisualConfig) -> Self {
        Self {
            #[cfg(feature = "window")]
            seat_layers: Vec::new(),
            asset_profile: config.asset_profile.clone(),
            material_by_template: vec![None; config.defs.len()],
            material_by_alternate: vec![None; config.defs.len()],
            material_by_layer: config
                .layers
                .iter()
                .map(|layers| vec![None; layers.len()])
                .collect(),
            material_by_resource: vec![None; config.resource_art.len()],
            material_by_smudge: vec![None; config.smudge_art.len()],
            material_by_map_overlay: vec![None; config.map_overlays.len()],
            material_by_animation: vec![None; config.animations.clips.len()],
        }
    }

    #[cfg(feature = "window")]
    fn bind_seats(&mut self, config: &super::VisualConfig) {
        if !config.defs.iter().flatten().any(|d| d.seat.is_some()) {
            return;
        }
        // Build after optional and generated parts are resolved, separately per
        // regional profile. Only the winning public geometry reaches the draw loop.
        self.seat_layers = config
            .layers
            .iter()
            .zip(&self.material_by_layer)
            .map(|(layers, materials)| {
                let mut selected = 0_u64;
                let mut named = BTreeMap::new();
                for (index, (layer, material)) in layers.iter().zip(materials).enumerate() {
                    if material.is_none() || !layer.public_geometry() {
                        continue;
                    }
                    if !layer.claim_slot(index, &mut named) {
                        selected |= 1 << index;
                    }
                }
                for (_, index) in named.into_values() {
                    selected |= 1 << index;
                }
                selected
            })
            .collect();
    }
}

pub struct VisualAssets {
    pub(crate) observer: Option<u32>,
    shroud_mask: Option<Arc<FogMask>>,
    fog_mask: Option<Arc<FogMask>>,
    pub(crate) alpha_masks: BTreeMap<String, Arc<FogMask>>,
    shps: BTreeMap<String, Arc<ShpFile>>,
    vxls: BTreeMap<String, Arc<super::voxel::Model>>,
    hvas: BTreeMap<String, HvaFile>,
    vpls: BTreeMap<String, VplFile>,
    palettes: BTreeMap<String, Palette>,
    palette_ids: BTreeMap<String, u32>,
    palette_names: Vec<String>,
    building_shape: Option<DepthShape>,
    materials: Vec<MaterialKey>,
    bindings: Bindings,
    regional: Vec<Bindings>,
    cache: frame_cache::FrameCache,
    overlay_frames: BTreeMap<super::OverlayArt, BTreeMap<u16, Arc<SpriteFrame>>>,
    blank: Option<Arc<SpriteFrame>>,
    limits: AssetLimits,
}

impl VisualAssets {
    #[cfg(all(test, feature = "window"))]
    pub(crate) fn frame_cache_usage(&self) -> (usize, usize) {
        self.cache.usage()
    }
    pub fn shroud_mask(&self) -> Option<&Arc<FogMask>> {
        self.shroud_mask.as_ref()
    }
    pub fn fog_mask(&self) -> Option<&Arc<FogMask>> {
        self.fog_mask.as_ref()
    }
    /// Whether this template's optional or mandatory primary artwork loaded.
    pub fn has_template(&self, template: u32) -> bool {
        self.bindings
            .material_by_template
            .get(template as usize)
            .is_some_and(Option::is_some)
    }

    #[cfg(feature = "window")]
    pub(crate) fn seat_layers(&self, template: u32) -> u64 {
        self.bindings
            .seat_layers
            .get(template as usize)
            .copied()
            .unwrap_or(0)
    }

    /// Whether an attached layer has a loaded material.
    pub fn has_layer(&self, template: u32, layer: usize) -> bool {
        self.bindings
            .material_by_layer
            .get(template as usize)
            .and_then(|layers| layers.get(layer))
            .is_some_and(Option::is_some)
    }

    #[cfg(feature = "window")]
    pub(crate) fn has_sync_frame(
        &self,
        template: u32,
        layer: usize,
        frame: u32,
        shadow: bool,
    ) -> bool {
        self.bindings
            .material_by_layer
            .get(template as usize)
            .and_then(|layers| layers.get(layer))
            .and_then(Option::as_ref)
            .and_then(|binding| self.shps.get(&self.materials[binding.id as usize].image))
            .is_some_and(|shp| {
                (frame as usize)
                    < if shadow {
                        shp.frames.len() / 2
                    } else {
                        shp.frames.len()
                    }
            })
    }
}

fn error(source: &str, message: impl Into<String>) -> VisualError {
    VisualError {
        source: source.into(),
        section: "visual asset".into(),
        line: 0,
        message: message.into(),
    }
}

fn empty_shp_frame(frame: &ShpFrame) -> bool {
    frame.frame_width == 0 || frame.frame_height == 0
}

#[cfg(feature = "window")]
pub(crate) struct Region<'a> {
    assets: &'a mut VisualAssets,
    index: Option<usize>,
}
#[cfg(feature = "window")]
impl std::ops::Deref for Region<'_> {
    type Target = VisualAssets;
    fn deref(&self) -> &Self::Target {
        self.assets
    }
}
#[cfg(feature = "window")]
impl std::ops::DerefMut for Region<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.assets
    }
}
#[cfg(feature = "window")]
impl Drop for Region<'_> {
    fn drop(&mut self) {
        if let Some(i) = self.index {
            std::mem::swap(&mut self.assets.bindings, &mut self.assets.regional[i]);
        }
    }
}
#[cfg(feature = "window")]
impl VisualAssets {
    /// Scope the binding table to the complete composite. Decoders, remap
    /// tables and frame caches remain shared, including on early returns.
    pub(crate) fn at<'a, 'b>(
        &'a mut self,
        config: &'b super::VisualConfig,
        x: i32,
        y: i32,
    ) -> (&'b super::VisualConfig, Region<'a>) {
        let index = config
            .region_index
            .get(&engine_map::CellCoord { x, y })
            .copied();
        let local = if let Some(i) = index {
            std::mem::swap(&mut self.bindings, &mut self.regional[i]);
            &config.regions[i]
        } else {
            config
        };
        (
            local,
            Region {
                assets: self,
                index,
            },
        )
    }
}

impl VisualDef {
    pub(crate) fn shp_anchor(&self, shp: &engine_assets::shp_file::ShpFile) -> [i32; 2] {
        if self.center_anchor {
            [
                self.anchor[0] + i32::from(shp.width) / 2,
                self.anchor[1] + i32::from(shp.height) / 2,
            ]
        } else {
            self.anchor
        }
    }
}
