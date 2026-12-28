// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn subframe_body_turn_uses_cached_sprites_without_rotating_turret() {
    let compiled = compile_ini(
        "practice",
        "[Entity:Scout]\n[Entity:Tank]\nAbilities=Gun\n[Ability:Gun]\n",
    )
    .unwrap();
    let text = INI.replace(
        "[Visual:Tank]",
        "[Visual:Tank]\nBodyTurnPerTick=16384\nIdle.Start=1\nIdle.Facings=8",
    );
    let config =
        VisualConfig::compile("visual", &text, &compiled.rules, &compiled.symbols).unwrap();
    let mut visuals = SceneVisuals::load(config, &Practice, None).unwrap();
    let mut tank = entity(1, compiled.symbols.template("Tank").unwrap().0, 0, 0);
    tank.turret_facing = Some(0);
    update(&mut visuals, 1, &[tank], &[]);
    tank.facing = 16384;
    update(&mut visuals, 2, &[tank], &[]);
    let mut start = visuals.sprites.clone();
    let mut middle = visuals.sprites.clone();
    let mut end = visuals.sprites.clone();
    let mut denied = visuals.sprites.clone();
    visuals.interpolate_facing(&mut start, 0.0).unwrap();
    visuals.interpolate_facing(&mut middle, 0.5).unwrap();
    visuals.interpolate_facing(&mut end, 1.0).unwrap();
    visuals
        .interpolate_facing_with_snaps(
            &mut denied,
            0.0,
            &std::collections::HashSet::from([tank.handle]),
        )
        .unwrap();
    assert!(Arc::ptr_eq(
        &denied.instances[0].frame,
        &end.instances[0].frame
    ));
    let mut nonfinite = visuals.sprites.clone();
    visuals
        .interpolate_facing(&mut nonfinite, f32::NAN)
        .unwrap();
    assert!(Arc::ptr_eq(
        &nonfinite.instances[0].frame,
        &end.instances[0].frame
    ));
    assert!(!Arc::ptr_eq(
        &start.instances[0].frame,
        &middle.instances[0].frame
    ));
    assert!(!Arc::ptr_eq(
        &middle.instances[0].frame,
        &end.instances[0].frame
    ));
    assert!(Arc::ptr_eq(
        &start.instances[1].frame,
        &end.instances[1].frame
    ));
}

#[test]
fn turret_follows_axis_samples_and_only_the_barrel_recoils() {
    let Fixture {
        mut visuals,
        tank,
        scout,
        ..
    } = fixture();
    let mut shooter = entity(1, tank, CELL / 2, CELL / 2);
    let target = entity(7, scout, shooter.x, shooter.y + 2 * CELL);
    let original_aim = entity(8, scout, shooter.x + 2 * CELL, shooter.y);
    update(&mut visuals, 1, &[shooter, target], &[]);
    let hull = image(&visuals, shooter, 0);
    let idle_turret = image(&visuals, shooter, 1);

    shooter.turret_facing = Some(4_096);
    update(
        &mut visuals,
        2,
        &[shooter, target],
        &[fire(2, shooter, Some(target.handle), original_aim)],
    );
    assert!(Arc::ptr_eq(&part(&visuals, shooter, 1).frame, &idle_turret));
    let pivot = part(&visuals, shooter, 0).position;
    assert_eq!(part(&visuals, shooter, 1).position, pivot);
    let length = |[x, y, _]: [f32; 3]| (x - pivot[0]).hypot(y - pivot[1]);
    let kick = length(part(&visuals, shooter, 2).position);
    assert!(kick > 0.18 && kick < 0.19);
    let muzzle = visuals
        .effects()
        .iter()
        .find_map(|effect| match effect.shape {
            Shape::Flare { center, .. } => Some(center),
            _ => None,
        })
        .unwrap();
    assert!(
        muzzle[1] > 0.63 && muzzle[1] < 0.65,
        "FLH follows the bounded turret yaw"
    );

    shooter.turret_facing = Some(8_192);
    update(&mut visuals, 3, &[shooter, target], &[]);
    assert!(!Arc::ptr_eq(
        &part(&visuals, shooter, 1).frame,
        &idle_turret
    ));
    assert!(Arc::ptr_eq(&part(&visuals, shooter, 0).frame, &hull));
    assert!(length(part(&visuals, shooter, 2).position) < kick);
    assert_eq!(shooter.turret_facing, Some(8192));
    shooter.turret_facing = None;

    shooter.x += CELL;
    shooter.teleport_seq = Some(1);
    update(&mut visuals, 4, &[shooter, target], &[]);
    assert!(Arc::ptr_eq(&part(&visuals, shooter, 1).frame, &idle_turret));
    assert_eq!(
        part(&visuals, shooter, 2).position,
        part(&visuals, shooter, 0).position
    );

    // New identity in the same slot has neither the shot nor the old motion sample.
    let stale = fire(4, shooter, Some(target.handle), target);
    shooter.handle = Handle(shooter.handle.0 + (1 << 32));
    update(&mut visuals, 5, &[shooter, target], &[stale]);
    assert!(Arc::ptr_eq(&part(&visuals, shooter, 1).frame, &idle_turret));

    shooter.y += CELL / 8;
    update(&mut visuals, 6, &[shooter, target], &[]);
    shooter.y += CELL / 8;
    update(&mut visuals, 7, &[shooter, target], &[]);
    assert!(!Arc::ptr_eq(
        &part(&visuals, shooter, 1).frame,
        &idle_turret
    ));
}

