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

const FLAK_AIR: [&str; 6] = [
    "Combat_FlakAirShell",
    "Combat_FlakAirShellElite",
    "HYD_Secondary_Projectile",
    "FlakWeaponE_Projectile",
    "FlakGuyAAGun_Projectile",
    "NAFLAK_Primary_Projectile",
];
const MACHINE_GUN: [&str; 2] = ["BlackHawkCannon_Projectile", "BlackHawkCannonE_Projectile"];
const FLAK_GROUND: [&str; 4] = [
    "Combat_FlakGroundShell",
    "FlakGuyGun_Projectile",
    "CRFlakGuyGun_Projectile",
    "HYD_Primary_Projectile",
];

#[test]
fn skirmish_pack_registers_live_art_and_excludes_invisible_markers() {
    use crate::visuals::config::beam::Binding;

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
            !FLAK_AIR
                .into_iter()
                .chain(MACHINE_GUN)
                .chain([
                    "Crate_SupplySeed",
                    "Gas_SporeSeed",
                    "ASWBomb_Wreck",
                    "HornetBomb_Wreck",
                    "Maverick_Wreck",
                    "Maverick2_Wreck",
                    "ParaDrop_Wreck",
                    "Airship_Wreck",
                    "Plane_Wreck",
                    "Rotor_Wreck",
                    "Terrain_NeutralMarker",
                    "Terrain_SectionAnchor",
                    "Superweapon_StormOrigin",
                    "Superweapon_NukeBurst",
                    "Superweapon_NuclearFlash",
                    "Support_SurveySnapshot",
                    "Superweapon_NukeTargetSiren",
                ])
                .any(|name| id(name) == i),
            "template {i}"
        );
    }
    let wreck = cfg.definition(id("Disc_Wreck")).unwrap();
    assert_eq!(wreck.image, "disk.vxl");
    assert!(wreck.pick_through && !wreck.pickable);
    let drain = cfg
        .layers(id("DISK"))
        .iter()
        .find(|l| l.name == "Layer_Drain")
        .unwrap();
    assert_eq!(drain.state.sustain, c.symbols.ability("Ability_LeechSite"));
    assert_eq!(drain.visual.image, "diskray.shp");
    assert!(!drain.pickable);
    for name in FLAK_GROUND {
        let def = cfg.definition(id(name)).unwrap();
        assert_eq!(def.image, "120mm.shp", "{name}");
        assert_eq!(def.anchor, [12, 12], "{name}");
        assert_eq!(def.alpha.unwrap_or(1.0), 1.0, "{name}");
        assert!(!def.pickable && def.pick_through && !def.shadow, "{name}");
        assert!(def.shadow_image.is_none(), "{name}");
    }
    // A team link is live across ranks. Its ability selects the muzzle,
    // not a rank predicate. Two bindings would draw both rays every frame.
    let source = id("BORIS");
    let primary = c.symbols.ability("AKM").unwrap().0;
    let elite = c.symbols.ability("AKME").unwrap().0;
    let mounts = &cfg.definition(source).unwrap().fire_flh;
    assert_eq!(mounts[&primary], mounts[&elite]);
    let team = c
        .symbols
        .iter()
        .find(|s| s.kind == engine_schema::RuleKind::DataLink && s.name == "Link_FlightGroupLink")
        .unwrap();
    let mut links = cfg.beam_bindings[source as usize]
        .keys()
        .filter_map(|(ability, trigger)| {
            matches!(trigger, Binding::Linked(link, _) if link.0 == team.id).then_some(*ability)
        });
    assert_eq!(links.next(), Some(primary));
    assert_eq!(links.next(), None, "duplicate designation for one team");

    for name in ["ATESLA", "TESLA", "GAWALL_OnMap", "NAWALL_OnMap"] {
        assert!(
            cfg.tactical.as_ref().unwrap().names.contains_key(&id(name)),
            "{name}"
        );
    }
    #[cfg(feature = "window")]
    {
        use crate::visuals::AnimationTrigger as Trigger;
        // FlakTProj is visible. FlakProj and QuadShell have no body.
        // All three still play the warhead effect at the recorded impact.
        for (names, image) in [
            (&FLAK_GROUND[..], "htrkpuff.shp"),
            (&FLAK_AIR[..], "smkpuff.shp"),
            (&MACHINE_GUN[..], "piffpiff.shp"),
        ] {
            for &name in names {
                let key = (Trigger::ProjectileArrived, id(name));
                let indices = &cfg.animations.by_key[&key];
                assert_eq!(indices.len(), 1, "{name}");
                let clips = &cfg.animations.bindings[indices[0]].clips;
                assert_eq!(clips.len(), 1, "{name}");
                assert_eq!(cfg.animations.clips[clips[0]].visual.image, image, "{name}");
            }
        }
        for name in [
            "ORCA",
            "BEAG",
            "GAWALL",
            "NAWALL",
            "GAWALL_OnMap",
            "NAWALL_OnMap",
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
            "Maverick_Projectile",
            "Maverick2_Projectile",
            "Mig_Projectile",
            "ASWBomb_Wreck",
            "HornetBomb_Wreck",
            "Maverick_Wreck",
            "Maverick2_Wreck",
            "ParaDrop_Wreck",
            "Airship_Wreck",
            "Plane_Wreck",
            "Rotor_Wreck",
            "Disc_Wreck",
        ] {
            let key = (Trigger::ProjectileArrived, id(name));
            assert_eq!(cfg.animations.by_key[&key].len(), 1);
        }
        for name in [
            "E1_Primary",
            "Para",
            "Vulcan2",
            "Vulcan",
            "M1Carbine",
            "HARV_Primary",
            "Ability_TeslaDefenseFire",
        ] {
            let key = (Trigger::WeaponFired, c.symbols.ability(name).unwrap().0);
            assert_eq!(
                cfg.animations.by_key[&key]
                    .iter()
                    .filter(|&&i| cfg.animations.bindings[i].at_aim())
                    .count(),
                1,
                "{name}"
            );
        }
    }
}
