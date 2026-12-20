// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::{
    Handle, Layer as RenderLayer,
    fx::{Cue, CueKind, Point, Pose},
};

#[test]
fn sandbox_weapon_abilities_bind_targeting_visuals_and_audio() {
    let session = session();
    let host = &session.host;
    let rules = host.rules();
    let symbols = host.symbols();
    let ability = |name| symbols.ability(name).unwrap();
    let gun = rules.abilities[ability("TankShot").0 as usize]
        .search_area
        .unwrap();
    let beam = rules.abilities[ability("BeamShot").0 as usize]
        .search_area
        .unwrap();
    let missile = rules.abilities[ability("MissileShot").0 as usize]
        .search_area
        .unwrap();
    assert_eq!(gun, beam);
    assert_ne!(gun, missile);
    let named_id = |name: &str| symbols.iter().find(|s| s.name == name).unwrap().id;
    assert_eq!(
        rules.search_areas[gun.0 as usize].target_filter.unwrap().0,
        named_id("EnemyTargets")
    );
    assert_eq!(
        rules.search_areas[missile.0 as usize]
            .target_filter
            .unwrap()
            .0,
        named_id("EnemyAircraft")
    );

    let visuals =
        VisualConfig::compile("visuals.ini", &read("visuals.ini"), rules, symbols).unwrap();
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
    let beam_cue = cue("BeamStation", "BeamShot");
    assert!(visuals.is_beam(&beam_cue.kind));
    assert_eq!(visuals.muzzle(&beam_cue.kind).unwrap().x, 80_i64 << 24);
    #[cfg(feature = "window")]
    {
        use crate::visuals::AnimationTrigger;
        let key = (AnimationTrigger::WeaponFired, ability("Retail120mmFire").0);
        assert!(visuals.animations.by_key.contains_key(&key));
        let other = (AnimationTrigger::WeaponFired, ability("TankShot").0);
        assert!(!visuals.animations.by_key.contains_key(&other));
    }
    let retail_cue = cue("HTNK", "Retail120mmFire");
    assert!(!visuals.is_beam(&retail_cue.kind));
    assert_eq!(visuals.muzzle(&retail_cue.kind).unwrap().x, 150_i64 << 24);
    let tank_cue = cue("VisualTank", "TankShot");
    let sounds = audio.triggers(&[tank_cue, beam_cue, retail_cue]);
    assert_eq!(sounds.len(), 1);
    assert!(
        audio
            .sound(sounds[0].sound)
            .unwrap()
            .asset
            .contains("vgriatt")
    );
}
