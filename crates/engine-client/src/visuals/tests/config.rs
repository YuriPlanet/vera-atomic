// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{entity, rules};
use crate::visuals::{ParticleStyle, Recoil, VisualConfig};
use engine_render_proto::{
    Handle, Layer,
    fx::{CueKind, Point, Pose},
};

#[test]
fn vehicle_motion_ini_is_opt_in_bounded_and_primary_voxel_only() {
    let c = rules();
    let base = "[Visual:Tank]\nKind=VXL\nImage=tank.vxl\nHVA=tank.hva\nPalette=unit.pal\n";
    let compile = |text: &str| VisualConfig::compile("visuals", text, &c.rules, &c.symbols);
    let template = c.symbols.template("Tank").unwrap().0;
    assert!(
        compile(base)
            .unwrap()
            .definition(template)
            .unwrap()
            .vehicle_motion
            .is_none()
    );
    let surface = compile(&format!("{base}GroundSampleRadius=0.25\n")).unwrap();
    assert_eq!(
        surface
            .definition(template)
            .unwrap()
            .vehicle_motion
            .unwrap()
            .ground_sample_radius,
        1 << 30
    );
    let configured = compile(&format!("{base}HullRockScale=0.5\nHullRockDamping=0\n")).unwrap();
    let motion = configured
        .definition(template)
        .unwrap()
        .vehicle_motion
        .unwrap();
    assert_eq!((motion.rock_scale, motion.rock_damping), (0.5, 0.0));
    assert_eq!(motion.fire_kick, 0);
    for invalid in [
        "GroundSampleRadius=0.51",
        "GroundSampleRadius=NaN",
        "GroundSampleRadius=-1",
        "HullRockScale=-0.1",
        "HullRecoil=2049",
        "HullRecoil=-1",
        "HullRockScale=NaN",
        "HullRockDamping=1.1",
        "TurretReturnRate=32769",
        "TurretReturnDelayFrames=-1",
    ] {
        assert!(compile(&format!("{base}{invalid}\n")).is_err(), "{invalid}");
    }
    assert!(
        compile("[Visual:Tank]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\nHullRockScale=0.5\n")
            .is_err()
    );
    assert!(compile(&format!("{base}[Layer:Tank:Turret]\nKind=VXL\nImage=tank.vxl\nHVA=tank.hva\nPalette=unit.pal\nTurretReturnRate=100\n")).is_err());
}

#[test]
fn scene_lighting_is_strict_atomic_visual_ini() {
    let c = rules();
    let compile = |text| VisualConfig::compile("visuals.ini", text, &c.rules, &c.symbols);
    assert_eq!(
        compile("").unwrap().lighting(),
        crate::lighting::Lighting::default()
    );
    assert_eq!(
        compile("[Lighting]\n").unwrap().lighting(),
        crate::lighting::Lighting::default()
    );
    let config =
        compile("[Lighting]\nAmbient=.5\nRed=.8\nGreen=.7\nBlue=.6\nGround=.1\nLevel=.02\n")
            .unwrap();
    let sample = config.lighting().sample([0.5, 0.5], 2, &[]);
    assert!((sample.intensity - 0.44).abs() < 0.00001);
    assert_eq!(sample.tint, [0.8, 0.7, 0.6]);
    for (text, line) in [
        ("[Lighting]\nAmbient=NaN\n", 2),
        ("[Lighting]\nRed=2.1\n", 2),
        ("[Lighting]\nUnrecognized=1\n", 2),
        ("[Lighting]\nAmbient=1\nAmbient=.5\n", 3),
        ("[Lighting]\nAmbient=1\n[Lighting]\n", 3),
        ("[Lighting]\nambient=.5\n", 2),
    ] {
        let error = compile(text).unwrap_err();
        assert_eq!(error.source, "visuals.ini");
        assert_eq!(error.line, line, "{text}: {error}");
    }
}

