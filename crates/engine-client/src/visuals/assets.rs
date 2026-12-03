// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded scene-lifetime source decoding and presentation-frame caching.
use super::building_depth::{self, BuildingDepth, DepthShape};
use super::config::ShpDepthMode;
use super::{
    FrameLayout, Remap, VisualConfig, VisualDef, VisualError, VisualKind, VisualPose, voxel,
};
use crate::sprite::{MAX_SPRITE_FRAME_EXTENT, SpriteFrame};
use engine_assets::{
    ArchiveSource, SharedBytes,
    hva_file::HvaFile,
    pal_file::Palette,
    shp_file::{ShpFile, ShpFrame},
    vpl_file::{MAX_VPL_BYTES, VplFile},
    vxl_file::VxlFile,
};
use engine_render_proto::Entity;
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
            max_decoded_pixels: 16 * 1024 * 1024,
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
    pub frame: Arc<SpriteFrame>,
    pub opacity: f32,
    pub shadow: Option<Arc<SpriteFrame>>,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct MaterialKey {
    image: String,
    palette: String,
    hva: Option<String>,
    vpl: Option<String>,
    anchor: [i32; 2],
    depth_mode: ShpDepthMode,
    depth_bias: i32,
    building_depth: Option<BuildingDepth>,
}