#[test]
fn committed_target_rotates_turret_before_any_shot_and_interpolates() {
    let Fixture {
        mut visuals,
        tank,
        scout,
        ..
    } = fixture();
    let shooter = entity(1, tank, CELL / 2, CELL / 2);
    let target = entity(7, scout, shooter.x, shooter.y + 2 * CELL);
    update(&mut visuals, 1, &[shooter, target], &[]);
    let idle = image(&visuals, shooter, 1);
    let mut frame = packet(2, &[shooter, target]);
    frame.aim_intents = vec![engine_render_proto::AimIntent {
        source: shooter.handle,
        target: engine_render_proto::AimTarget::Entity(target.handle),
    }]
    .into();
    frame.entities[0].turret_facing = Some(4096);
    visuals.update(&frame, &[], &[]).unwrap();
    let first_turn = visuals
        .body_samples
        .iter()
        .find(|sample| sample.turret && sample.layer == Some(0))
        .unwrap();
    assert_eq!(first_turn.previous, 0);
    assert_eq!(first_turn.entity.turret_facing, Some(4_096));
    // This eight-facing SHP uses 8,192 turn units per sprite frame.
    assert!(Arc::ptr_eq(&image(&visuals, shooter, 1), &idle));

    frame.frame = 3;
    frame.entities[0].turret_facing = Some(8192);
    visuals.update(&frame, &[], &[]).unwrap();
    let second_turn = visuals
        .body_samples
        .iter()
        .find(|sample| sample.turret && sample.layer == Some(0))
        .unwrap();
    assert_eq!(second_turn.previous, 4_096);
    assert_eq!(second_turn.entity.turret_facing, Some(8_192));
    let advanced = image(&visuals, shooter, 1);
    assert!(!Arc::ptr_eq(&advanced, &idle));
    let mut early = visuals.sprites.clone();
    visuals.interpolate_facing(&mut early, 0.0).unwrap();
    let part = early
        .instances
        .iter()
        .filter(|item| item.entity == shooter.handle)
        .nth(1)
        .unwrap();
    assert!(Arc::ptr_eq(&part.frame, &idle));
    let mut late = visuals.sprites.clone();
    visuals.interpolate_facing(&mut late, 1.0).unwrap();
    let part = late
        .instances
        .iter()
        .filter(|item| item.entity == shooter.handle)
        .nth(1)
        .unwrap();
    assert!(Arc::ptr_eq(&part.frame, &advanced));
}