#[test]
fn illumination_is_ini_only_and_validates_ranges() {
    let c = rules();
    let ini = "[Illumination:Tank]\nExtraLight=150\nAirLevelScale=0.8\nLightVisibility=512\nLightIntensity=.2\nLightRedTint=.1\nLightGreenTint=0\nLightBlueTint=-.1\n";
    let config = VisualConfig::compile("visual.ini", ini, &c.rules, &c.symbols).unwrap();
    let style = config
        .illumination(c.symbols.template("Tank").unwrap().0)
        .unwrap();
    assert_eq!(style.extra_light, 150);
    assert_eq!(style.visibility, 512.0);
    assert_eq!(style.tint, [0.1, 0.0, -0.1]);
    assert_eq!(style.air_level_scale, 0.8);
    assert!(!style.intensity_only);
    for bad in [
        "LightVisibility=8193",
        "LightIntensity=NaN",
        "ExtraLight=2001",
        "AirborneSteps=yes",
        "AirLevelScale=-0.01",
        "AirLevelScale=2.01",
        "AirLevelScale=NaN",
        "IntensityOnly=maybe",
    ] {
        assert!(
            VisualConfig::compile(
                "visual.ini",
                &format!("[Illumination:Tank]\n{bad}\n"),
                &c.rules,
                &c.symbols
            )
            .is_err()
        );
    }
}

#[test]
fn body_turn_defaults_to_voxel_only_and_shp_can_opt_in() {
    let c = rules();
    let source = "[Visual:Tank]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\nBodyTurnPerTick=2048\n[Visual:Plan]\nKind=VXL\nImage=plan.vxl\nHVA=plan.hva\nPalette=unit.pal\n";
    let config = VisualConfig::compile("visual.ini", source, &c.rules, &c.symbols).unwrap();
    assert_eq!(
        config
            .definition(c.symbols.template("Tank").unwrap().0)
            .unwrap()
            .body_turn_per_tick,
        2048
    );
    assert_eq!(
        config
            .definition(c.symbols.template("Plan").unwrap().0)
            .unwrap()
            .body_turn_per_tick,
        4096
    );
    let default_shp = source.replace("BodyTurnPerTick=2048\n", "");
    let config = VisualConfig::compile("visual.ini", &default_shp, &c.rules, &c.symbols).unwrap();
    assert_eq!(
        config
            .definition(c.symbols.template("Tank").unwrap().0)
            .unwrap()
            .body_turn_per_tick,
        0
    );
    for invalid in ["32769", "-1", "bad"] {
        let source = source.replace(
            "BodyTurnPerTick=2048",
            &format!("BodyTurnPerTick={invalid}"),
        );
        assert!(VisualConfig::compile("visual.ini", &source, &c.rules, &c.symbols).is_err());
    }
}

#[test]
fn no_shadow_on_primary_disables_attached_layers() {
    let c = rules();
    let source = "[Visual:Tank]\nKind=VXL\nImage=tank.vxl\nHVA=tank.hva\nPalette=unit.pal\nShadow=yes\nNoShadow=yes\n[Layer:Tank:Turret]\nKind=VXL\nImage=tur.vxl\nHVA=tur.hva\nPalette=unit.pal\nShadow=yes\nNoShadow=no\n";
    let config = VisualConfig::compile("visual.ini", source, &c.rules, &c.symbols).unwrap();
    let tank = c.symbols.template("Tank").unwrap().0;
    assert!(!config.definition(tank).unwrap().shadow);
    assert!(!config.layers(tank)[0].visual.shadow);
}

#[test]
fn meter_color_is_resolved_from_visual_configuration() {
    let rules = engine_schema::compile_ini("rules.ini", "[UiSlot:Bar]\n").unwrap();
    let fingerprint = rules.rules.fingerprint();
    let config = VisualConfig::compile(
        "visuals.ini",
        "[Meter:Bar]\nColor=Blue\n",
        &rules.rules,
        &rules.symbols,
    )
    .unwrap();
    assert_eq!(config.meter_colors(), vec![[0.2, 0.55, 1.0]]);
    assert_eq!(rules.rules.fingerprint(), fingerprint);
    for bad in [
        "[Meter:Bar]\nColor=Purple\n",
        "[Meter:Missing]\nColor=Blue\n",
    ] {
        assert!(VisualConfig::compile("visuals.ini", bad, &rules.rules, &rules.symbols).is_err());
    }
}