impl MaterialKey {
    fn matches_shape(&self, def: &VisualDef) -> bool {
        def.image.eq_ignore_ascii_case(&self.image)
            && def.anchor == self.anchor
            && def.depth_mode == self.depth_mode
    }
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct FrameKey {
    material: u32,
    frame: u32,
    heading: u16,
    remap: Option<[u8; 48]>,
}

pub struct VisualAssets {
    shps: BTreeMap<String, ShpFile>,
    vxls: BTreeMap<String, VxlFile>,
    hvas: BTreeMap<String, HvaFile>,
    vpls: BTreeMap<String, VplFile>,
    palettes: BTreeMap<String, Palette>,
    building_shape: Option<DepthShape>,
    materials: Vec<MaterialKey>,
    material_by_template: Vec<Option<u32>>,
    material_by_layer: Vec<Vec<u32>>,
    material_by_resource: Vec<Option<u32>>,
    frames: BTreeMap<FrameKey, Arc<SpriteFrame>>,
    shadows: BTreeMap<(u32, u32), Arc<SpriteFrame>>,
    blank: Option<Arc<SpriteFrame>>,
    cached_bytes: usize,
    limits: AssetLimits,
}

fn error(source: &str, message: impl Into<String>) -> VisualError {
    VisualError {
        source: source.into(),
        section: "visual asset".into(),
        line: 0,
        message: message.into(),
    }
}
fn read_asset(
    source: &impl ArchiveSource,
    name: &str,
    raw: &mut BTreeMap<String, SharedBytes>,
    remaining: &mut usize,
    maximum: usize,
) -> Result<SharedBytes, VisualError> {
    let key = name.to_ascii_lowercase();
    if let Some(bytes) = raw.get(&key) {
        return Ok(bytes.clone());
    }
    let bytes = source
        .read(name, maximum)
        .map_err(|e| error(name, e.to_string()))?
        .ok_or_else(|| error(name, "asset not found"))?;
    *remaining = remaining
        .checked_sub(bytes.len())
        .ok_or_else(|| error(name, "source byte budget exhausted"))?;
    raw.insert(key, bytes.clone());
    Ok(bytes)
}

fn hva_matrix_count(name: &str, bytes: &[u8]) -> Result<usize, VisualError> {
    let header = bytes
        .get(16..24)
        .ok_or_else(|| error(name, "truncated HVA header"))?;
    let frames = u32::from_le_bytes(
        header[..4]
            .try_into()
            .map_err(|_| error(name, "invalid HVA header"))?,
    );
    let sections = u32::from_le_bytes(
        header[4..]
            .try_into()
            .map_err(|_| error(name, "invalid HVA header"))?,
    );
    if frames == 0 || sections == 0 {
        return Err(error(name, "HVA has no frames or sections"));
    }
    (frames as usize)
        .checked_mul(sections as usize)
        .ok_or_else(|| error(name, "HVA matrix count overflow"))
}

fn empty_shp_frame(frame: &ShpFrame) -> bool {
    frame.frame_width == 0 || frame.frame_height == 0
}

fn valid_shp_frame(frame: &ShpFrame, max_pixels: usize) -> bool {
    empty_shp_frame(frame)
        || (u32::from(frame.frame_width) <= MAX_SPRITE_FRAME_EXTENT
            && u32::from(frame.frame_height) <= MAX_SPRITE_FRAME_EXTENT
            && frame.pixels.len() <= max_pixels)
}

/// Query sorted bad frame indices by the layout's actually reachable ranges.
fn first_bad_shp_frame(layout: FrameLayout, last: usize, invalid: &[usize]) -> Option<usize> {
    let find = |start, end| {
        invalid
            .get(invalid.partition_point(|&frame| frame < start))
            .copied()
            .filter(|&frame| frame <= end)
    };
    let start = layout.start as usize;
    if layout.facings == 1 || layout.facing_stride == layout.frames {
        return find(start, last);
    }
    for facing in 0..usize::from(layout.facings) {
        let start = start + facing * layout.facing_stride as usize;
        if let Some(frame) = find(start, start + layout.frames as usize - 1) {
            return Some(frame);
        }
    }
    None
}

impl VisualAssets {
    /// Decode only named assets, with independent source, decode and cache budgets.
    pub fn load(
        config: &VisualConfig,
        source: &impl ArchiveSource,
        limits: AssetLimits,
    ) -> Result<Self, VisualError> {
        let mut out = Self {
            shps: BTreeMap::new(),
            vxls: BTreeMap::new(),
            hvas: BTreeMap::new(),
            vpls: BTreeMap::new(),
            palettes: BTreeMap::new(),
            building_shape: None,
            materials: Vec::new(),
            material_by_template: vec![None; config.defs.len()],
            material_by_layer: config
                .layers
                .iter()
                .map(|layers| vec![0; layers.len()])
                .collect(),
            material_by_resource: vec![None; config.resources.len()],
            frames: BTreeMap::new(),
            shadows: BTreeMap::new(),
            blank: None,
            cached_bytes: 0,
            limits,
        };
        let mut raw = BTreeMap::new();
        let mut source_left = limits.max_source_bytes;
        let mut pixels_left = limits.max_decoded_pixels;
        let mut voxels_left = limits.max_decoded_voxels;
        let mut columns_left = limits.max_decoded_columns;
        let mut spans_left = limits.max_decoded_spans;
        let mut matrices_left = limits.max_hva_matrices;
        let mut material_ids = BTreeMap::new();
        let mut bad_shp_frames = BTreeMap::new();
        let primary = config
            .defs
            .iter()
            .enumerate()
            .filter_map(|(template, def)| def.as_ref().map(|def| (template, None, def)));
        let layers = config
            .layers
            .iter()
            .enumerate()
            .flat_map(|(template, layers)| {
                layers
                    .iter()
                    .enumerate()
                    .map(move |(index, layer)| (template, Some(index), &layer.visual))
            });
        let resources = config
            .resources
            .iter()
            .enumerate()
            .filter_map(|(id, def)| def.as_ref().map(|def| (id, Some(usize::MAX), def)));
        for (template, layer, def) in primary.chain(layers).chain(resources) {
            let palette = def.palette.to_ascii_lowercase();
            if let std::collections::btree_map::Entry::Vacant(entry) = out.palettes.entry(palette) {
                let bytes = read_asset(
                    source,
                    &def.palette,
                    &mut raw,
                    &mut source_left,
                    limits.max_asset_bytes.min(768),
                )?;
                entry.insert(
                    Palette::from_bytes(&bytes).map_err(|e| error(&def.palette, e.to_string()))?,
                );
            }
            let image = def.image.to_ascii_lowercase();
            if let Some(vpl) = &def.vpl {
                let name = vpl.to_ascii_lowercase();
                if let std::collections::btree_map::Entry::Vacant(entry) = out.vpls.entry(name) {
                    let bytes = read_asset(
                        source,
                        vpl,
                        &mut raw,
                        &mut source_left,
                        limits.max_asset_bytes.min(MAX_VPL_BYTES),
                    )?;
                    let parsed =
                        VplFile::from_bytes(&bytes).map_err(|e| error(vpl, e.to_string()))?;
                    let size = parsed
                        .section_count()
                        .checked_mul(256)
                        .ok_or_else(|| error(vpl, "VPL size overflow"))?;
                    pixels_left = pixels_left
                        .checked_sub(size)
                        .ok_or_else(|| error(vpl, "decoded VPL budget exhausted"))?;
                    entry.insert(parsed);
                }
            }
            match &def.kind {
                VisualKind::Shp => {
                    if !out.shps.contains_key(&image) {
                        let bytes = read_asset(
                            source,
                            &def.image,
                            &mut raw,
                            &mut source_left,
                            limits.max_asset_bytes,
                        )?;
                        let shp = ShpFile::from_bytes_bounded(&bytes, pixels_left)
                            .map_err(|e| error(&def.image, e.to_string()))?;
                        let mut used = 0;
                        let mut invalid = Vec::new();
                        for (index, frame) in shp.frames.iter().enumerate() {
                            used += frame.pixels.len();
                            if !valid_shp_frame(frame, limits.max_frame_pixels) {
                                invalid.push(index);
                            }
                        }
                        if !invalid.is_empty() {
                            bad_shp_frames.insert(image.clone(), invalid);
                        }
                        pixels_left = pixels_left
                            .checked_sub(used)
                            .ok_or_else(|| error(&def.image, "SHP pixel budget exhausted"))?;
                        out.shps.insert(image.clone(), shp);
                    }
                    let shp = &out.shps[&image];
                    if def.shadow && (shp.frames.is_empty() || !shp.frames.len().is_multiple_of(2))
                    {
                        return Err(error(
                            &def.image,
                            "Shadow requires two equal SHP frame halves",
                        ));
                    }
                    for layout in def.layouts() {
                        let end = layout
                            .max_frame(false)
                            .ok_or_else(|| error(&def.image, "invalid SHP frame layout"))?;
                        if end as usize >= shp.frames.len() {
                            return Err(error(
                                &def.image,
                                format!("frame {end} exceeds SHP frame count {}", shp.frames.len()),
                            ));
                        }
                        if def.shadow && end as usize >= shp.frames.len() / 2 {
                            return Err(error(&def.image, "visual frame overlaps SHP shadow half"));
                        }
                        if def.shadow {
                            let shadow_start = (shp.frames.len() / 2) as u32;
                            let shadow_layout = FrameLayout {
                                start: layout.start + shadow_start,
                                ..layout
                            };
                            if let Some(invalid) = bad_shp_frames.get(&image)
                                && first_bad_shp_frame(
                                    shadow_layout,
                                    end as usize + shadow_start as usize,
                                    invalid,
                                )
                                .is_some()
                            {
                                return Err(error(&def.image, "shadow frame exceeds size budget"));
                            }
                        }
                        if let Some(invalid) = bad_shp_frames.get(&image)
                            && let Some(index) = first_bad_shp_frame(layout, end as usize, invalid)
                        {
                            let frame = &shp.frames[index];
                            let detail = if frame.pixels.len() > limits.max_frame_pixels {
                                format!(
                                    "frame {index} exceeds frame pixel budget {}",
                                    limits.max_frame_pixels
                                )
                            } else {
                                format!(
                                    "frame {index} has unsupported SHP dimensions {}x{} (maximum axis {MAX_SPRITE_FRAME_EXTENT})",
                                    frame.frame_width, frame.frame_height,
                                )
                            };
                            return Err(error(&def.image, detail));
                        }
                    }
                }
                VisualKind::Vxl { hva } => {
                    if !out.vxls.contains_key(&image) {
                        let bytes = read_asset(
                            source,
                            &def.image,
                            &mut raw,
                            &mut source_left,
                            limits.max_asset_bytes,
                        )?;
                        let mut decode = voxel::DECODE_LIMITS;
                        decode.max_voxels = decode.max_voxels.min(voxels_left);
                        decode.max_columns = decode.max_columns.min(columns_left);
                        decode.max_spans = decode.max_spans.min(spans_left);
                        let (vxl, work) = VxlFile::from_bytes_bounded_with_work(&bytes, decode)
                            .map_err(|e| error(&def.image, e.to_string()))?;
                        spans_left = spans_left
                            .checked_sub(work.spans)
                            .ok_or_else(|| error(&def.image, "voxel span budget exhausted"))?;
                        voxels_left = voxels_left
                            .checked_sub(work.voxels)
                            .ok_or_else(|| error(&def.image, "voxel budget exhausted"))?;
                        columns_left = columns_left
                            .checked_sub(work.columns)
                            .ok_or_else(|| error(&def.image, "voxel column budget exhausted"))?;
                        out.vxls.insert(image.clone(), vxl);
                    }
                    let name = hva.to_ascii_lowercase();
                    if !out.hvas.contains_key(&name) {
                        let bytes = read_asset(
                            source,
                            hva,
                            &mut raw,
                            &mut source_left,
                            limits.max_asset_bytes,
                        )?;
                        let matrices = hva_matrix_count(hva, &bytes)?;
                        matrices_left = matrices_left
                            .checked_sub(matrices)
                            .ok_or_else(|| error(hva, "HVA matrix budget exhausted"))?;
                        let parsed =
                            HvaFile::from_bytes(&bytes).map_err(|e| error(hva, e.to_string()))?;
                        if parsed
                            .transforms
                            .iter()
                            .flatten()
                            .any(|value| !value.is_finite())
                        {
                            return Err(error(hva, "HVA matrix contains non-finite value"));
                        }
                        out.hvas.insert(name.clone(), parsed);
                    }
                    let vxl = &out.vxls[&image];
                    let animation = &out.hvas[&name];
                    if vxl.limbs.len() != animation.section_names.len()
                        || vxl
                            .limbs
                            .iter()
                            .zip(&animation.section_names)
                            .any(|(limb, section)| !limb.name.eq_ignore_ascii_case(section))
                    {
                        return Err(error(hva, "HVA sections do not match VXL limbs"));
                    }
                    for layout in def.layouts() {
                        if layout
                            .max_frame(true)
                            .is_none_or(|last| last >= animation.frame_count)
                        {
                            return Err(error(hva, "configured HVA frame is out of range"));
                        }
                    }
                }
            }
            let building_depth = if let ShpDepthMode::Building(alignment) = def.depth_mode {
                let profile = if layer.is_some() {
                    out.material_by_template[template]
                        .and_then(|id| out.materials[id as usize].building_depth)
                } else {
                    let shape = match &out.building_shape {
                        Some(shape) => shape,
                        None => {
                            let bytes = read_asset(
                                source,
                                building_depth::FILE,
                                &mut raw,
                                &mut source_left,
                                limits.max_asset_bytes,
                            )?;
                            let shape = DepthShape::decode(&bytes, &mut pixels_left)
                                .map_err(|e| error(building_depth::FILE, e.to_string()))?;
                            out.building_shape.insert(shape)
                        }
                    };
                    BuildingDepth::new(alignment, shape, &out.shps[&image], def.anchor)
                };
                Some(profile.ok_or_else(|| {
                    error(
                        &def.image,
                        "Building depth requires a nonempty primary frame",
                    )
                })?)
            } else {
                None
            };
            let material = MaterialKey {
                image,
                palette: def.palette.to_ascii_lowercase(),
                hva: match &def.kind {
                    VisualKind::Shp => None,
                    VisualKind::Vxl { hva } => Some(hva.to_ascii_lowercase()),
                },
                vpl: def.vpl.as_ref().map(|name| name.to_ascii_lowercase()),
                anchor: def.anchor,
                depth_mode: def.depth_mode,
                depth_bias: def.depth_bias,
                building_depth,
            };
            let next = out.materials.len() as u32;
            let id = *material_ids.entry(material.clone()).or_insert_with(|| {
                out.materials.push(material);
                next
            });
            if layer == Some(usize::MAX) {
                out.material_by_resource[template] = Some(id);
            } else if let Some(layer) = layer {
                out.material_by_layer[template][layer] = id;
            } else {
                out.material_by_template[template] = Some(id);
            }
        }
        Ok(out)
    }

