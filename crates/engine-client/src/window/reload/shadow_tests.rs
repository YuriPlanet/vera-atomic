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

#[test]
fn terrain_shadow_f5_stages_same_topology_and_preserves_old_on_error() {
    use engine_map::retail::TerrainVisualCell;
    let (mut reload, active) = super::tests::sandbox();
    let host = &active.host;
    let file = |text: String| {
        Some(IniFile {
            name: "visuals.ini".into(),
            text,
        })
    };
    let original = "[TerrainShadow:Ground]\nTileIndex=7\nImage=dot.shp\nFrame=0\nOffset=0,0\n";
    reload.accepted.visuals = file(original.into());
    let config = reload
        .accepted
        .visual_config(host.rules(), host.symbols())
        .unwrap()
        .unwrap();
    let old_visuals = SceneVisuals::load(config, &Source, host.map().bounds()).unwrap();
    let topology = support::retail::TerrainShadows::from_cells(&[TerrainVisualCell {
        coord: CellCoord { x: 0, y: 0 },
        tile_index: 7,
        subtile: 0,
        ramp: Some(0),
    }]);
    let old = topology
        .rebuild(host.map(), old_visuals.config(), &Source)
        .unwrap();
    let camera = crate::Camera {
        center: [0.0, 15.0],
        zoom: 1.0,
        size: [20.0; 2],
    };
    let count = |shadows: &support::retail::TerrainShadows| {
        let mut sprites = crate::sprite::SpriteScene::default();
        shadows.append_visible(&camera, &mut sprites);
        sprites.instances.len()
    };
    assert_eq!(count(&old), 1);
    let frame = host.snapshot();
    let alpha = host.visual_alpha();
    let prepare = |text: String| {
        reload
            .prepare(
                ConfigFiles {
                    rules: super::tests::rule(
                        "[Locomotor:OverlayWalk]\nMode=GroundTrack\nSpeed=0.5\n[UiPanel:Lab]\n",
                    ),
                    visuals: file(text),
                    ..Default::default()
                },
                CurrentSandbox {
                    terrain: None,
                    host,
                    frame: &frame,
                    visual_alpha: &alpha,
                    visuals: &old_visuals,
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
    };
    let equivalent = prepare(format!("; comment\n{original}"));
    assert!(
        equivalent.visuals.is_none(),
        "comment-only reload keeps current assets"
    );
    let changed = prepare(original.replace("Offset=0,0", "Offset=0,1"));
    let staged = stage_terrain_shadows(&old, changed.visuals.as_ref(), host, &Source)
        .unwrap()
        .unwrap();
    assert_eq!(
        count(&staged),
        0,
        "receiver outside imported topology is skipped"
    );
    let broken = prepare(original.replace("dot.shp", "missing.shp"));
    let error = stage_terrain_shadows(&old, broken.visuals.as_ref(), host, &Source)
        .err()
        .unwrap();
    assert_eq!(
        (error.source.as_str(), error.section.as_str(), error.line),
        ("visuals.ini", "TerrainShadow:Ground", 3)
    );
    assert_eq!(count(&old), 1, "failed staging keeps the old shadow");
    assert!(changed.world.is_none() && broken.world.is_none());
}