#[test]
fn binds_names_without_changing_rules_and_preserves_alpha_priority() {
    let c = rules();
    let hash = c.rules.fingerprint();
    let ini = "[Visual:Tank]\nKind=SHP\nImage=tank.shp\nPalette=unit.pal\nAnchor=20,30\nAlpha=25%\nIdle.Facings=8\nIdle.Stride=2\nIdle.Frames=2\nFire.Start=16\nFireFLH.Gun=256,-128,64\n[Visual:Plan]\nKind=VXL\nImage=plan.vxl\nHVA=plan.hva\nPalette=unit.pal\n";
    let config = VisualConfig::compile("visual.ini", ini, &c.rules, &c.symbols).unwrap();
    let tank = c.symbols.template("Tank").unwrap().0;
    let plan = c.symbols.template("Plan").unwrap().0;
    assert_eq!(config.alpha(&entity(tank, false)), 0.25);
    assert_eq!(config.marker_alphas()[tank as usize], Some(1_i64 << 30));
    assert_eq!(config.alpha(&entity(plan, true)), 0.5);
    assert_eq!(config.alpha(&entity(plan, false)), 1.0);
    assert_eq!(
        config.definition(tank).unwrap().idle.frame(16384, 1),
        Some(5)
    );
    assert_eq!(config.definition(tank).unwrap().fire.unwrap().start, 16);
    assert_eq!(c.rules.fingerprint(), hash);
    let no_override = VisualConfig::compile(
        "v",
        "[Visual:Tank]\nKind=SHP\nImage=x.shp\nPalette=x.pal\n",
        &c.rules,
        &c.symbols,
    )
    .unwrap();
    assert_eq!(no_override.alpha(&entity(tank, false)), 1.0);
}

#[test]
fn shot_flh_uses_committed_pose_facing_and_ability() {
    let c = rules();
    let config = VisualConfig::compile(
        "v",
        "[Visual:Tank]\nKind=SHP\nImage=x.shp\nPalette=x.pal\nFireFLH.Gun=256,-128,64\nFireBeam.Gun=yes\n",
        &c.rules,
        &c.symbols,
    )
    .unwrap();
    let template = c.symbols.template("Tank").unwrap().0;
    let ability = c.rules.templates()[template as usize].abilities[0].0;
    let cue = |facing| CueKind::WeaponFired {
        burst_index: 0,
        port: None,
        source: Handle(4),
        source_template: template,
        ability,
        source_pose: Pose {
            position: Point {
                x: 3_i64 << 32,
                y: 4_i64 << 32,
                z: 5_i64 << 32,
            },
            layer: Layer::Ground,
            surface_id: 0,
        },
        facing,
        target: None,
        aim: Pose {
            position: Point { x: 0, y: 0, z: 0 },
            layer: Layer::Ground,
            surface_id: 0,
        },
    };
    assert!(config.is_beam(&cue(0)));
    assert_eq!(
        config.muzzle(&cue(0)),
        Some(Point {
            x: 4_i64 << 32,
            y: (4_i64 << 32) + (1_i64 << 31),
            z: (5_i64 << 32) + (1_i64 << 30)
        })
    );
    assert_eq!(
        config.muzzle(&cue(16384)),
        Some(Point {
            x: (3_i64 << 32) - (1_i64 << 31),
            y: 5_i64 << 32,
            z: (5_i64 << 32) + (1_i64 << 30)
        })
    );
    assert_eq!(
        config.muzzle_facing(&cue(0), Some(16384)),
        config.muzzle(&cue(16384))
    );
    assert_eq!(
        config.muzzle(&cue(32768)),
        Some(Point {
            x: 2_i64 << 32,
            y: (4_i64 << 32) - (1_i64 << 31),
            z: (5_i64 << 32) + (1_i64 << 30)
        })
    );
    assert_eq!(
        config.muzzle(&cue(49152)),
        Some(Point {
            x: (3_i64 << 32) + (1_i64 << 31),
            y: 3_i64 << 32,
            z: (5_i64 << 32) + (1_i64 << 30)
        })
    );
}