    /// Resolve the current authored pose; output shares cached sprite pixels.
    pub fn resolve_frame(
        &mut self,
        config: &VisualConfig,
        entity: &Entity,
        pose: VisualPose,
    ) -> Result<ResolvedVisual, VisualError> {
        let def = config.definition(entity.template_id).ok_or_else(|| {
            error(
                "visual",
                format!("no visual definition for template {}", entity.template_id),
            )
        })?;
        let material = self
            .material_by_template
            .get(entity.template_id as usize)
            .copied()
            .flatten()
            .ok_or_else(|| error(&def.image, "visual definition was not loaded"))?;
        self.resolve_def(config, Some(entity), pose, def, entity.facing, material)
    }

    /// Resolve one attached part with the same bounded caches as its primary image.
    pub fn resolve_layer(
        &mut self,
        config: &VisualConfig,
        entity: &Entity,
        index: usize,
        pose: VisualPose,
    ) -> Result<ResolvedVisual, VisualError> {
        let layer = config
            .layers(entity.template_id)
            .get(index)
            .ok_or_else(|| error("visual", "unknown layer"))?;
        if matches!(layer.visual.depth_mode, ShpDepthMode::Building(_)) {
            let primary = self
                .material_by_template
                .get(entity.template_id as usize)
                .copied()
                .flatten();
            if !config
                .definition(entity.template_id)
                .zip(primary)
                .is_some_and(|(def, id)| self.materials[id as usize].matches_shape(def))
            {
                return Err(error(
                    &layer.visual.image,
                    "primary Building depth differs from loaded assets",
                ));
            }
        }
        let facing = if layer.turret_facing {
            entity.turret_facing.unwrap_or(entity.facing)
        } else {
            entity.facing
        };
        let material = self
            .material_by_layer
            .get(entity.template_id as usize)
            .and_then(|layers| layers.get(index))
            .copied()
            .ok_or_else(|| error(&layer.visual.image, "visual layer was not loaded"))?;
        self.resolve_def(config, Some(entity), pose, &layer.visual, facing, material)
    }

