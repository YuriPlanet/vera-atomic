// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_assets::{AssetError, SharedBytes};

struct Source;
impl ArchiveSource for Source {
    fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
        if name != "good.shp" {
            return Ok(None);
        }
        let mut bytes: Vec<u8> = [0_u16, 1, 1, 1, 0, 0, 1, 1]
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect();
        bytes.extend_from_slice(&[0; 12]);
        bytes.extend_from_slice(&32_u32.to_le_bytes());
        bytes.push(42);
        Ok(Some(SharedBytes::from(Arc::<[u8]>::from(bytes))))
    }
}

#[test]
fn missing_fog_mask_rejects_reload_and_preserves_current_assets() {
    let (mut reload, active) = super::tests::sandbox();
    let host = &active.host;
    let file = |text: &str| {
        Some(IniFile {
            name: "visuals.ini".into(),
            text: text.into(),
        })
    };
    let old_ini = "[FogOfWar]\nShroudImage=good.shp\n";
    let config =
        VisualConfig::compile("visuals.ini", old_ini, host.rules(), host.symbols()).unwrap();
    let old = SceneVisuals::load(config, &Source, host.map().bounds()).unwrap();
    let first = Arc::clone(old.shroud_mask().unwrap());
    reload.accepted.visuals = file(old_ini);
    let frame = host.snapshot();
    let alpha = host.visual_alpha();
    let selected = BTreeSet::new();
    let candidate = reload.prepare(
        ConfigFiles {
            rules: super::tests::rule(
                "[Locomotor:OverlayWalk]\nMode=GroundTrack\nSpeed=0.5\n[UiPanel:Lab]\n",
            ),
            visuals: file("[FogOfWar]\nShroudImage=missing.shp\n"),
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
            selected: &selected,
            viewport: None,
            recording: true,
        },
        || Ok(Source),
        || Ok(Source),
    );
    let error = match candidate {
        Ok(_) => panic!("missing fog mask was accepted"),
        Err(error) => error.to_string(),
    };
    assert!(
        error.contains("visuals.ini:2 [FogOfWar]") && error.contains("missing.shp"),
        "{error}"
    );
    assert!(Arc::ptr_eq(&first, old.shroud_mask().unwrap()));
    let no_change = reload
        .prepare(
            ConfigFiles {
                rules: super::tests::rule(
                    "[Locomotor:OverlayWalk]\nMode=GroundTrack\nSpeed=0.5\n[UiPanel:Lab]\n",
                ),
                visuals: file("; source location changed\n[FogOfWar]\nShroudImage=good.shp\n"),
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
                selected: &selected,
                viewport: None,
                recording: true,
            },
            || Ok(Source),
            || Ok(Source),
        )
        .unwrap();
    assert!(
        no_change.visuals.is_none(),
        "diagnostic-only edits must not rebuild visual assets"
    );
    assert_eq!(reload.accepted.visuals.unwrap().text, old_ini);
}