#[test]
fn ability_bindings_select_independent_muzzles_and_beams() {
    let c = engine_schema::compile_ini("rules.ini", "[Entity:Tank]\nAbilities=GunA,GunB\n[Entity:Other]\nAbilities=Elsewhere\n[Ability:GunA]\n[Ability:GunB]\n[Ability:Elsewhere]\n").unwrap();
    let ini = "[Visual:Tank]\nKind=SHP\nImage=x.shp\nPalette=x.pal\nFireFLH.GunA=256,0,0\nFireFLH.GunB=512,0,0\nFireBeam.GunB=yes\n";
    let config = VisualConfig::compile("visual.ini", ini, &c.rules, &c.symbols).unwrap();
    let pose = Pose {
        position: Point { x: 0, y: 0, z: 0 },
        layer: Layer::Ground,
        surface_id: 0,
    };
    let cue = |ability| CueKind::WeaponFired {
        burst_index: 0,
        port: None,
        source: Handle(1),
        source_template: c.symbols.template("Tank").unwrap().0,
        ability,
        source_pose: pose,
        facing: 0,
        target: None,
        aim: pose,
    };
    let a = cue(c.symbols.ability("GunA").unwrap().0);
    let b = cue(c.symbols.ability("GunB").unwrap().0);
    assert_eq!(config.muzzle(&a).unwrap().x, 1_i64 << 32);
    assert_eq!(config.muzzle(&b).unwrap().x, 2_i64 << 32);
    assert!(!config.is_beam(&a));
    assert!(config.is_beam(&b));
    for key in [
        "FireFLH.Elsewhere=1,2,3",
        "FireBeam.Elsewhere=yes",
        "FireFLH.Missing=1,2,3",
    ] {
        assert!(
            VisualConfig::compile(
                "bad.ini",
                &format!("[Visual:Tank]\nKind=SHP\nImage=x\nPalette=y\n{key}\n"),
                &c.rules,
                &c.symbols
            )
            .is_err(),
            "{key}"
        );
    }
}

#[test]
fn malformed_definitions_are_not_silently_accepted() {
    let c = rules();
    for text in [
        "[Visual:Missing]\nKind=SHP\nImage=x\nPalette=y\n",
        "[Visual:Tank]\nKind=SHP\nImage=x\nPalette=y\nAlpha=NaN\n",
        "[Visual:Tank]\nKind=SHP\nImage=x\nPalette=y\nIdle.Facings=0\n",
        "[Visual:Tank]\nKind=SHP\nImage=x\nPalette=y\nDepthMode=Unknown\n",
        "[Visual:Tank]\nKind=SHP\nImage=x\nPalette=y\nDepthBias=8193\n",
        "[Visual:Tank]\nKind=SHP\nImage=x\nPalette=y\nDepthBias=nan\n",
        "[Visual:Tank]\nKind=VXL\nImage=x\nHVA=x\nPalette=y\nDepthMode=Ground\n",
        "[Visual:Tank]\nKind=SHP\nImage=x\nPalette=y\nFireFLH.Nope=1,2,3\n",
        "[House:32]\nColors=000000\n",
        "[Visual:Tank]\nKind=SHP\nKind=VXL\nImage=x\nPalette=y\n",
    ] {
        assert!(
            VisualConfig::compile("v", text, &c.rules, &c.symbols).is_err(),
            "{text}"
        );
    }
}