#[test]
fn visual_mount_uses_committed_bearing_then_resumes_the_visible_order() {
    let compiled = compile_ini(
        "practice",
        "[Entity:Scout]\n[Entity:Tank]\nAbilities=Gun\n[Ability:Gun]\n",
    )
    .unwrap();
    let config = VisualConfig::compile("visual", INI, &compiled.rules, &compiled.symbols).unwrap();
    let mut animation = super::super::animation::Animation::default();
    let tank = entity(1, compiled.symbols.template("Tank").unwrap().0, CELL, CELL);
    let mut target = entity(7, 0, 0, CELL);
    let cue = fire(2, tank, Some(target.handle), target);
    // The target moved between commitment and presentation.
    target.x = CELL;
    target.y = 3 * CELL;
    let mut frame = packet(2, &[target, tank]);
    frame.aim_intents = vec![engine_render_proto::AimIntent {
        source: tank.handle,
        target: engine_render_proto::AimTarget::Entity(target.handle),
    }]
    .into();
    animation.capture(&config, &cue, 2, true, None, None);
    for (tick, expected) in [(2, 32_768), (3, 16_384), (4, 0)] {
        frame.frame = tick;
        if tick == 4 {
            frame.entities[0].handle = Handle(target.handle.0 + (1 << 32));
        }
        animation.begin(tick, Some(&config));
        animation.index_targets(&frame, None, None, &[]);
        let observed = animation.sample(&config, tank, tick, None);
        assert_eq!(observed.entity.turret_facing, Some(expected), "tick {tick}");
        animation.finish(tick);
    }
}

