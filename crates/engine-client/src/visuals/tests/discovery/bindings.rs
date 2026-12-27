// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[cfg(feature = "window")]
pub(super) fn check_materials(config: &VisualConfig, assets: &mut VisualAssets, theater: &str) {
    use crate::visuals::{FragmentImage, FragmentVoxel};
    let mut tires = 0;
    let mut hulls = Vec::new();
    for part in config.animations.fragments.choices.iter().flatten() {
        if let FragmentImage::Voxel {
            voxel: voxel @ FragmentVoxel::Asset(id),
            spin_scale,
            ..
        } = part.image
        {
            let visual = assets
                .resolve_fragment(config, voxel, 3, 8192, Default::default())
                .unwrap();
            assert!(
                visual
                    .frame
                    .rgba()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[3] != 0),
                "{theater} invisible fragment"
            );
            match config.resource_art[id].image.as_str() {
                "tire.vxl" => {
                    assert_eq!(spin_scale, 1.0);
                    tires += 1;
                }
                image => {
                    assert_eq!(spin_scale, if image == "spyp.vxl" { 0.3 } else { 0.2 });
                    hulls.push(image);
                }
            }
        }
    }
    hulls.sort_unstable();
    assert_eq!(hulls, ["pdplane.vxl", "spyp.vxl"]);
    assert_eq!(
        tires, 6,
        "{theater} must load each independent wheel binding"
    );
}

#[test]
fn skirmish_pack_registers_live_art_and_excludes_invisible_markers() {
    let c = skirmish_pack();
    let text = VisualConfig::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/scenarios/skirmish-pack/visuals.ini"
    ))
    .unwrap();
    let cfg = VisualConfig::compile_for_theater(
        "visuals.ini",
        &text,
        &c.rules,
        &c.symbols,
        Some("TEMPERATE"),
    )
    .unwrap();
    let id = |name: &str| c.symbols.template(name).unwrap().0;
    for i in 0..c.rules.entities.len() as u32 {
        assert_ne!(
            cfg.definition(i).is_some(),
            cfg.hidden_body[i as usize],
            "template {i}"
        );
        assert_eq!(
            cfg.definition(i).is_some(),
            ![
                "SupplySeed",
                "SporeSeed",
                "ASWBombLoss",
                "HornetBombLoss",
                "MaverickLoss",
                "Maverick2Loss",
                "ParaDropLoss",
                "AirshipLoss",
                "PlaneLoss",
                "RotorLoss",
                "DiscLoss",
                "NeutralMarker",
                "SectionAnchor",
                "StormOrigin",
                "NukeBurst",
                "NuclearFlash",
                "SurveySnapshot",
                "NukeTargetSiren"
            ]
            .map(id)
            .contains(&i),
            "template {i}"
        );
    }
    for name in ["ATESLA", "TESLA", "MapGAWALL", "MapNAWALL"] {
        assert!(
            cfg.tactical.as_ref().unwrap().names.contains_key(&id(name)),
            "{name}"
        );
    }
    #[cfg(feature = "window")]
    {
        use crate::visuals::AnimationTrigger as Trigger;
        for name in [
            "ORCA",
            "BEAG",
            "GAWALL",
            "NAWALL",
            "MapGAWALL",
            "MapNAWALL",
            "GAPOWR",
            "NAPOWR",
            "CAOILD",
        ] {
            let key = (Trigger::EntityDestroyed, id(name));
            let ids = &cfg.animations.by_key[&key];
            assert_eq!(ids.len(), 1);
            let clips = &cfg.animations.bindings[ids[0]].clips;
            assert_eq!(
                clips.len(),
                if matches!(name, "GAPOWR" | "NAPOWR") {
                    6
                } else {
                    5
                },
                "{name}"
            );
        }
        for name in [
            "MaverickRound",
            "Maverick2Round",
            "MigRound",
            "ASWBombLoss",
            "HornetBombLoss",
            "MaverickLoss",
            "Maverick2Loss",
            "ParaDropLoss",
            "AirshipLoss",
            "PlaneLoss",
            "RotorLoss",
            "DiscLoss",
        ] {
            let key = (Trigger::ProjectileArrived, id(name));
            assert_eq!(cfg.animations.by_key[&key].len(), 1);
        }
        for name in [
            "GIPrimary",
            "GIDeployedPrimary",
            "PillboxPrimary",
            "SentryPrimary",
            "E2Primary",
            "HARVPrimary",
            "TeslaDefenseFire",
        ] {
            let key = (Trigger::WeaponFired, c.symbols.ability(name).unwrap().0);
            assert_eq!(
                cfg.animations.by_key[&key]
                    .iter()
                    .filter(|&&i| cfg.animations.bindings[i].at_aim)
                    .count(),
                1,
                "{name}"
            );
        }
    }
}