#[test]
fn configured_transients_select_only_their_declared_template_and_cue() {
    let compiled = rules();
    let text = "[Visual:Tank]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\n\
Particle.Trigger=DamageApplied\nParticle.Count=7\nParticle.Ticks=9\nParticle.Speed=18\nParticle.Color=ffba70\n\
Smudge.Trigger=EntityDestroyed\nSmudge.Radius=80\nSmudge.Ticks=90\n\
[Layer:Tank:Barrel]\nKind=SHP\nImage=unit.shp\nPalette=unit.pal\nRecoil.Distance=20\nRecoil.Ticks=6\n";
    let compile =
        |text: &str| VisualConfig::compile("effects.ini", text, &compiled.rules, &compiled.symbols);
    let config = compile(text).unwrap();
    let template = compiled.symbols.template("Tank").unwrap().0;
    let entity = Handle(99);
    let impact = CueKind::DamageApplied {
        hit: engine_render_proto::fx::Hit {
            alerts_owner: true,
            alerts_ally: false,
            warhead: None,
            previous: 10,
            current: 9,
            maximum: 10,
        },
        template,
        entity,
        pose: None,
    };
    let death = CueKind::EntityDestroyed {
        contact_source: None,
        ability: None,
        template,
        entity,
        pose: None,
        warhead: None,
    };
    let unrelated = CueKind::DamageApplied {
        hit: engine_render_proto::fx::Hit {
            alerts_owner: true,
            alerts_ally: false,
            warhead: None,
            previous: 10,
            current: 9,
            maximum: 10,
        },
        template: u32::MAX,
        entity,
        pose: None,
    };
    assert_eq!(
        config.particles(&impact),
        Some(ParticleStyle {
            count: 7,
            ticks: 9,
            speed_leptons: 18,
            color: [255, 186, 112],
        })
    );
    assert_eq!(config.smudge(&death).unwrap().radius_leptons, 80);
    assert_eq!(config.smudge(&impact), None);
    assert_eq!(config.particles(&death), None);
    assert_eq!(config.particles(&unrelated), None);
    assert_eq!(
        config.layers(template)[0].recoil,
        Some(Recoil {
            distance_leptons: 20,
            compress_ticks: 0,
            hold_ticks: 0,
            ticks: 6
        })
    );
    for (old, replacement) in [
        ("Particle.Count=7", "Particle.Count=17"),
        ("Particle.Color=ffba70", "Particle.Color=red"),
        ("Particle.Trigger=DamageApplied", "Particle.Trigger=OnFire"),
        ("Smudge.Radius=80", "Smudge.Radius=0"),
        ("Smudge.Radius=80", "Smudge.Radius=126"),
        ("Recoil.Ticks=6", "Recoil.Ticks=0"),
        ("Recoil.Ticks=6", "Recoil.CompressTicks=257"),
        ("Recoil.Ticks=6", "Recoil.HoldTicks=-1"),
    ] {
        let bad = text.replace(old, replacement);
        let error = compile(&bad).unwrap_err();
        assert_eq!(
            bad.lines().nth(error.line - 1),
            Some(replacement),
            "{error}"
        );
    }
}

