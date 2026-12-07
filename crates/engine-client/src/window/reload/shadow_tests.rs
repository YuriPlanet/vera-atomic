// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::terrain::TerrainIndex;
use engine_assets::{AssetError, SharedBytes};
use engine_render_proto::Layer;

struct Source;
impl ArchiveSource for Source {
    fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
        let bytes = match name {
            "dot.pal" => vec![0; 768],
            "dot.shp" | "infshdw.shp" => {
                let mut data: Vec<u8> = [0_u16, 1, 1, 1, 0, 0, 1, 1]
                    .into_iter()
                    .flat_map(u16::to_le_bytes)
                    .collect();
                data.extend_from_slice(&[0; 12]);
                data.extend_from_slice(&32_u32.to_le_bytes());
                data.push(1);
                data
            }
            _ => return Ok(None),
        };
        Ok(Some(SharedBytes::from(Arc::<[u8]>::from(bytes))))
    }
}

#[test]
fn paused_visual_reload_retains_air_shadow_ground_anchor() {
    let (mut reload, active) = super::tests::sandbox();
    let host = &active.host;
    let visual = |anchor| {
        format!(
            "[Visual:Scout]\nKind=SHP\nImage=dot.shp\nPalette=dot.pal\nShadowImage=infshdw.shp\nShadowFrame=0\nAnchor={anchor}\n"
        )
    };
    let file = |text: String| {
        Some(IniFile {
            name: "visuals.ini".into(),
            text,
        })
    };
    reload.accepted.visuals = file(visual("0,0"));
    let config = reload
        .accepted
        .visual_config(host.rules(), host.symbols())
        .unwrap()
        .unwrap();
    let mut old = SceneVisuals::load(config, &Source, host.map().bounds()).unwrap();
    let mut frame = host.snapshot();
    frame.entities[0].layer = Layer::Air;
    frame.entities[0].z = 1_i64 << 32;
    let terrain = TerrainIndex::new(host.terrain());
    let alpha = host.visual_alpha();
    old.update_with_terrain(&frame, &[], &alpha, Some(&terrain), Some(host))
        .unwrap();
    let staged = reload
        .prepare(
            ConfigFiles {
                rules: super::tests::rule(
                    "[Locomotor:OverlayWalk]\nMode=GroundTrack\nSpeed=0.5\n[UiPanel:Lab]\n",
                ),
                visuals: file(visual("1,0")),
                ..Default::default()
            },
            CurrentSandbox {
                terrain: Some(&terrain),
                host,
                frame: &frame,
                visual_alpha: &alpha,
                visuals: &old,
                sidebar: None,
                audio: None,
                selected: &BTreeSet::new(),
                viewport: None,
                recording: true,
            },
            || Ok(Source),
            || Ok(Source),
        )
        .unwrap()
        .visuals
        .unwrap();
    let shadow = |visuals: &SceneVisuals| {
        visuals
            .sprites
            .instances
            .iter()
            .find(|item| item.frame.darken())
            .map(|item| item.position)
    };
    assert_eq!(shadow(&old), Some([0.5, 0.5, 0.0]));
    assert_eq!(shadow(&staged), shadow(&old));
}
