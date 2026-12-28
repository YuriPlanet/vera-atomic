// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Exercise the same cue and visible-pose path as the scene for authored infantry.
use super::{
    animation::Animation,
    infantry,
    runtime_tests::{entity, fire},
};
use crate::{
    app::skirmish::pack::{compiled_pack, scenario_file},
    visuals::{VisualConfig, VisualPose},
};
use engine_render_proto::{Entity, Layer, fx::CueKind};

fn observed_pose(
    animation: &mut Animation,
    config: &VisualConfig,
    actor: Entity,
    frame: u64,
    ability: Option<u32>,
) -> VisualPose {
    animation.begin(frame, Some(config));
    if let Some(id) = ability {
        let mut cue = fire(frame, actor, None, entity(2, actor.template_id, 1 << 32, 0));
        if let CueKind::WeaponFired { ability, .. } = &mut cue.kind {
            *ability = id;
        }
        assert_eq!(animation.capture(config, &cue, frame, true, None, None), 0);
    }
    let sprite = animation.sample(config, actor, frame, None);
    animation.finish(frame);
    sprite.reaction.unwrap_or_else(|| {
        infantry::pose(
            None,
            config.definition(actor.template_id).unwrap(),
            &sprite.entity,
            frame,
            sprite.firing_since,
            sprite.moving_since,
        )
    })
}

#[test]
fn authored_muzzles_use_the_captured_axis_and_actual_burst_side_in_eight_directions() {
    let pack = compiled_pack();
    let config = VisualConfig::compile(
        "visuals.ini",
        &VisualConfig::read(scenario_file("visuals.ini")).unwrap(),
        &pack.rules,
        &pack.symbols,
    )
    .unwrap();
    for (unit, weapon, [forward, left, height], pivot) in [
        ("DESO", "RadBeamWeapon", [100, 25, 135], 0),
        ("DESO", "RadBeamWeaponE", [100, 25, 135], 0),
        ("YTNK", "AGGattling", [140, 30, 150], 0),
        ("YTNK", "AAGattling3", [140, 30, 150], 0),
        ("YAGGUN", "YAGGUN_Primary", [150, 60, 200], 0),
        ("YAGGUN", "AAGattling3E", [150, 60, 200], 0),
        ("SREF", "Comet", [48, 0, 184], 0),
        ("SREF", "SuperComet", [48, 0, 184], 0),
        ("SHAD", "SHAD_Primary", [175, 0, 10], 50),
        ("SHAD", "SHAD_PrimaryElite", [175, 0, 10], 50),
    ] {
        let actor = entity(1, pack.symbols.template(unit).unwrap().0, 0, 0);
        let gun = pack.symbols.ability(weapon).unwrap().0;
        let burst = pack.rules.abilities[gun as usize].burst;
        for index in (0..burst).rev() {
            let mut shot = fire(0, actor, None, actor);
            if let CueKind::WeaponFired {
                ability,
                burst_index,
                ..
            } = &mut shot.kind
            {
                *ability = gun;
                *burst_index = index;
            }
            for i in 0..8 {
                let heading = i * 8192;
                let point = config.muzzle_facing(&shot.kind, Some(heading)).unwrap();
                let (sin, cos) = (f64::from(heading) * std::f64::consts::TAU / 65536.).sin_cos();
                let lateral = f64::from(if index % 2 == 0 { left } else { -left });
                // YRBuildingStyle anchors its muzzle at the corner of the foundation.
                let origin = if unit == "YAGGUN" { -128. } else { 0. };
                let x = origin + f64::from(pivot) + cos * f64::from(forward) + sin * lateral;
                let y = origin + sin * f64::from(forward) - cos * lateral;
                let scale = (1u64 << 24) as f64;
                assert_eq!(
                    [point.x, point.y, point.z],
                    [
                        (x * scale).round() as i64,
                        (y * scale).round() as i64,
                        i64::from(height) << 24
                    ],
                    "{weapon} shot {index}, heading {heading}"
                );
            }
        }
    }
}

#[test]
fn a_secondary_prone_clip_takes_priority_over_the_wet_attack() {
    let pack = compiled_pack();
    let config = VisualConfig::compile(
        "visuals.ini",
        &VisualConfig::read(scenario_file("visuals.ini")).unwrap(),
        &pack.rules,
        &pack.symbols,
    )
    .unwrap();
    let seq = config
        .definition(pack.symbols.template("TANY").unwrap().0)
        .unwrap()
        .infantry
        .as_deref()
        .unwrap();
    assert_eq!(seq.firing_action(false, false, false, true), 22);
    assert_eq!(seq.firing_action(false, false, true, true), 40);
    assert_eq!(seq.firing_action(false, true, true, true), 41);
    assert_eq!(seq.firing_action(false, true, false, true), 22);
    let attack = infantry::Attack {
        airborne: false,
        secondary: true,
        wet: true,
    };
    assert_eq!(
        infantry::reaction(seq, 77, (true, None), 0, None, Some(75), attack),
        Some(VisualPose::Action {
            action: 41,
            elapsed_frames: 2
        })
    );
}

