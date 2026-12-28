// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::{
    Handle, Layer as RenderLayer,
    fx::{Cue, CueKind, Point, Pose},
};

#[test]
fn skirmish_weapon_abilities_bind_targeting_visuals_and_audio() {
    let session = session();
    let host = &session.host;
    let rules = host.rules();
    let symbols = host.symbols();
    let ability = |name| symbols.ability(name).unwrap();
    let gun = rules.abilities[ability("105mm").0 as usize]
        .search_area
        .unwrap();
    let beam = rules.abilities[ability("PrismShot").0 as usize]
        .search_area
        .unwrap();
    let missile = rules.abilities[ability("HoverMissile").0 as usize]
        .search_area
        .unwrap();
    assert_ne!(gun, beam);
    assert_eq!(
        rules.search_areas[gun.0 as usize].target_filter,
        rules.search_areas[beam.0 as usize].target_filter
    );
    assert_ne!(gun, missile);
    let named_id = |name: &str| symbols.iter().find(|s| s.name == name).unwrap().id;
    assert_eq!(
        rules.search_areas[gun.0 as usize].target_filter.unwrap().0,
        named_id("Filter_GroundCombatants")
    );
    assert_eq!(
        rules.search_areas[missile.0 as usize]
            .target_filter
            .unwrap()
            .0,
        named_id("Filter_IFVTargets")
    );

    let visuals = VisualConfig::compile(
        "visuals.ini",
        &VisualConfig::read(scenario_file("visuals.ini")).unwrap(),
        rules,
        symbols,
    )
    .unwrap();
    let audio = AudioConfig::compile("audio.ini", &read("audio.ini"), symbols).unwrap();
    let pose = Pose {
        position: Point { x: 0, y: 0, z: 0 },
        layer: RenderLayer::Ground,
        surface_id: 0,
    };
    let cue = |entity, name| Cue {
        frame: 1,
        sequence: 0,
        kind: CueKind::WeaponFired {
            burst_index: 0,
            port: None,
            source: Handle(1),
            source_template: symbols.template(entity).unwrap().0,
            ability: ability(name).0,
            source_pose: pose,
            facing: 0,
            target: None,
            aim: pose,
        },
    };
    let beam_cue = cue("ATESLA", "PrismShot");
    #[cfg(feature = "window")]
    assert_eq!(
        visuals.beam(&beam_cue.kind).unwrap().kind,
        crate::visuals::BeamKind::Laser
    );
    assert_eq!(visuals.muzzle(&beam_cue.kind).unwrap().z, 378_i64 << 24);
    #[cfg(feature = "window")]
    {
        use crate::visuals::AnimationTrigger;
        let key = (AnimationTrigger::WeaponFired, ability("120mm").0);
        assert!(visuals.animations.by_key.contains_key(&key));
        let other = (AnimationTrigger::WeaponFired, ability("PrismShot").0);
        assert!(!visuals.animations.by_key.contains_key(&other));
    }
    for name in ["MagneticBeam", "MagneShake"] {
        let shot = cue("TELE", name);
        let lepton = 1_i64 << 24;
        // The hull pivot is independent of the rotating weapon's short local offset.
        assert_eq!(
            visuals.muzzle(&shot.kind),
            Some(Point {
                x: -80 * lepton,
                y: 0,
                z: 135 * lepton
            })
        );
        assert_eq!(
            visuals.muzzle_facing(&shot.kind, Some(16_384)),
            Some(Point {
                x: -100 * lepton,
                y: 20 * lepton,
                z: 135 * lepton
            })
        );
    }
    for (rounds, asset, limit) in [
        (
            ["V3Launcher_Projectile", "V3_PrimaryElite_Projectile"],
            "vv3latt",
            3,
        ),
        (
            ["DredLauncher_Projectile", "DRED_PrimaryElite_Projectile"],
            "vdreatt",
            2,
        ),
        (["CMISL_Projectile", "CMISLElite_Projectile"], "vbooat1a", 2),
    ] {
        for round in rounds {
            let launch = Cue {
                frame: 8,
                sequence: 0,
                kind: CueKind::ProjectileLaunched {
                    projectile: Handle(2),
                    template: symbols.template(round).unwrap().0,
                    source: Handle(1),
                    source_pose: pose,
                    source_facing: 0,
                    target: None,
                    pose,
                    aim: pose.position,
                },
            };
            let triggered = audio.triggers(&[launch]);
            assert_eq!(triggered.len(), 1);
            let sound = audio.sound(triggered[0].sound).unwrap();
            assert!(sound.asset.contains(asset));
            assert_eq!(sound.limit, limit);
        }
    }
    let retail_cue = cue("HTNK", "120mm");
    assert!(!visuals.is_beam(&retail_cue.kind));
    assert_eq!(
        visuals.muzzle(&retail_cue.kind),
        Some(Point {
            x: 170_i64 << 24,
            y: 0,
            z: 100_i64 << 24
        })
    );
    let tank_cue = cue("MTNK", "105mm");
    let sounds = audio.triggers(&[tank_cue, beam_cue, retail_cue]);
    assert_eq!(sounds.len(), 3);
    for (trigger, prefix) in sounds.iter().zip(["vgriatt", "bpriat1", "vrhiatt"]) {
        assert!(audio.sound(trigger.sound).unwrap().asset.contains(prefix));
    }
}
