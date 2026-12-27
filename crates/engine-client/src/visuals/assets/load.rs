// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Decode named scene assets and validate the configured frame layouts.
use super::{AssetLimits, MaterialBinding, MaterialKey, VisualAssets, empty_shp_frame, error};
use crate::{
    sprite::MAX_SPRITE_FRAME_EXTENT,
    visuals::{
        FrameLayout, VisualConfig, VisualError, VisualKind,
        building_depth::{self, BuildingDepth, DepthShape},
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
use std::{collections::BTreeMap, sync::Arc};

pub(super) fn read_asset(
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

fn authored_image_error(mut issue: VisualError, authored: &str, selected: &str) -> VisualError {
    if !authored.eq_ignore_ascii_case(selected) && issue.source.eq_ignore_ascii_case(selected) {
        issue.message = format!("selected asset {selected}: {}", issue.message);
        issue.source = authored.to_owned();
    }
    issue
}

/// Decode once and retain frame validity for every use of the shared SHP.
// Theater aliases can point to identical files. Only share the decoded
// indices, never the material, palette, or the frame validation rules.
#[derive(Default)]
pub(super) struct ShpIndex {
    pub(super) invalid: BTreeMap<String, Vec<usize>>,
    sources: BTreeMap<u64, Vec<String>>,
    // Multiple sheets can reuse a shadow or an idle frame with different
    // offsets, radar colours or palettes. Only the index plane is immutable.
    planes: std::collections::HashSet<Arc<[u8]>>,
}

pub(super) fn load_shp(
    out: &mut VisualAssets,
    source: &impl ArchiveSource,
    name: &str,
    raw: &mut BTreeMap<String, Option<SharedBytes>>,
    source_left: &mut usize,
    pixels_left: &mut usize,
    index: &mut ShpIndex,
) -> Result<(), VisualError> {
    let key = name.to_ascii_lowercase();
    if out.shps.contains_key(&key) {
        return Ok(());
    }
    let bytes = read_asset(source, name, raw, source_left, out.limits.max_asset_bytes)?;
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut digest = DefaultHasher::new();
    bytes[..].hash(&mut digest);
    let names = index.sources.entry(digest.finish()).or_default();
    for other in names.iter() {
        if raw[other].as_deref() == Some(&bytes[..]) {
            if let Some(invalid) = index.invalid.get(other) {
                index.invalid.insert(key.clone(), invalid.clone());
            }
            out.shps.insert(key, Arc::clone(&out.shps[other]));
            return Ok(());
        }
    }
    let mut shp = ShpFile::from_bytes_bounded(&bytes, *pixels_left)
        .map_err(|e| error(name, e.to_string()))?;
    let mut used = 0;
    let mut invalid = Vec::new();
    let planes = &mut index.planes;
    for (index, frame) in shp.frames.iter_mut().enumerate() {
        if let Some(shared) = planes.get(&frame.pixels) {
            frame.pixels = Arc::clone(shared);
        } else {
            used += frame.pixels.len();
            planes.insert(Arc::clone(&frame.pixels));
        }
        if !valid_shp_frame(frame, out.limits.max_frame_pixels) {
            invalid.push(index);
        }
    }
    *pixels_left = pixels_left
        .checked_sub(used)
        .ok_or_else(|| error(name, "SHP pixel budget exhausted"))?;
    if !invalid.is_empty() {
        index.invalid.insert(key.clone(), invalid);
    }
    names.push(key.clone());
    out.shps.insert(key, Arc::new(shp));
    Ok(())
}

/// Query sorted bad frame indices by the layout's actually reachable ranges.
pub(super) fn first_bad_shp_frame(
    layout: FrameLayout,
    last: usize,
    invalid: &[usize],
) -> Option<usize> {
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
            observer: None,
            shroud_mask: None,
            fog_mask: None,
            alpha_masks: BTreeMap::new(),
            shps: BTreeMap::new(),
            vxls: BTreeMap::new(),
            hvas: BTreeMap::new(),
            vpls: BTreeMap::new(),
            palettes: BTreeMap::new(),
            palette_ids: BTreeMap::new(),
            palette_names: Vec::new(),
            building_shape: None,
            materials: Vec::new(),
            bindings: Default::default(),
            regional: Vec::new(),
            cache: super::frame_cache::FrameCache::new(
                limits.max_cached_frames,
                limits.max_cached_bytes,
            ),
            overlay_frames: BTreeMap::new(),
            blank: None,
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
        let mut shapes = BTreeMap::new();
        let mut shp_index = ShpIndex::default();
        for config in config.regions.iter().chain(std::iter::once(config)) {
            out.bindings = super::Bindings {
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
            };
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
            let alternates =
                config
                    .alternate_defs
                    .iter()
                    .enumerate()
                    .filter_map(|(template, def)| {
                        def.as_ref()
                            .map(|def| (template, Some(usize::MAX - 1), def))
                    });
            let resources = config
                .resource_art
                .iter()
                .enumerate()
                .map(|(id, def)| (id, Some(usize::MAX), def));
            let animations = config
                .animations
                .clips
                .iter()
                .enumerate()
                .map(|(id, clip)| (id, Some(usize::MAX - 2), &clip.visual));
            let smudges = config
                .smudge_art
                .iter()
                .enumerate()
                .map(|(id, def)| (id, Some(usize::MAX - 3), def));
            let map_overlays = config
                .map_overlays
                .values()
                .enumerate()
                .map(|(id, def)| (id, Some(usize::MAX - 4), def));
            for (template, layer, authored) in primary
                .chain(alternates)
                .chain(layers)
                .chain(resources)
                .chain(animations)
                .chain(smudges)
                .chain(map_overlays)
            {
                if layer.is_some_and(|index| {
                    index != usize::MAX
                        && index != usize::MAX - 2
                        && index != usize::MAX - 3
                        && index != usize::MAX - 4
                }) && out.bindings.material_by_template[template].is_none()
                {
                    continue;
                }
                let mut resolved = authored.clone();
                if layer == Some(usize::MAX - 2)
                    && let Some(backup) = &config.animations.clips[template].palette_fallback
                    && !read_optional_asset(
                        source,
                        &resolved.palette,
                        &mut raw,
                        &mut source_left,
                        limits.max_asset_bytes.min(768),
                    )?
                {
                    resolved.palette.clone_from(backup);
                }
                if let (Some(profile), Some(mode)) = (&config.asset_profile, authored.discovery) {
                    for candidate in profile.candidates(&authored.image, mode) {
                        if read_optional_asset(
                            source,
                            &candidate,
                            &mut raw,
                            &mut source_left,
                            limits.max_asset_bytes,
                        )
                        .map_err(|issue| authored_image_error(issue, &authored.image, &candidate))?
                        {
                            resolved.image = candidate;
                            break;
                        }
                    }
                }
                let def = &resolved;
                if (layer.is_none()
                    || layer == Some(usize::MAX - 3)
                    || layer == Some(usize::MAX - 4)
                    || def.voxel_parts.generated)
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
                let palette = def.palette.to_ascii_lowercase();
                if let std::collections::btree_map::Entry::Vacant(entry) =
                    out.palettes.entry(palette)
                {
                    let bytes = read_asset(
                        source,
                        &def.palette,
                        &mut raw,
                        &mut source_left,
                        limits.max_asset_bytes.min(768),
                    )?;
                    entry.insert(
                        Palette::from_bytes(&bytes)
                            .map_err(|e| error(&def.palette, e.to_string()))?,
                    );
                }
                let image = def.image.to_ascii_lowercase();
                if let Some(vpl) = &def.vpl {
                    let name = vpl.to_ascii_lowercase();
                    if let std::collections::btree_map::Entry::Vacant(entry) = out.vpls.entry(name)
                    {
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
                        load_shp(
                            &mut out,
                            source,
                            &def.image,
                            &mut raw,
                            &mut source_left,
                            &mut pixels_left,
                            &mut shp_index,
                        )
                        .map_err(|issue| {
                            authored_image_error(issue, &authored.image, &def.image)
                        })?;
                        let shp = &out.shps[&image];
                        if def.body_half && shp.frames.is_empty() {
                            return Err(error(
                                &def.image,
                                "building body requires at least one SHP frame",
                            ));
                        }
                        if def.shadow
                            && (shp.frames.is_empty() || !shp.frames.len().is_multiple_of(2))
                        {
                            return Err(error(
                                &def.image,
                                "Shadow requires two equal SHP frame halves",
                            ));
                        }
                        let sync_body = layer
                            .and_then(|index| config.layers.get(template)?.get(index))
                            .is_some_and(|layer| layer.state.sync_body);
                        for layout in def.layouts().filter(|_| !sync_body) {
                            let end = layout
                                .max_frame(false)
                                .ok_or_else(|| error(&def.image, "invalid SHP frame layout"))?;
                            if !def.body_half && end as usize >= shp.frames.len() {
                                return Err(error(
                                    &def.image,
                                    format!(
                                        "frame {end} exceeds SHP frame count {}",
                                        shp.frames.len()
                                    ),
                                ));
                            }
                            if def.shadow && !def.body_half && end as usize >= shp.frames.len() / 2
                            {
                                return Err(error(
                                    &def.image,
                                    "visual frame overlaps SHP shadow half",
                                ));
                            }
                            if def.shadow {
                                let shadow_start = (shp.frames.len() / 2) as u32;
                                if let Some(invalid) = shp_index.invalid.get(&image)
                                    && if def.body_half {
                                        super::building::first_bad(
                                            layout,
                                            shp.frames.len(),
                                            invalid,
                                            shadow_start as usize,
                                        )
                                    } else {
                                        let shadow_layout = FrameLayout {
                                            start: layout.start + shadow_start,
                                            ..layout
                                        };
                                        first_bad_shp_frame(
                                            shadow_layout,
                                            end as usize + shadow_start as usize,
                                            invalid,
                                        )
                                    }
                                    .is_some()
                                {
                                    return Err(error(
                                        &def.image,
                                        "shadow frame exceeds size budget",
                                    ));
                                }
                            }
                            if let Some(invalid) = shp_index.invalid.get(&image)
                                && let Some(index) = if def.body_half {
                                    super::building::first_bad(layout, shp.frames.len(), invalid, 0)
                                } else {
                                    first_bad_shp_frame(layout, end as usize, invalid)
                                }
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
                            columns_left =
                                columns_left.checked_sub(work.columns).ok_or_else(|| {
                                    error(&def.image, "voxel column budget exhausted")
                                })?;
                            out.vxls
                                .insert(image.clone(), Arc::new(voxel::Model::new(vxl)));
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
                            let parsed = HvaFile::from_bytes(&bytes)
                                .map_err(|e| error(hva, e.to_string()))?;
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
                        let vxl = out.vxls[&image].file();
                        let animation = &out.hvas[&name];
                        if def.shadow && def.shadow_index as usize >= vxl.limbs.len() {
                            return Err(error(&def.image, "ShadowIndex exceeds VXL section count"));
                        }
                        if vxl.limbs.len() != animation.section_names.len()
                            || (0..vxl.limbs.len())
                                .any(|index| !voxel::section_name_matches(vxl, animation, index))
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
                if let Some(name) = &def.shadow_image {
                    let key = name.to_ascii_lowercase();
                    load_shp(
                        &mut out,
                        source,
                        name,
                        &mut raw,
                        &mut source_left,
                        &mut pixels_left,
                        &mut shp_index,
                    )?;
                    let frame = out.shps[&key]
                        .frames
                        .get(def.shadow_frame as usize)
                        .ok_or_else(|| error(name, "ShadowFrame is out of range"))?;
                    if !valid_shp_frame(frame, limits.max_frame_pixels) {
                        return Err(error(name, "shadow frame exceeds size budget"));
                    }
                }
                let building_depth = if let Some(alignment) = def.depth_mode.alignment()
                    && alignment.use_shape
                {
                    let profile = if layer.is_some() {
                        out.bindings.material_by_template[template]
                            .as_ref()
                            .and_then(|binding| out.materials[binding.id as usize].building_depth)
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
                        BuildingDepth::new(
                            alignment,
                            shape,
                            &out.shps[&image],
                            def.shp_anchor(&out.shps[&image]),
                        )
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
                let hva = match &def.kind {
                    VisualKind::Shp => None,
                    VisualKind::Vxl { hva } => Some(hva.to_ascii_lowercase()),
                };
                let next = shapes.len() as u32;
                let shape_id = *shapes.entry((image.clone(), hva.clone())).or_insert(next);
                let material = MaterialKey {
                    shape_id,
                    y_sort: def.y_sort,
                    front_arc: def.front_arc,
                    image,
                    palette: def.palette.to_ascii_lowercase(),
                    primary_palette: (authored.palette != def.palette)
                        .then(|| authored.palette.to_ascii_lowercase().into_boxed_str()),
                    palette_style: def.palette_style.clone(),
                    hva,
                    vpl: def.vpl.as_ref().map(|name| name.to_ascii_lowercase()),
                    anchor: def.anchor,
                    center_anchor: def.center_anchor,
                    depth_mode: def.depth_mode,
                    depth_bias: def.depth_bias,
                    building_depth,
                };
                let next = out.materials.len() as u32;
                let id = *material_ids.entry(material.clone()).or_insert_with(|| {
                    out.materials.push(material);
                    next
                });
                let binding = MaterialBinding {
                    id,
                    authored_image: authored.image.to_ascii_lowercase(),
                    discovery: authored.discovery,
                };
                if layer == Some(usize::MAX) {
                    out.bindings.material_by_resource[template] = Some(binding);
                } else if layer == Some(usize::MAX - 4) {
                    out.bindings.material_by_map_overlay[template] = Some(binding);
                } else if layer == Some(usize::MAX - 3) {
                    out.bindings.material_by_smudge[template] = Some(binding);
                } else if layer == Some(usize::MAX - 2) {
                    out.bindings.material_by_animation[template] = Some(binding);
                } else if layer == Some(usize::MAX - 1) {
                    out.bindings.material_by_alternate[template] = Some(binding);
                } else if let Some(layer) = layer {
                    out.bindings.material_by_layer[template][layer] = Some(binding);
                } else {
                    out.bindings.material_by_template[template] = Some(binding);
                }
            }
            super::building::validate_sync(&out, config, &shp_index.invalid)?;
            out.regional.push(std::mem::take(&mut out.bindings));
        }
        out.bindings = out.regional.pop().unwrap();
        let fog = config.fog_visual();
        for (is_shroud, name) in [(true, &fog.shroud_image), (false, &fog.fog_image)] {
            let Some(name) = name else { continue };
            if !is_shroud
                && fog
                    .shroud_image
                    .as_ref()
                    .is_some_and(|other| other.eq_ignore_ascii_case(name))
            {
                out.fog_mask = out.shroud_mask.clone();
                continue;
            }
            load_shp(
                &mut out,
                source,
                name,
                &mut raw,
                &mut source_left,
                &mut pixels_left,
                &mut shp_index,
            )
            .map_err(|issue| fog.asset_error(is_shroud, issue))?;
            let key = name.to_ascii_lowercase();
            if shp_index
                .invalid
                .get(&key)
                .is_some_and(|frames| !frames.is_empty())
            {
                return Err(
                    fog.asset_error(is_shroud, error(name, "fog frame exceeds size budget"))
                );
            }
            let mask = super::fog::decode(name, &out.shps[&key], limits, &mut pixels_left, 0xfe)
                .map_err(|issue| fog.asset_error(is_shroud, issue))?;
            if is_shroud {
                out.shroud_mask = Some(mask);
            } else {
                out.fog_mask = Some(mask);
            }
        }
        for (key, optional) in config.mask_files() {
            if out.alpha_masks.contains_key(key)
                || (optional
                    && !read_optional_asset(
                        source,
                        key,
                        &mut raw,
                        &mut source_left,
                        limits.max_asset_bytes,
                    )?)
            {
                continue;
            }
            load_shp(
                &mut out,
                source,
                key,
                &mut raw,
                &mut source_left,
                &mut pixels_left,
                &mut shp_index,
            )?;
            let shape = &out.shps[key];
            if shp_index.invalid.contains_key(key) || !shape.frames.len().is_power_of_two() {
                return Err(error(
                    key,
                    "AlphaImage requires 1, 2, 4, …, 256 valid directional frames",
                ));
            }
            let mask = super::fog::decode(key, shape, limits, &mut pixels_left, 127)?;
            out.alpha_masks.insert(key.clone(), mask);
        }
        let (overlay_count, overlay_bytes) = super::overlay::load(
            &mut out,
            config.overlay_frames(),
            source,
            &mut raw,
            &mut source_left,
            &mut pixels_left,
            &mut shp_index,
        );
        out.cache = super::frame_cache::FrameCache::new(
            limits.max_cached_frames - overlay_count,
            limits.max_cached_bytes - overlay_bytes,
        );
        out.palette_names = out.palettes.keys().cloned().collect();
        out.palette_ids = out
            .palette_names
            .iter()
            .enumerate()
            .map(|(id, name)| (name.clone(), id as u32))
            .collect();
        Ok(out)
    }
}
