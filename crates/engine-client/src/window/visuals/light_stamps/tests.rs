// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::window::visuals::runtime_tests::{Practice, entity, packet};
use crate::{sprite::SpriteScene, visuals::VisualConfig};
use engine_assets::{ArchiveSource, AssetError, SharedBytes};
use engine_render_proto::fog::{FogMode, FogView};
use std::sync::Arc;

fn cfg(image: &str) -> Result<VisualConfig, crate::visuals::VisualError> {
    let rules = engine_schema::compile_ini("test", "[Entity:Lamp]").unwrap();
    VisualConfig::compile(
        "visuals.ini",
        &format!("[AlphaImage:Lamp]\nImage={image}\nOffsetX=-3"),
        &rules.rules,
        &rules.symbols,
    )
}

struct Mask;
impl ArchiveSource for Mask {
    fn read(&self, _: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
        let mut bytes = Vec::new();
        for v in [0u16, 4, 2, 2] {
            bytes.extend_from_slice(&v.to_le_bytes());
        }
        for i in 0..2u32 {
            for v in [1u16, 0, 2, 2] {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
            bytes.extend_from_slice(&[0; 12]);
            bytes.extend_from_slice(&(56 + 4 * i).to_le_bytes());
        }
        bytes.extend_from_slice(&[254, 255, 0, 127, 50, 60, 70, 80]);
        Ok(Some(Arc::<[u8]>::from(bytes).into()))
    }
}

#[test]
fn light_moves_rotates_and_is_removed_at_the_observation_boundary() {
    assert!(cfg("test.pal").is_err());
    assert!(cfg("test.shp\nWhen.OwnerCounter=NoSuchPower").is_err());
    assert!(SceneVisuals::load(cfg("practice.shp").unwrap(), &Practice, None).is_err());
    let visuals = SceneVisuals::load(cfg("mask.shp").unwrap(), &Mask, None).unwrap();
    let camera = Camera {
        center: [0.; 2],
        zoom: 1.,
        size: [256.; 2],
    };
    let scene = SpriteScene::default();
    let draw = |p: &RenderFramePacket| {
        let mut geometry = Geometry::empty(&scene);
        visuals.append_light_stamps(&mut geometry, &camera, p, None);
        geometry.light_stamps
    };
    let mut p = packet(1, &[entity(0, 0, 0, 0)]);
    let first = draw(&p).pop().unwrap();
    assert_eq!(first.origin, [-5, -1]);
    assert_eq!(&*first.indices, &[127, 254, 255, 127, 127, 0, 127, 127]);
    p.entities[0].x = 1 << 32;
    p.entities[0].facing = 32768;
    let next = draw(&p).pop().unwrap();
    assert_eq!(next.origin, [25, 14]);
    assert_eq!(&next.indices[1..3], &[50, 60]);
    p.observer = Some(1);
    p.fog = Some(FogView {
        observer: 1,
        allied_houses: 2,
        mode: FogMode::ShroudAndFog,
        min: [0, 0],
        width: 2,
        height: 1,
        cells: vec![2, 1].into(),
    });
    assert!(draw(&p).is_empty());
    p.entities[0].x = 0;
    assert_eq!(draw(&p).len(), 1);
    p.observer = Some(0);
    assert!(draw(&p).is_empty());
    p.fog = None;
    p.entities[0].blueprint_pending = true;
    assert!(draw(&p).is_empty());
    p.entities[0].blueprint_pending = false;
    p.entities[0].x = 64 << 32;
    assert!(draw(&p).is_empty());
}

#[test]
#[ignore = "reads installed retail light masks"]
fn retail_light_index_plane_respects_missing_optional_art() {
    let root = std::env::var_os("VERA_ASSET_ROOT").unwrap();
    let source = crate::app::retail::open_visual_sources(std::path::Path::new(&root)).unwrap();
    // The stock INI names a test mask the archives don't ship. A mod can supply it.
    let present = source
        .read("alphatst.shp", 16 * 1024 * 1024)
        .unwrap()
        .is_some();
    let visuals =
        SceneVisuals::load(cfg("alphatst.shp\nOptional=yes").unwrap(), &source, None).unwrap();
    let (_, assets) = visuals.assets.as_ref().unwrap();
    assert_eq!(assets.alpha_masks.contains_key("alphatst.shp"), present);
    assert_eq!(
        SceneVisuals::load(cfg("alphatst.shp").unwrap(), &source, None).is_ok(),
        present
    );
    println!("ALPHATST installed={present}");
}
