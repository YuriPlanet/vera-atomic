// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{AssetLimits, ResolvedVisual, VisualAssets, VisualConfig, VisualPose};
use engine_assets::{ArchiveSource, AssetError, SharedBytes};
use engine_render_proto::{Entity, Handle, Layer};
use engine_schema::compile_ini;
use std::{collections::BTreeMap, sync::Arc};

#[cfg(feature = "window")]
mod beam;
mod building_depth;
mod building_p2;
mod config;
mod connectivity;
mod discovery;
mod fog;
mod infantry;
mod missing;
mod resource;
mod shp;
mod skirmish_c1;
#[cfg(feature = "window")]
mod smudge;
mod voxel;

struct Source(BTreeMap<String, Vec<u8>>);

impl ArchiveSource for Source {
    fn read(&self, name: &str, max: usize) -> Result<Option<SharedBytes>, AssetError> {
        match self.0.get(&name.to_ascii_lowercase()) {
            Some(bytes) if bytes.len() > max => Err(AssetError::ParseError {
                format: "fixture".into(),
                detail: "too large".into(),
            }),
            Some(bytes) => Ok(Some(Arc::<[u8]>::from(bytes.clone()).into())),
            None => Ok(None),
        }
    }
}

fn shp() -> Vec<u8> {
    let mut bytes = Vec::new();
    for value in [0_u16, 2, 2, 1, 1, 1, 2, 2] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&[0; 12]);
    bytes.extend_from_slice(&32_u32.to_le_bytes());
    bytes.extend_from_slice(&[0, 16, 31, 10]);
    bytes
}

fn two_frame_shp() -> Vec<u8> {
    shp_frames(&[[1, 1]; 2])
}

fn shp_frames(sizes: &[[u16; 2]]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for value in [0_u16, 1, 1, sizes.len() as u16] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    let mut offset = 8 + sizes.len() as u32 * 24;
    let mut pixels = Vec::new();
    for (index, &[width, height]) in sizes.iter().enumerate() {
        for value in [0_u16, 0, width, height] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        let count = u32::from(width) * u32::from(height);
        bytes.extend_from_slice(&[0; 12]);
        bytes.extend_from_slice(&(if count == 0 { 0 } else { offset }).to_le_bytes());
        pixels.extend(std::iter::repeat_n(index as u8 + 1, count as usize));
        offset += count;
    }
    bytes.extend_from_slice(&pixels);
    bytes
}

fn rules() -> engine_schema::Compilation {
    compile_ini("rules.ini", "[Entity:Tank]\nAbilities=Gun\n[Ability:Gun]\n[Entity:Plan]\nBlueprint=yes\nFootprint=Offset(0,0)\n").unwrap()
}

fn entity(template_id: u32, pending: bool) -> Entity {
    Entity {
        handle: Handle(1),
        x: 0,
        y: 0,
        z: 0,
        layer: Layer::Ground,
        surface_id: 0,
        facing: 0,
        identity: engine_render_proto::Identity::trusted(0),
        template_id,
        blueprint_pending: pending,
        health: None,
        turret_facing: None,
        teleport_seq: None,
    }
}