#[test]
fn held_beam_has_one_live_link_no_repeated_shot_and_no_hidden_tail() {
    use crate::session::SessionHost;
    use engine_math::SimFixed;
    use engine_schema::{RuleSources, compile_layers};
    use engine_sim::{Command, HouseId, HouseSetup, Position};
    use std::path::Path;

    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let input = RuleSources::read(&dir.join("rules.ini")).unwrap();
    let rules = compile_layers(&input.layers().collect::<Vec<_>>()).unwrap();
    let text = "[Visual:CLEG]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nFireFLH.NeutronRifle=64,0,128\nFireEffect.NeutronRifle=Held\n[BeamVisual:Held]\nKind=Radiation\nColor=80C8FF\nCoreColor=FFFFFF\nTicks=8\nAmplitude=10\nSegments=24\n[Visual:ENGINEER]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Start=1\nIdle.Frames=5\nIdle.Ticks=1\n[Layer:ENGINEER:Activity]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nIdle.Start=7\nIdle.Frames=8\nIdle.Ticks=1\nWhen.HealthAbove=50\nPauseOpacity=0.25\n[StateTint:*:Displacement]\nWhen.Status=State_TimeLock\nPauseAnimations=yes\nPauseOpacity=0.5\nBrightness.Loop=0:1.6,6:1.2,12:1.6\n";
    let config = VisualConfig::compile("visuals.ini", text, &rules.rules, &rules.symbols).unwrap();
    let ground = TerrainCell {
        ramp: 0,
        height: 0,
        blocked: false,
        edges: 15,
        land_type: 0,
    };
    let map = StaticMap::from_cells(
        (0..14)
            .flat_map(|x| (0..14).map(move |y| (CellCoord { x, y }, ground)))
            .collect(),
    )
    .unwrap();
    let mut visuals = SceneVisuals::load(config, &Practice, map.bounds()).unwrap();
    let spawn = |name: &str, x: i64, house| Command::Spawn {
        house: HouseId(house),
        template: rules.symbols.template(name).unwrap(),
        position: Position {
            x: SimFixed::from_bits(CELL * x + CELL / 2),
            y: SimFixed::from_bits(CELL * 5 + CELL / 2),
        },
    };
    let setup = [spawn("CLEG", 4, 0), spawn("ENGINEER", 7, 1)];
    let mut session = SessionHost::new(
        map,
        rules,
        (0..3)
            .map(|side| HouseSetup {
                side,
                alliance: side,
            })
            .collect(),
        Vec::new(),
    )
    .unwrap();
    session.enable_presentation();
    session.step(&setup[..1]).unwrap();
    let step = |scene: &mut SceneVisuals, host: &SessionHost, frame: &RenderFramePacket| {
        assert_eq!(
            scene
                .update_with_terrain(frame, &frame.transient_fx.cues, &[], None, Some(host))
                .unwrap(),
            0
        );
        assert!(
            !scene
                .effects()
                .iter()
                .any(|e| matches!(e.shape, Shape::StyledBeam { .. }))
        );
        scene.frame_beams.len()
    };
    let mut shots = 0;
    let mut frames = 0;
    let mut paused = None;
    let mut previous = session.snapshot_for(HouseId(0), None);
    let shooter = engine_sim::EntityId::from_wire(previous.entities[0].handle.0).unwrap();
    for tick in 0..30 {
        session
            .step(if tick == 0 { &setup[1..] } else { &[] })
            .unwrap();
        let frame = session.snapshot_for(HouseId(0), Some(&previous));
        shots += frame
            .transient_fx
            .cues
            .iter()
            .filter(|cue| matches!(cue.kind, CueKind::WeaponFired { .. }))
            .count();
        let expected = usize::from(
            session
                .sim()
                .sustained_target(Some(HouseId(0)), shooter)
                .is_some(),
        );
        assert_eq!(expected, shots, "tick {tick}");
        assert_eq!(step(&mut visuals, &session, &frame), expected);
        assert_eq!(step(&mut visuals, &session, &frame), expected);
        if expected != 0 {
            let target = frame
                .entities
                .iter()
                .find(|e| e.template_id == session.symbols().template("ENGINEER").unwrap().0)
                .unwrap();
            let parts = visuals
                .sprites
                .instances
                .iter()
                .filter(|p| p.entity == target.handle)
                .map(|p| {
                    assert_eq!(p.opacity, if p.primary { 0.5 } else { 0.25 });
                    p.frame.clone()
                })
                .collect::<Vec<_>>();
            assert_eq!(parts.len(), 2);
            assert_eq!(
                paused.get_or_insert_with(|| parts.clone()),
                &parts,
                "frozen body and activity at {tick}"
            );
            let level = visuals.state_tints.snapshot(target.handle).brightness;
            let factor = 1.6 - ((frames % 12).min(12 - frames % 12) as f32 / 6.) * 0.4;
            assert!(
                (level - factor).abs() < 0.001,
                "tick {tick} level {level}, expected {factor}"
            );
        }
        frames += expected;
        previous = frame;
    }
    assert_eq!(shots, 1);
    assert!(frames >= 10);
    let visible = session.snapshot_for(HouseId(0), None);
    let template = session.symbols().template("ENGINEER").unwrap().0;
    let target = visible
        .entities
        .iter()
        .find(|e| e.template_id == template)
        .unwrap();
    let ray = visuals.frame_beams[0].0;
    assert_eq!(
        ray.to,
        world(Point {
            x: target.x,
            y: target.y,
            z: target.z
        })
    );
    assert_eq!(ray.from[2], 0.5);
    let mut masked = visible.clone();
    masked
        .entities
        .iter_mut()
        .find(|e| e.template_id == template)
        .unwrap()
        .identity = engine_render_proto::Identity::Appearance {
        house: None,
        manual_attack: false,
    };
    assert_eq!(step(&mut visuals, &session, &masked), 0);
    assert_eq!(
        step(
            &mut visuals,
            &session,
            &session.snapshot_for(HouseId(2), None)
        ),
        0
    );
    assert_eq!(step(&mut visuals, &session, &visible), 1);
    session
        .step(&[Command::Despawn {
            entity: engine_sim::EntityId::from_wire(target.handle.0).unwrap(),
        }])
        .unwrap();
    assert_eq!(
        step(
            &mut visuals,
            &session,
            &session.snapshot_for(HouseId(0), None)
        ),
        0
    );
}
