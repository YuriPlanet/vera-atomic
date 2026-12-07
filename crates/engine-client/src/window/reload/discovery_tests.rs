// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_assets::{AssetError, SharedBytes};

struct Source;
struct MissingAlternate;
impl ArchiveSource for MissingAlternate {
    fn read(&self, name: &str, max: usize) -> Result<Option<SharedBytes>, AssetError> {
        if name.eq_ignore_ascii_case("tankwo.hva") {
            Ok(None)
        } else {
            Source.read(name, max)
        }
    }
}
impl ArchiveSource for Source {
    fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
        let bytes = match name.to_ascii_lowercase().as_str() {
            "unit.pal" => {
                let mut palette = vec![0; 768];
                palette[30] = 63;
                palette[34] = 63;
                palette
            }
            "gaank.sno" | "gbank.sno" => {
                let mut shp: Vec<u8> = [0_u16, 1, 1, 1, 0, 0, 1, 1]
                    .into_iter()
                    .flat_map(u16::to_le_bytes)
                    .collect();
                shp.extend_from_slice(&[0; 12]);
                shp.extend_from_slice(&32_u32.to_le_bytes());
                shp.push(if name.eq_ignore_ascii_case("gaank.sno") {
                    10
                } else {
                    11
                });
                shp
            }
            "tank.vxl" | "tankwo.vxl" => {
                let mut vxl = b"Voxel Animation\0".to_vec();
                for value in [0_u32, 1, 1, 28] {
                    vxl.extend_from_slice(&value.to_le_bytes());
                }
                let mut limb = [0; 16];
                limb[..4].copy_from_slice(b"body");
                vxl.extend_from_slice(&limb);
                vxl.extend_from_slice(&[0; 12]);
                for value in [0_i32, 7, 0, 0] {
                    vxl.extend_from_slice(&value.to_le_bytes());
                }
                let color = if name.eq_ignore_ascii_case("tankwo.vxl") {
                    11
                } else {
                    10
                };
                vxl.extend_from_slice(&[0, 2, color, 0, 0, 0, 2, 1, 1, color, 0, 1]);
                for value in [0_u32, 8, 16] {
                    vxl.extend_from_slice(&value.to_le_bytes());
                }
                vxl.extend_from_slice(&1.0_f32.to_le_bytes());
                for value in [
                    1.0_f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0,
                ] {
                    vxl.extend_from_slice(&value.to_le_bytes());
                }
                for value in [-4.0_f32, -4.0, 0.0, 4.0, 4.0, 8.0] {
                    vxl.extend_from_slice(&value.to_le_bytes());
                }
                vxl.extend_from_slice(&[2, 1, 2, 4]);
                vxl
            }
            "tank.hva" | "tankwo.hva" => {
                let mut hva = vec![0; 16];
                hva.extend_from_slice(&1_u32.to_le_bytes());
                hva.extend_from_slice(&1_u32.to_le_bytes());
                let mut limb = [0; 16];
                limb[..4].copy_from_slice(b"body");
                hva.extend_from_slice(&limb);
                for value in [
                    1.0_f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0,
                ] {
                    hva.extend_from_slice(&value.to_le_bytes());
                }
                hva
            }
            _ => return Ok(None),
        };
        Ok(Some(SharedBytes::from(Arc::<[u8]>::from(bytes))))
    }
}

#[test]
fn profile_switch_f5_uses_same_binary_discovery_as_initial_load() {
    let (mut reload, active) = super::tests::sandbox();
    let host = &active.host;
    let text = "[VisualAssets]\nSelectedProfile=Cold\n[AssetProfile:Cold]\nExtension=sno\nSecond=A\n[Visual:Scout]\nKind=SHP\nImage=gtank.shp\nPalette=unit.pal\nImageDiscovery=Both\n";
    let file = |text: String| {
        Some(IniFile {
            name: "visuals.ini".into(),
            text,
        })
    };
    let config = VisualConfig::compile("visuals.ini", text, host.rules(), host.symbols()).unwrap();
    let mut old = SceneVisuals::load(config, &Source, host.map().bounds()).unwrap();
    let frame = host.snapshot();
    let alpha = host.visual_alpha();
    old.update_with_terrain(&frame, &[], &alpha, None, Some(host))
        .unwrap();
    let first = old.sprites.instances[0].frame.clone();
    reload.accepted.visuals = file(text.into());
    let staged = reload
        .prepare(
            ConfigFiles {
                rules: super::tests::rule(
                    "[Locomotor:OverlayWalk]\nMode=GroundTrack\nSpeed=0.5\n[UiPanel:Lab]\n",
                ),
                visuals: file(text.replace("Second=A", "Second=B")),
                ..Default::default()
            },
            CurrentSandbox {
                terrain: None,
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
    assert_ne!(first.rgba(), staged.sprites.instances[0].frame.rgba());
    assert_eq!(first.rgba(), old.sprites.instances[0].frame.rgba());
}

fn visuals(tag: &str) -> String {
    format!(
        "[Visual:Scout]\nKind=VXL\nImage=tank.vxl\nHVA=tank.hva\nPalette=unit.pal\nAlternate.Tag={tag}\n"
    )
}

#[test]
fn replacement_uses_live_tag_and_f5_staging_uses_the_same_selection() {
    let (mut reload, active) = super::tests::sandbox();
    let host = &active.host;
    let config = VisualConfig::compile(
        "visuals.ini",
        &visuals("Scout"),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let mut old = SceneVisuals::load(config, &Source, host.map().bounds()).unwrap();
    let frame = host.snapshot();
    let alpha = host.visual_alpha();
    old.update_with_terrain(&frame, &[], &alpha, None, None)
        .unwrap();
    let normal = old.sprites.instances[0].frame.clone();
    old.update_with_terrain(&frame, &[], &alpha, None, Some(host))
        .unwrap();
    let selected = old.sprites.instances[0].frame.clone();
    assert_ne!(
        normal.rgba(),
        selected.rgba(),
        "live Scout tag selects the alternate"
    );

    let file = |text: String| {
        Some(IniFile {
            name: "visuals.ini".into(),
            text,
        })
    };
    reload.accepted.visuals = file(visuals("Scout"));
    let changed = format!(
        "; reload\n{}",
        visuals("Scout").replace("Palette=unit.pal", "Palette=unit.pal\nAnchor=1,0")
    );
    let next = reload
        .prepare(
            ConfigFiles {
                rules: super::tests::rule(
                    "[Locomotor:OverlayWalk]\nMode=GroundTrack\nSpeed=0.5\n[UiPanel:Lab]\n",
                ),
                visuals: file(changed),
                ..Default::default()
            },
            CurrentSandbox {
                terrain: None,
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
    assert_eq!(
        selected.rgba(),
        next.sprites.instances[0].frame.rgba(),
        "F5 stages the selected alternate using the live tag"
    );
    let failed = reload.prepare(
        ConfigFiles {
            rules: super::tests::rule(
                "[Locomotor:OverlayWalk]\nMode=GroundTrack\nSpeed=0.5\n[UiPanel:Lab]\n",
            ),
            visuals: file(
                visuals("Scout").replace("Palette=unit.pal", "Palette=unit.pal\nAnchor=2,0"),
            ),
            ..Default::default()
        },
        CurrentSandbox {
            terrain: None,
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
        || Ok(MissingAlternate),
        || Ok(Source),
    );
    assert!(failed.is_err());
    assert_eq!(
        selected.rgba(),
        old.sprites.instances[0].frame.rgba(),
        "failed F5 keeps the old alternate"
    );
}