#[test]
fn skirmish_grand_cannon_moves_only_the_barrel_and_recovers_before_next_shot() {
    let compiled = compiled_pack();
    let text = VisualConfig::read(scenario_file("visuals.ini")).unwrap();
    let config =
        VisualConfig::compile("visuals.ini", &text, &compiled.rules, &compiled.symbols).unwrap();
    let template = compiled.symbols.template("GTGCAN").unwrap().0;
    let weapon = compiled.symbols.ability("GrandCannonWeapon").unwrap().0;
    let turret = config
        .layers(template)
        .iter()
        .find(|l| l.visual.image == "gtgcantur.vxl")
        .unwrap();
    let barrel = config
        .layers(template)
        .iter()
        .find(|l| l.visual.image == "gtgcanbarl.vxl")
        .unwrap();
    let mut animation = Animation::default();
    let mut actor = entity(1, template, 0, 0);
    for shot in [20, 120] {
        for age in 0..=48 {
            let now = shot + age;
            actor.turret_facing = Some((age * 2048) as u16);
            animation.begin(now, Some(&config));
            if age == 0 {
                let mut cue = fire(now, actor, None, entity(2, template, 1 << 32, 0));
                if let CueKind::WeaponFired { ability, .. } = &mut cue.kind {
                    *ability = weapon;
                }
                assert_eq!(animation.capture(&config, &cue, now, true, None, None), 0);
            }
            let sample = animation.sample(&config, actor, now, None);
            assert_eq!(sample.layer_anchor(turret, now, [0.; 3]), [0.; 3]);
            let [x, y, z] = sample.layer_anchor(barrel, now, [0.; 3]);
            let distance = match age {
                0..=3 => age as f32 * 8. / 3.,
                4..=6 => 8.,
                7..=46 => (46 - age) as f32 * 8. / 40.,
                _ => 0.,
            };
            let yaw = f32::from(actor.turret_facing.unwrap()) * std::f32::consts::TAU / 65536.;
            assert!(
                (x * 32. + distance * yaw.cos()).abs() < 0.0001
                    && (y * 32. + distance * yaw.sin()).abs() < 0.0001,
                "age {age} moved barrel by {x}/{y}, expected travel {distance}"
            );
            assert_eq!(z, 0.);
            animation.finish(now);
        }
    }
}

#[test]
fn skirmish_flight_and_secondary_follow_the_actual_ability() {
    let compiled = compiled_pack();
    let text = VisualConfig::read(scenario_file("visuals.ini")).unwrap();
    let config =
        VisualConfig::compile("visuals.ini", &text, &compiled.rules, &compiled.symbols).unwrap();
    let mut animation = Animation::default();
    let actor = |name: &str| entity(1, compiled.symbols.template(name).unwrap().0, 0, 0);
    let ability = |name: &str| Some(compiled.symbols.ability(name).unwrap().0);
    let mut rocketeer = actor("JUMPJET");
    rocketeer.layer = Layer::Air;
    let pose = |p: VisualPose| match p {
        VisualPose::Action { action, .. } => action,
        _ => panic!("missing infantry action, got {p:?}"),
    };
    assert_eq!(
        pose(observed_pose(&mut animation, &config, rocketeer, 17, None)),
        23
    );
    rocketeer.x += 1 << 30;
    assert_eq!(
        pose(observed_pose(&mut animation, &config, rocketeer, 18, None)),
        24
    );
    for (frame, name) in [(19, "20mm"), (30, "20mmE")] {
        assert_eq!(
            pose(observed_pose(
                &mut animation,
                &config,
                rocketeer,
                frame,
                ability(name)
            )),
            26
        );
        assert_eq!(
            pose(observed_pose(
                &mut animation,
                &config,
                rocketeer,
                frame + 6,
                None
            )),
            23
        );
    }
    for (frame, name, weapon, expected) in [
        (41, "TANY", "Sapper", 40),
        (51, "TANY", "DoublePistols", 4),
        (61, "BRUTE", "Smash", 40),
        (71, "BRUTE", "Punch", 4),
    ] {
        assert_eq!(
            pose(observed_pose(
                &mut animation,
                &config,
                actor(name),
                frame,
                ability(weapon)
            )),
            expected,
            "{weapon}"
        );
    }
}