#[test]
fn primary_pick_policy_is_data_driven_and_defaults_to_selection() {
    let compiled = rules();
    let source = "[Visual:Tank]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nPickable=no\nPickThrough=yes\n";
    let config =
        VisualConfig::compile("visual.ini", source, &compiled.rules, &compiled.symbols).unwrap();
    let def = config
        .definition(compiled.symbols.template("Tank").unwrap().0)
        .unwrap();
    assert!(!def.pickable);
    assert!(def.pick_through);
    let default = VisualConfig::compile(
        "visual.ini",
        &source.replace("Pickable=no\nPickThrough=yes\n", ""),
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    let def = default
        .definition(compiled.symbols.template("Tank").unwrap().0)
        .unwrap();
    assert!(def.pickable);
    assert!(!def.pick_through);
    assert!(
        VisualConfig::compile(
            "visual.ini",
            &source.replace("PickThrough=yes", "PickThrough=unknown"),
            &compiled.rules,
            &compiled.symbols
        )
        .is_err()
    );
}

#[test]
fn ini_depth_write_follows_mobility_and_flat_voxel_family() {
    let compiled = engine_schema::compile_ini(
        "rules.ini",
        "[Locomotor:Drive]\nMode=Ground\nSpeedPerTick=0.015625\n[Entity:Move]\nLocomotor=Drive\n[Entity:Tree]\n",
    )
    .unwrap();
    let ini = "[Visual:Move]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nDepthMode=Flat\nDepthBias=7\nSlopeDepthBias=2\nCliffDepthBias=3\nCliffDepthHeight=5\n[Layer:Move:Turret]\nKind=VXL\nImage=turret.vxl\nHVA=turret.hva\nPalette=unit.pal\n[Visual:Tree]\nKind=SHP\nImage=tree.shp\nPalette=unit.pal\n";
    let compile =
        |text: &str| VisualConfig::compile("visuals.ini", text, &compiled.rules, &compiled.symbols);
    let config = compile(ini).unwrap();
    let moving = compiled.symbols.template("Move").unwrap().0;
    let tree = compiled.symbols.template("Tree").unwrap().0;
    let def = config.definition(moving).unwrap();
    assert!(!def.writes_depth);
    assert_eq!(
        (
            def.slope_depth_bias,
            def.cliff_depth_bias,
            def.cliff_depth_height
        ),
        (2, 3, 5)
    );
    assert_eq!(def.depth_bias, 7);
    let part = &config.layers(moving)[0].visual;
    assert_eq!(part.depth_mode, super::super::config::ShpDepthMode::Flat);
    assert!(!part.writes_depth);
    assert!(config.definition(tree).unwrap().writes_depth);
    assert!(compile(&ini.replace("DepthMode=Flat", "DepthMode=Flat\nDepthWrite=yes")).is_err());
    assert!(compile(&ini.replace("CliffDepthHeight=5", "CliffDepthHeight=0")).is_err());
    for (token, band) in [
        ("Underground", crate::sprite::DisplayBand::Underground),
        ("Surface", crate::sprite::DisplayBand::Surface),
        ("Ground", crate::sprite::DisplayBand::Ground),
        ("Air", crate::sprite::DisplayBand::Air),
        ("Top", crate::sprite::DisplayBand::Top),
    ] {
        let conf =
            compile(&ini.replace("DepthBias=7", &format!("DepthBias=7\nDisplayLayer={token}")))
                .unwrap();
        assert_eq!(conf.definition(moving).unwrap().display_layer, Some(band));
        assert_eq!(conf.layers(moving)[0].visual.display_layer, Some(band));
    }
    for invalid in [
        "DisplayLayer=Space",
        "DisplayLayer=Underground\nDepthWrite=yes",
        "DisplayLayer=Ground\nAirBands=0,1",
        "DisplayLayer=Surface\nDepthWrite=yes",
    ] {
        assert!(compile(&ini.replace("DepthBias=7", &format!("DepthBias=7\n{invalid}"))).is_err());
    }
    assert!(
        compile(&ini.replace("Image=turret.vxl", "Image=turret.vxl\nDisplayLayer=Top")).is_err()
    );
    assert!(compile(&format!("{ini}DisplayLayer=Surface\n")).is_err());
    let with_bands =
        |v: &str| compile(&ini.replace("DepthBias=7", &format!("DepthBias=7\nAirBands={v}")));
    assert_eq!(
        with_bands("208,500")
            .unwrap()
            .definition(moving)
            .unwrap()
            .air_bands,
        Some([208, 500])
    );
    assert!(with_bands("0,0").is_ok());
    for text in ["-1,3", "4,3", "500", "208,65536", "0,1,2"] {
        assert!(with_bands(text).is_err(), "{text}");
    }
    assert!(compile(&format!("{ini}AirBands=1,2\n")).is_err());
    assert!(compile(&ini.replace("Image=turret.vxl", "Image=turret.vxl\nAirBands=1,2")).is_err());
}

#[test]
fn pending_blueprint_defaults_to_show_and_validates_primary_only() {
    let compiled = engine_schema::compile_ini("rules.ini", "[Entity:Building]\n").unwrap();
    let template = compiled.symbols.template("Building").unwrap().0;
    let base = "[Visual:Building]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n";
    let compile =
        |text: &str| VisualConfig::compile("visuals.ini", text, &compiled.rules, &compiled.symbols);
    let default_cfg = compile(base).unwrap();
    assert!(!default_cfg.hides_pending_blueprint(template));

    let show_cfg = compile(&format!("{base}PendingBlueprint=Show\n")).unwrap();
    assert!(!show_cfg.hides_pending_blueprint(template));

    let hide_cfg = compile(&format!("{base}PendingBlueprint=Hide\n")).unwrap();
    assert!(hide_cfg.hides_pending_blueprint(template));

    assert!(compile(&format!("{base}PendingBlueprint=Auto\n")).is_err());
    assert!(
        compile(&format!(
            "{base}[Layer:Building:Bib]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nPendingBlueprint=Hide\n"
        ))
        .is_err()
    );
}

#[test]
fn global_lighting_restores_each_lower_priority_and_counts_overlaps() {
    use engine_sim::{Command, ScopeTarget, Sim};
    let rules = ["Dim", "Rain", "Pulse"]
        .map(|name| format!("[Counter:{name}]\nScope=Global\nMin=0\nMax=2\nInitial=0\n"))
        .concat();
    let c = engine_schema::compile_ini("scene.ini", &rules).unwrap();
    let visuals = |text| VisualConfig::compile("visuals.ini", text, &c.rules, &c.symbols);
    let cfg=visuals("[Lighting:4]\nWhen.GlobalCounter=Rain\nAmbient=.5\n[Lighting:7]\nWhen.GlobalCounter=Pulse\nAmbient=2\n[Lighting:1]\nWhen.GlobalCounter=Dim\nAmbient=.25\n").unwrap();
    assert!(visuals("[Lighting:7]\nWhen.GlobalCounter=Unknown\n").is_err());
    assert!(
        visuals("[Lighting:4]\nWhen.GlobalCounter=Rain\n[Lighting:04]\nWhen.GlobalCounter=Pulse\n")
            .is_err()
    );
    let mut sim = Sim::try_new(c.rules, 1).unwrap();
    for (name, delta, expected) in [
        ("Dim", 1, Some(0.25)),
        ("Rain", 1, Some(0.5)),
        ("Pulse", 1, Some(2.)),
        ("Pulse", 1, Some(2.)),
        ("Pulse", -1, Some(2.)),
        ("Pulse", -1, Some(0.5)),
        ("Rain", -1, Some(0.25)),
        ("Dim", -1, None),
    ] {
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::Global,
            counter: c.symbols.counter(name).unwrap(),
            delta,
        }])
        .unwrap();
        assert_eq!(cfg.scene_override(&sim).map(|p| p.ambient), expected);
    }
}

