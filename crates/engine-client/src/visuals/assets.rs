// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded scene-lifetime source decoding and presentation-frame caching.
use super::config::ShpDepthMode;
use super::{Remap, VisualConfig, VisualDef, VisualError, VisualKind, VisualPose, voxel};
use crate::sprite::SpriteFrame;
use engine_assets::{
    ArchiveSource, SharedBytes, hva_file::HvaFile, pal_file::Palette, shp_file::ShpFile,
    vxl_file::VxlFile,
};
use engine_render_proto::Entity;
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Copy, Debug)]
pub struct AssetLimits {
    pub max_asset_bytes: usize,
    pub max_source_bytes: usize,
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
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct MaterialKey {
    image: String,
    palette: String,
    hva: Option<String>,
    anchor: [i32; 2],
    depth_mode: ShpDepthMode,
    depth_bias: i32,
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
    palettes: BTreeMap<String, Palette>,
    materials: Vec<MaterialKey>,
    material_by_template: Vec<Option<u32>>,
    frames: BTreeMap<FrameKey, Arc<SpriteFrame>>,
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
            palettes: BTreeMap::new(),
            materials: Vec::new(),
            material_by_template: vec![None; config.defs.len()],
            frames: BTreeMap::new(),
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
        for def in config.defs.iter().flatten() {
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
                        let used: usize = shp.frames.iter().map(|frame| frame.pixels.len()).sum();
                        pixels_left = pixels_left
                            .checked_sub(used)
                            .ok_or_else(|| error(&def.image, "SHP pixel budget exhausted"))?;
                        out.shps.insert(image.clone(), shp);
                    }
                    let shp = &out.shps[&image];
                    for layout in [Some(def.idle), def.fire].into_iter().flatten() {
                        let end = layout.start
                            + (u32::from(layout.facings) - 1) * layout.facing_stride
                            + layout.frames
                            - 1;
                        if end as usize >= shp.frames.len() {
                            return Err(error(
                                &def.image,
                                format!("frame {end} exceeds SHP frame count {}", shp.frames.len()),
                            ));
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
                    for layout in [Some(def.idle), def.fire].into_iter().flatten() {
                        if layout
                            .start
                            .checked_add(layout.frames - 1)
                            .is_none_or(|last| last >= animation.frame_count)
                        {
                            return Err(error(hva, "configured HVA frame is out of range"));
                        }
                    }
                }
            }
            let material = MaterialKey {
                image,
                palette: def.palette.to_ascii_lowercase(),
                hva: match &def.kind {
                    VisualKind::Shp => None,
                    VisualKind::Vxl { hva } => Some(hva.to_ascii_lowercase()),
                },
                anchor: def.anchor,
                depth_mode: def.depth_mode,
                depth_bias: def.depth_bias,
            };
            let next = out.materials.len() as u32;
            let id = *material_ids.entry(material.clone()).or_insert_with(|| {
                out.materials.push(material);
                next
            });
            out.material_by_template[def.template_id as usize] = Some(id);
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
        let material_id = self
            .material_by_template
            .get(entity.template_id as usize)
            .copied()
            .flatten()
            .ok_or_else(|| error(&def.image, "visual definition was not loaded"))?;
        let material = &self.materials[material_id as usize];
        let hva_matches = match (&def.kind, &material.hva) {
            (VisualKind::Shp, None) => true,
            (VisualKind::Vxl { hva }, Some(loaded)) => hva.eq_ignore_ascii_case(loaded),
            _ => false,
        };
        if !def.image.eq_ignore_ascii_case(&material.image)
            || !def.palette.eq_ignore_ascii_case(&material.palette)
            || def.anchor != material.anchor
            || def.depth_mode != material.depth_mode
            || def.depth_bias != material.depth_bias
            || !hva_matches
        {
            return Err(error(
                &def.image,
                "visual configuration differs from loaded assets",
            ));
        }
        let (layout, elapsed) = match pose {
            VisualPose::Idle { elapsed_frames } => (def.idle, elapsed_frames),
            VisualPose::Firing { elapsed_frames } => (
                def.fire.unwrap_or(def.idle),
                if def.fire.is_some() {
                    elapsed_frames
                } else {
                    0
                },
            ),
        };
        let raw_facing = entity.facing.wrapping_add(layout.facing_offset);
        let direction = u32::from(raw_facing) * u32::from(layout.facings) / 65_536;
        let heading = ((direction * 65_536 / u32::from(layout.facings)) & 65_535) as u16;
        let frame = match def.kind {
            VisualKind::Shp => layout
                .frame(entity.facing, elapsed)
                .ok_or_else(|| error(&def.image, "frame index overflow"))?,
            VisualKind::Vxl { .. } => {
                layout.start
                    + ((elapsed / u64::from(layout.ticks_per_frame)) % u64::from(layout.frames))
                        as u32
            }
        };
        let house = (def.remap == Remap::House).then_some(entity.house);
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
        if let Some(frame) = self.frames.get(&key) {
            return Ok(ResolvedVisual {
                frame: Arc::clone(frame),
                opacity: config.alpha(entity),
            });
        }
        if self.frames.len() >= self.limits.max_cached_frames {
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
            opacity: config.alpha(entity),
        })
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
                let offset_y = i32::from(frame.frame_y as i16) - def.anchor[1];
                let depth = rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .enumerate()
                    .map(|(index, pixel)| {
                        if pixel[3] == 0 {
                            f32::NEG_INFINITY
                        } else {
                            let row = index / usize::from(frame.frame_width);
                            let base = match def.depth_mode {
                                ShpDepthMode::Vertical => -(offset_y as f32 + row as f32 + 0.5),
                                ShpDepthMode::Flat => 0.0,
                            };
                            base + def.depth_bias as f32
                        }
                    })
                    .collect();
                Ok(SpriteFrame::new(
                    u32::from(frame.frame_width),
                    u32::from(frame.frame_height),
                    i32::from(frame.frame_x as i16) - def.anchor[0],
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
                let image = voxel::rasterize(vxl, hva, palette, key.frame, key.heading)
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
