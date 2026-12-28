// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn palette_fallback_only_applies_to_a_missing_palette_file() {
    struct Broken;
    impl ArchiveSource for Broken {
        fn read(&self, name: &str, limit: usize) -> Result<Option<SharedBytes>, AssetError> {
            if name == "addon.pal" {
                return Ok(Some(Arc::<[u8]>::from([1, 2, 3]).into()));
            }
            Source.read(name, limit)
        }
    }
    let text = CONFIG.replace(
        "Palette=anim.pal",
        "Palette=addon.pal\nPaletteFallback=anim.pal",
    );
    let (config, mut assets, ..) = fixture(&text);
    assert!(assets.animation_frame(&config, 0, 0).is_ok());
    assert!(VisualAssets::load(&config, &Broken, AssetLimits::default()).is_err());
}

#[test]
fn attachment_checks_bank_layout_and_status_binding() {
    let compiled = compile_ini("rules", &format!("{RULES}[Status:Marked]\nDuration=8")).unwrap();
    let text = CONFIG.replace(
        "Trigger=ProjectileArrived\nSubject=Shell",
        "Trigger=Attached\nSubject=Shell,Tank\nWhen.Status=Marked\nFramesPerFacing=1\nIntroTicks=3",
    );
    let parse = |s: &str| VisualConfig::compile("v", s, &compiled.rules, &compiled.symbols);
    let result = parse(&text).unwrap();
    let rows = result.animations.bindings[0].rows.as_ref().unwrap();
    assert_eq!(rows.stage(1, 0, u64::MAX), 0);
    assert_eq!(rows.stage(3, 0, u64::MAX), 1);
    assert_eq!(rows.stage(u64::MAX, u16::MAX, u64::MAX), 1);
    assert_eq!(result.animations.by_key.len(), 2);
    for (a, b) in [
        ("Shell,Tank", "Shell,Shell"),
        ("Shell,Tank", "Shell,Missing"),
        ("When.Status=Marked", "When.Status=Missing"),
        ("FramesPerFacing=1", "FramesPerFacing=0"),
        ("FramesPerFacing=1", "FramesPerFacing=2"),
        ("FramesPerFacing=1", "FramesPerFacing=1\nFacings=3"),
        ("IntroTicks=3", "IntroTicks=601"),
        ("IntroTicks=3", "IntroTicks=3\nSelection=Facing"),
        (
            "Palette=anim.pal",
            "Palette=anim.pal\nPaletteFallback=ANIM.pal",
        ),
    ] {
        assert!(parse(&text.replace(a, b)).is_err(), "{b}");
    }
    assert!(parse(&format!("{CONFIG}\nWhen.Status=Marked")).is_err());
}

#[test]
fn impact_depth_uses_the_clip_value_without_an_extra_legacy_bias() {
    let depth = |z: &str| {
        let (defs, mut assets, bounds, shell, _) = fixture(&CONFIG.replace("Opacity=75", z));
        let cue = Cue {
            frame: 1,
            sequence: 0,
            kind: CueKind::ProjectileArrived {
                contact_land: None,
                projectile: Handle(1),
                template: shell,
                pose: pose(0, 0),
                target: None,
            },
        };
        let frame = RenderFramePacket {
            frame: 1,
            ..Default::default()
        };
        let mut scene = SpriteScene::default();
        let mut pool = Pool::default();
        let observation = pool.begin(&defs, &frame, None);
        pool.update(
            &defs,
            &mut assets,
            &mut scene,
            Input {
                observation,
                cues: &[cue],
                muzzles: &BTreeMap::new(),
                bounds: Some(bounds),
            },
        )
        .unwrap();
        let [item] = scene.instances.as_slice() else {
            panic!("missing impact")
        };
        assert_eq!(item.depth_offset, 0.);
        assert!(!item.pickable);
        item.frame.depth()[0]
    };
    let reference = depth("");
    assert_eq!(depth("ZAdjust=0"), reference);
    assert_eq!(depth("ZAdjust=-7") - reference, 7.);
    assert_eq!(depth("ZAdjust=4") - reference, -4.);
}

#[test]
fn finite_attachments_require_bounded_anchors_and_an_explicit_wildcard_gate() {
    let c = compile_ini("r", &format!("{RULES}[Status:Marked]\nDuration=8")).unwrap();
    let parse = |v: &str| VisualConfig::compile("v", v, &c.rules, &c.symbols);
    let input=CONFIG.replace("Trigger=ProjectileArrived\nSubject=Shell",
        "Trigger=Attached\nSubject=*\nWhen.Status=Marked\nInterval=6\nAnchors=Center,OccupiedPorts\nPortDepthOffset=76");
    let cfg = parse(&input).unwrap();
    assert_eq!(cfg.animations.attached_status.len(), 1);
    let pulse = cfg.animations.bindings[0].pulse.unwrap();
    assert_eq!(
        (pulse.interval, pulse.center, pulse.ports, pulse.port_lift),
        (6, true, true, 76)
    );
    for (before, after) in [
        ("When.Status=Marked", ""),
        ("Subject=*", "Subject=*,Tank"),
        ("Interval=6", "Interval=0"),
        ("Interval=6", "Interval=3601"),
        ("Interval=6", "FramesPerFacing=1\nInterval=6"),
        ("Center,OccupiedPorts", "Center,Center"),
        ("Center,OccupiedPorts", "Center"),
        ("Center,OccupiedPorts", "All"),
        ("PortDepthOffset=76", "PortDepthOffset=-9000"),
    ] {
        assert!(parse(&input.replace(before, after)).is_err(), "{after}");
    }
}

#[test]
fn linked_styles_require_an_actual_mount_relation_and_valid_endpoint_ink() {
    let c = compile_ini("r", &format!("{RULES}[DataLink:Team]\nOnSourceLost=Detach")).unwrap();
    let input = "[Visual:Tank]\nKind=SHP\nImage=anim.shp\nPalette=anim.pal\nLinkedEffect.Gun=Team,Notice\n[BeamVisual:Notice]\nKind=Laser\nSolid=yes\nInnerColor=FF1919\nMarkerSize=4\nTargetDrift=15\nTargetMask=AC1020\nTargetBrightness.Start=0:1,6:2\nTargetBrightness.Loop=0:1,5:2\nEdgeOpacity=39\nEndOpacity=25";
    let parse = |v: &str| VisualConfig::compile("v", v, &c.rules, &c.symbols);
    assert_eq!(
        parse(input)
            .unwrap()
            .linked_styles(c.symbols.template("Tank").unwrap().0)
            .count(),
        1
    );
    for (before, after) in [
        ("Team,Notice", "Missing,Notice"),
        ("Team,Notice", "Team,Missing"),
        ("Team,Notice", "Team,Notice,Bad"),
        ("Effect.Gun", "Effect.Silent"),
        ("Solid=yes", "Solid=no"),
        ("Solid=yes", "Solid=yes\nOuterSpread=101010"),
        ("MarkerSize=4", "MarkerSize=65"),
        ("TargetDrift=15", "TargetDrift=257"),
        ("TargetMask=AC1020", "TargetMask=broken"),
        ("TargetBrightness.Loop=0:1,5:2", ""),
        (
            "TargetBrightness.Start=0:1,6:2",
            "TargetBrightness.Start=0:2,0:1",
        ),
        ("LinkedEffect.Gun=Team,Notice", "FireEffect.Gun=Notice"),
        ("EdgeOpacity=39", "EdgeOpacity=101"),
    ] {
        assert!(parse(&input.replace(before, after)).is_err(), "{after}");
    }
}
