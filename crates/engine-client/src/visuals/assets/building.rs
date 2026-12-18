// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! SHP building-body frame bounds shared by validation and drawing.
use super::{VisualAssets, error};
use crate::visuals::FrameLayout;
use crate::visuals::{VisualConfig, VisualError, VisualKind};
use std::collections::BTreeMap;

pub(super) fn body_frame(frame: u32, count: usize) -> u32 {
    let available = if count > 1 { count / 2 } else { count };
    frame.min(available.saturating_sub(1) as u32)
}

/// Check exactly the clamped frames the layout can reach, including a shadow offset.
pub(super) fn first_bad(
    layout: FrameLayout,
    count: usize,
    invalid: &[usize],
    offset: usize,
) -> Option<usize> {
    for facing in 0..u32::from(layout.facings) {
        let start = layout
            .start
            .checked_add(facing.checked_mul(layout.facing_stride)?)?;
        let end = start.checked_add(layout.frames.checked_sub(1)?)?;
        let first = body_frame(start, count) as usize + offset;
        let last = body_frame(end, count) as usize + offset;
        if let Some(&bad) = invalid.get(invalid.partition_point(|&frame| frame < first))
            && bad <= last
        {
            return Some(bad);
        }
    }
    None
}

fn first_bad_synced(
    layout: FrameLayout,
    source_count: usize,
    clamped: bool,
    invalid: &[usize],
    offset: usize,
    target_count: usize,
) -> Option<usize> {
    if target_count == 0 {
        return None;
    }
    for facing in 0..u32::from(layout.facings) {
        let start = layout
            .start
            .checked_add(facing.checked_mul(layout.facing_stride)?)?;
        let end = start.checked_add(layout.frames.checked_sub(1)?)?;
        let first = if clamped {
            body_frame(start, source_count)
        } else {
            start
        } as usize;
        let last = if clamped {
            body_frame(end, source_count)
        } else {
            end
        } as usize;
        if first >= target_count {
            continue;
        }
        let first = first + offset;
        let last = last.min(target_count - 1) + offset;
        if let Some(&bad) = invalid.get(invalid.partition_point(|&frame| frame < first))
            && bad <= last
        {
            return Some(bad);
        }
    }
    None
}

pub(super) fn validate_sync(
    assets: &VisualAssets,
    config: &VisualConfig,
    invalid: &BTreeMap<String, Vec<usize>>,
) -> Result<(), VisualError> {
    for (template, layers) in config.layers.iter().enumerate() {
        let Some(primary) = config.defs[template].as_ref() else {
            continue;
        };
        let Some(binding) = &assets.bindings.material_by_template[template] else {
            continue;
        };
        let mut sources = vec![(primary, binding)];
        for (index, layer) in layers
            .iter()
            .enumerate()
            .filter(|(_, layer)| layer.state.replace_body)
        {
            if let Some(binding) = &assets.bindings.material_by_layer[template][index] {
                sources.push((&layer.visual, binding));
            }
        }
        for (index, layer) in layers
            .iter()
            .enumerate()
            .filter(|(_, layer)| layer.state.sync_body)
        {
            let Some(target) = &assets.bindings.material_by_layer[template][index] else {
                continue;
            };
            let target_image = &assets.materials[target.id as usize].image;
            let Some(target_shp) = assets.shps.get(target_image) else {
                return Err(error(&layer.visual.image, "FrameSync requires SHP images"));
            };
            let count = target_shp.frames.len();
            let target_count = if layer.visual.shadow {
                count / 2
            } else {
                count
            };
            for (def, source) in &sources {
                if !matches!(def.kind, VisualKind::Shp) {
                    return Err(error(&layer.visual.image, "FrameSync requires an SHP body"));
                }
                let source_image = &assets.materials[source.id as usize].image;
                let source_count = assets.shps[source_image].frames.len();
                for layout in def.layouts() {
                    layout
                        .max_frame(false)
                        .ok_or_else(|| error(&def.image, "invalid SHP frame layout"))?;
                    if let Some(bad) = invalid.get(target_image) {
                        for offset in [0, if layer.visual.shadow { count / 2 } else { 0 }] {
                            let bad_frame = first_bad_synced(
                                layout,
                                source_count,
                                def.body_half,
                                bad,
                                offset,
                                target_count,
                            );
                            if bad_frame.is_some() {
                                return Err(error(
                                    &layer.visual.image,
                                    "FrameSync reaches an invalid SHP frame",
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(())
}