    /// Resolve a positive resource amount to its authored SHP stage.
    pub fn resolve_resource(
        &mut self,
        config: &VisualConfig,
        resource: u32,
        amount: i64,
        capacity: i64,
    ) -> Result<Option<ResolvedVisual>, VisualError> {
        let Some(def) = config.resource_definition(resource) else {
            return Ok(None);
        };
        if amount <= 0 || capacity <= 0 {
            return Ok(None);
        }
        let material = self
            .material_by_resource
            .get(resource as usize)
            .copied()
            .flatten()
            .ok_or_else(|| error(&def.image, "resource visual was not loaded"))?;
        let frames = def.idle.frames;
        let stage = if capacity == 1 {
            frames - 1
        } else {
            ((i128::from(amount.min(capacity) - 1) * i128::from(frames - 1))
                / i128::from(capacity - 1)) as u32
        };
        self.resolve_def(
            config,
            None,
            VisualPose::Idle {
                elapsed_frames: u64::from(stage),
            },
            def,
            0,
            material,
        )
        .map(Some)
    }

    fn resolve_def(
        &mut self,
        config: &VisualConfig,
        entity: Option<&Entity>,
        pose: VisualPose,
        def: &VisualDef,
        facing: u16,
        material_id: u32,
    ) -> Result<ResolvedVisual, VisualError> {
        let material = &self.materials[material_id as usize];
        let hva_matches = match (&def.kind, &material.hva) {
            (VisualKind::Shp, None) => true,
            (VisualKind::Vxl { hva }, Some(loaded)) => hva.eq_ignore_ascii_case(loaded),
            _ => false,
        };
        let vpl_matches = match (&def.vpl, &material.vpl) {
            (None, None) => true,
            (Some(name), Some(loaded)) => name.eq_ignore_ascii_case(loaded),
            _ => false,
        };
        if !material.matches_shape(def)
            || !def.palette.eq_ignore_ascii_case(&material.palette)
            || def.depth_bias != material.depth_bias
            || !hva_matches
            || !vpl_matches
        {
            return Err(error(
                &def.image,
                "visual configuration differs from loaded assets",
            ));
        }
        let (layout, elapsed) = match pose {
            VisualPose::Idle { elapsed_frames } => (def.idle, elapsed_frames),
            VisualPose::Moving { elapsed_frames } => {
                (def.moving.unwrap_or(def.idle), elapsed_frames)
            }
            VisualPose::Firing { elapsed_frames } => (
                def.fire.unwrap_or(def.idle),
                if def.fire.is_some() {
                    elapsed_frames
                } else {
                    0
                },
            ),
            VisualPose::Death { elapsed_frames }
            | VisualPose::DeathByWarhead {
                elapsed_frames,
                warhead: None,
            } => {
                let layout = def
                    .inf_death
                    .ok_or_else(|| error(&def.image, "visual has no InfDeath layout"))?;
                (
                    layout,
                    elapsed_frames.min(layout.duration().saturating_sub(1)),
                )
            }
            VisualPose::DeathByWarhead {
                elapsed_frames,
                warhead,
            } => {
                let layout = def
                    .death_layout(warhead)
                    .ok_or_else(|| error(&def.image, "visual has no InfDeath layout"))?;
                (
                    layout,
                    elapsed_frames.min(layout.duration().saturating_sub(1)),
                )
            }
        };
        let raw_facing = facing.wrapping_add(layout.facing_offset);
        let direction = u32::from(raw_facing) * u32::from(layout.facings) / 65_536;
        let heading = ((direction * 65_536 / u32::from(layout.facings)) & 65_535) as u16;
        let frame = match def.kind {
            VisualKind::Shp => layout
                .frame(facing, elapsed)
                .ok_or_else(|| error(&def.image, "frame index overflow"))?,
            VisualKind::Vxl { .. } => {
                layout.start
                    + ((elapsed / u64::from(layout.ticks_per_frame)) % u64::from(layout.frames))
                        as u32
            }
        };
        let house = entity
            .filter(|_| def.remap == Remap::House)
            .map(|entity| entity.house);
        let colors = house
            .map(|house| {
                config.house_colors(house).ok_or_else(|| {
                    error(
                        &def.image,
                        format!("missing remap colors for House {house}"),
                    )
                })
            })
            .transpose()?;
        let remap = colors.map(|colors| {
            let mut bytes = [0; 48];
            for (chunk, color) in bytes.as_chunks_mut::<3>().0.iter_mut().zip(colors) {
                chunk.copy_from_slice(&[color.r, color.g, color.b]);
            }
            bytes
        });
        let key = FrameKey {
            material: material_id,
            frame,
            heading: if matches!(def.kind, VisualKind::Vxl { .. }) {
                u16::from(voxel::facing_index(heading)) * 2048
            } else {
                0
            },
            remap,
        };
        let shadow = if def.shadow {
            Some(self.resolve_shadow(def, material_id, frame)?)
        } else {
            None
        };
        let material = &self.materials[material_id as usize];
        if let Some(frame) = self.frames.get(&key) {
            return Ok(ResolvedVisual {
                frame: Arc::clone(frame),
                opacity: entity.map_or(1.0, |entity| config.alpha(entity)),
                shadow,
            });
        }
        if matches!(def.kind, VisualKind::Shp)
            && self
                .shps
                .get(&material.image)
                .and_then(|shp| shp.frames.get(frame as usize))
                .is_some_and(empty_shp_frame)
        {
            let blank = self.blank.get_or_insert_with(|| {
                Arc::new(SpriteFrame::new(1, 1, 0, 0, vec![0; 4], vec![0.0]))
            });
            return Ok(ResolvedVisual {
                frame: Arc::clone(blank),
                opacity: 0.0,
                shadow,
            });
        }
        if self.frames.len() + self.shadows.len() >= self.limits.max_cached_frames {
            return Err(error(&def.image, "frame cache count exhausted"));
        }
        let palette = self
            .palettes
            .get(&material.palette)
            .ok_or_else(|| error(&def.palette, "palette was not loaded"))?;
        let palette = match colors {
            Some(colors) => palette.with_house_colors(colors),
            None => palette.clone(),
        };
        let sprite = self.render(def, &key, &palette)?;
        if !sprite.valid() {
            return Err(error(
                &def.image,
                "decoded sprite has invalid dimensions or depth",
            ));
        }
        let pixels = sprite.width as usize * sprite.height as usize;
        let bytes = pixels
            .checked_mul(8)
            .ok_or_else(|| error(&def.image, "frame size overflow"))?;
        let next = self
            .cached_bytes
            .checked_add(bytes)
            .filter(|&v| v <= self.limits.max_cached_bytes)
            .ok_or_else(|| error(&def.image, "frame cache byte budget exhausted"))?;
        let frame = Arc::new(sprite);
        self.frames.insert(key, Arc::clone(&frame));
        self.cached_bytes = next;
        Ok(ResolvedVisual {
            frame,
            opacity: entity.map_or(1.0, |entity| config.alpha(entity)),
            shadow,
        })
    }

