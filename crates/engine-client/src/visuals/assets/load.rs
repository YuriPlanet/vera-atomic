// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Decode named scene assets and validate the configured frame layouts.
use super::{AssetLimits, MaterialKey, VisualAssets, empty_shp_frame, error};
use crate::{
    sprite::MAX_SPRITE_FRAME_EXTENT,
    visuals::{
        FrameLayout, VisualConfig, VisualError, VisualKind,
        building_depth::{self, BuildingDepth, DepthShape},
        config::ShpDepthMode,
        voxel,
    },
};
use engine_assets::{
    ArchiveSource, SharedBytes,
    hva_file::HvaFile,
    pal_file::Palette,
    shp_file::{ShpFile, ShpFrame},
    vpl_file::{MAX_VPL_BYTES, VplFile},
    vxl_file::VxlFile,
};
use std::collections::BTreeMap;

fn read_asset(
    source: &impl ArchiveSource,
    name: &str,
    raw: &mut BTreeMap<String, Option<SharedBytes>>,
    remaining: &mut usize,
    maximum: usize,
) -> Result<SharedBytes, VisualError> {
    if !read_optional_asset(source, name, raw, remaining, maximum)? {
        return Err(error(name, "asset not found"));
    }
    Ok(raw[&name.to_ascii_lowercase()]
        .as_ref()
        .expect("asset was cached")
        .clone())
}

fn read_optional_asset(
    source: &impl ArchiveSource,
    name: &str,
    raw: &mut BTreeMap<String, Option<SharedBytes>>,
    remaining: &mut usize,
    maximum: usize,
) -> Result<bool, VisualError> {
    let key = name.to_ascii_lowercase();
    if let Some(bytes) = raw.get(&key) {
        if let Some(bytes) = bytes
            && bytes.len() > maximum
        {
            return Err(error(
                name,
                engine_assets::AssetError::ReadLimitExceeded {
                    maximum,
                    actual: bytes.len() as u64,
                }
                .to_string(),
            ));
        }
        return Ok(bytes.is_some());
    }
    let Some(bytes) = source
        .read(name, maximum)
        .map_err(|e| error(name, e.to_string()))?
    else {
        raw.insert(key, None);
        return Ok(false);
    };
    *remaining = remaining
        .checked_sub(bytes.len())
        .ok_or_else(|| error(name, "source byte budget exhausted"))?;
    raw.insert(key, Some(bytes));
    Ok(true)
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
        Self::load_inner(config, source, limits, false)
    }

    /// Load available materials and leave missing grid art to generated markers.
    pub fn load_allow_missing(
        config: &VisualConfig,
        source: &impl ArchiveSource,
        limits: AssetLimits,
    ) -> Result<Self, VisualError> {
        Self::load_inner(config, source, limits, true)
    }

    fn load_inner(
        config: &VisualConfig,
        source: &impl ArchiveSource,
        limits: AssetLimits,
        allow_missing: bool,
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
                .map(|layers| vec![None; layers.len()])
                .collect(),
            material_by_resource: vec![None; config.resources.len()],
            allow_missing,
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
            if layer.is_some_and(|index| index != usize::MAX)
                && out.material_by_template[template].is_none()
            {
                continue;
            }
            if layer.is_none()
                && def.optional
                && (!read_optional_asset(
                    source,
                    &def.image,
                    &mut raw,
                    &mut source_left,
                    limits.max_asset_bytes,
                )? || !read_optional_asset(
                    source,
                    &def.palette,
                    &mut raw,
                    &mut source_left,
                    limits.max_asset_bytes.min(768),
                )?)
            {
                continue;
            }
            if allow_missing {
                let mut dependencies = vec![
                    (def.image.as_str(), limits.max_asset_bytes),
                    (def.palette.as_str(), limits.max_asset_bytes.min(768)),
                ];
                if let VisualKind::Vxl { hva } = &def.kind {
                    dependencies.push((hva, limits.max_asset_bytes));
                }
                if let Some(vpl) = &def.vpl {
                    dependencies.push((vpl, limits.max_asset_bytes.min(MAX_VPL_BYTES)));
                }
                if layer.is_none() && matches!(def.depth_mode, ShpDepthMode::Building(_)) {
                    dependencies.push((building_depth::FILE, limits.max_asset_bytes));
                }
                let mut complete = true;
                for (name, maximum) in dependencies {
                    if !read_optional_asset(source, name, &mut raw, &mut source_left, maximum)? {
                        complete = false;
                        break;
                    }
                }
                if !complete {
                    continue;
                }
            }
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
                out.material_by_layer[template][layer] = Some(id);
            } else {
                out.material_by_template[template] = Some(id);
            }
        }
        Ok(out)
    }
}