#[test]
fn global_lighting_ramp_blends_over_base_and_restores() {
    use crate::lighting::Lighting;
    use engine_sim::{Command, ScopeTarget, Sim};
    let counter = "[Counter:Phase]\nScope=Global\nMin=0\nMax=45\nInitial=0\n";
    let c = engine_schema::compile_ini("scene.ini", counter).unwrap();
    let compile = |text: &str| VisualConfig::compile("visuals.ini", text, &c.rules, &c.symbols);
    for bad in [
        "[Lighting:1]\nWhen.GlobalTag=Phase\nWhen.Ramp=30,15\n",
        "[Lighting:1]\nWhen.GlobalCounter=Phase\nWhen.Ramp=0,15\n",
        "[Lighting:1]\nWhen.GlobalCounter=Phase\nWhen.Ramp=30\n",
        "[Lighting:1]\nWhen.GlobalCounter=Phase\nWhen.Ramp=200,60\n",
    ] {
        assert!(compile(bad).is_err(), "{bad}");
    }
    let cfg = compile(
        "[Lighting:1]\nWhen.GlobalCounter=Phase\nWhen.Ramp=30,15\nAmbient=2\nRed=1.75\nGreen=1.5\nBlue=1.25\nGround=.1\nLevel=.1\n",
    )
    .unwrap();
    let mut sim = Sim::try_new(c.rules, 1).unwrap();
    let base = Lighting {
        ambient: 0.8,
        rgb: [0.9, 0.85, 0.7],
        ground: 0.02,
        level: 0.01,
    };
    let step = |sim: &mut Sim, delta| {
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::Global,
            counter: c.symbols.counter("Phase").unwrap(),
            delta,
        }])
        .unwrap();
    };
    step(&mut sim, 1);
    let ramp = cfg.scene_override_over(&sim, base).unwrap();
    let alpha = 1.0 / 30.0;
    assert!((ramp.ambient - (0.8 + 1.2 * alpha)).abs() < 1e-6);
    assert!((ramp.rgb[0] - (0.9 + 0.85 * alpha)).abs() < 1e-6);
    assert!((ramp.rgb[2] - (0.7 + 0.55 * alpha)).abs() < 1e-6);
    assert!((ramp.ground - (0.02 + 0.08 * alpha)).abs() < 1e-6);
    step(&mut sim, 29);
    assert_eq!(
        cfg.scene_override_over(&sim, base),
        Some(Lighting {
            ambient: 2.,
            rgb: [1.75, 1.5, 1.25],
            ground: 0.1,
            level: 0.1,
        })
    );
    step(&mut sim, 10);
    let fade = cfg.scene_override_over(&sim, base).unwrap();
    assert!((fade.ambient - (0.8 + 1.2 * (5.0 / 15.0))).abs() < 1e-6);
    step(&mut sim, 5);
    assert_eq!(cfg.scene_override_over(&sim, base), None);
}