    fn resolve_shadow(
        &mut self,
        def: &VisualDef,
        material: u32,
        frame: u32,
    ) -> Result<Arc<SpriteFrame>, VisualError> {
        let key = (material, frame);
        if let Some(cached) = self.shadows.get(&key) {
            return Ok(Arc::clone(cached));
        }
        if self.frames.len() + self.shadows.len() >= self.limits.max_cached_frames {
            return Err(error(&def.image, "frame cache count exhausted"));
        }
        let image = &self.materials[material as usize].image;
        let shp = self
            .shps
            .get(image)
            .ok_or_else(|| error(&def.image, "SHP was not loaded"))?;
        let half = shp.frames.len() / 2;
        if !shp.frames.len().is_multiple_of(2) || frame as usize >= half {
            return Err(error(&def.image, "invalid SHP shadow frame"));
        }
        let part = shp
            .frames
            .get(half + frame as usize)
            .ok_or_else(|| error(&def.image, "invalid SHP shadow frame"))?;
        if empty_shp_frame(part) {
            let blank = self.blank.get_or_insert_with(|| {
                Arc::new(SpriteFrame::new(1, 1, 0, 0, vec![0; 4], vec![0.0]))
            });
            return Ok(Arc::clone(blank));
        }
        let rgba: Vec<u8> = part
            .pixels
            .iter()
            .flat_map(|&p| [0, 0, 0, if p == 0 { 0 } else { 128 }])
            .collect();
        let offset_y = i32::from(part.frame_y as i16) - def.anchor[1];
        let depth: Vec<f32> = part
            .pixels
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                if p == 0 {
                    f32::NEG_INFINITY
                } else {
                    offset_y as f32 + (i / usize::from(part.frame_width)) as f32 + 1.0
                }
            })
            .collect();
        let bytes = rgba.len() + depth.len() * 4;
        let next = self
            .cached_bytes
            .checked_add(bytes)
            .filter(|&n| n <= self.limits.max_cached_bytes)
            .ok_or_else(|| error(&def.image, "frame cache byte budget exhausted"))?;
        let result = Arc::new(SpriteFrame::new(
            u32::from(part.frame_width),
            u32::from(part.frame_height),
            i32::from(part.frame_x as i16) - def.anchor[0],
            offset_y,
            rgba,
            depth,
        ));
        self.cached_bytes = next;
        self.shadows.insert(key, Arc::clone(&result));
        Ok(result)
    }

    fn render(
        &self,
        def: &VisualDef,
        key: &FrameKey,
        palette: &Palette,
    ) -> Result<SpriteFrame, VisualError> {
        match &def.kind {
            VisualKind::Shp => {
                let material = &self.materials[key.material as usize];
                let shp = self
                    .shps
                    .get(&material.image)
                    .ok_or_else(|| error(&def.image, "SHP was not loaded"))?;
                let frame = shp
                    .frames
                    .get(key.frame as usize)
                    .ok_or_else(|| error(&def.image, "frame is out of range"))?;
                let pixels = usize::from(frame.frame_width) * usize::from(frame.frame_height);
                if pixels > self.limits.max_frame_pixels {
                    return Err(error(&def.image, "frame pixel budget exhausted"));
                }
                let rgba = shp
                    .frame_to_rgba(key.frame as usize, palette)
                    .map_err(|e| error(&def.image, e.to_string()))?;
                let offset_x = i32::from(frame.frame_x as i16) - def.anchor[0];
                let offset_y = i32::from(frame.frame_y as i16) - def.anchor[1];
                let width = usize::from(frame.frame_width);
                let building_depth = material.building_depth.zip(self.building_shape.as_ref());
                let depth = rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .enumerate()
                    .map(|(index, pixel)| {
                        if pixel[3] == 0 {
                            f32::NEG_INFINITY
                        } else {
                            let y = offset_y + (index / width) as i32;
                            let base = match def.depth_mode {
                                ShpDepthMode::Vertical => -(y as f32 + 0.5),
                                ShpDepthMode::Flat => 0.0,
                                ShpDepthMode::Ground => y as f32 + 0.5,
                                ShpDepthMode::Building(_) => {
                                    building_depth.map_or(0.0, |(depth, shape)| {
                                        depth.at(shape, offset_x + (index % width) as i32, y)
                                    })
                                }
                            };
                            base + def.depth_bias as f32
                        }
                    })
                    .collect();
                Ok(SpriteFrame::new(
                    u32::from(frame.frame_width),
                    u32::from(frame.frame_height),
                    offset_x,
                    offset_y,
                    rgba,
                    depth,
                ))
            }
            VisualKind::Vxl { hva } => {
                let material = &self.materials[key.material as usize];
                let vxl = self
                    .vxls
                    .get(&material.image)
                    .ok_or_else(|| error(&def.image, "VXL was not loaded"))?;
                let hva = self
                    .hvas
                    .get(material.hva.as_deref().unwrap_or_default())
                    .ok_or_else(|| error(hva, "HVA was not loaded"))?;
                let vpl = material
                    .vpl
                    .as_ref()
                    .map(|name| {
                        self.vpls
                            .get(name)
                            .ok_or_else(|| error(name, "VPL was not loaded"))
                    })
                    .transpose()?;
                let image =
                    voxel::rasterize_with_lighting(vxl, hva, palette, key.frame, key.heading, vpl)
                        .map_err(|e| error(&def.image, e.to_string()))?;
                let pixels = image.width as usize * image.height as usize;
                if pixels > self.limits.max_frame_pixels {
                    return Err(error(&def.image, "frame pixel budget exhausted"));
                }
                Ok(SpriteFrame::new(
                    image.width,
                    image.height,
                    image.offset_x - def.anchor[0],
                    image.offset_y - def.anchor[1],
                    image.rgba,
                    image.depth,
                ))
            }
        }
    }
}
