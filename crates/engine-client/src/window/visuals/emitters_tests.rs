// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_render_proto::{AimIntent, Gauge, Layer};
use engine_schema::compile_ini;

fn visual(text: &str) -> VisualConfig {
    let rules = compile_ini(
        "rules.ini",
        "[Entity:Tank]\n[Entity:Target]\n[Tag:Active]\n",
    )
    .unwrap();
    VisualConfig::compile("visuals.ini", text, &rules.rules, &rules.symbols).unwrap()
}

fn unit(handle: u64, x: i64, hp: i64) -> Entity {
    Entity {
        handle: Handle(handle),
        template_id: 0,
        x: x << 32,
        y: 0,
        z: 0,
        layer: Layer::Ground,
        surface_id: 0,
        facing: 0,
        turret_facing: None,
        house: 0,
        blueprint_pending: false,
        health: Some(Gauge {
            current: hp,
            maximum: 100,
        }),
        teleport_seq: None,
    }
}

fn frame(number: u64, entities: Vec<Entity>, aim: Option<AimTarget>) -> RenderFramePacket {
    RenderFramePacket {
        frame: number,
        aim_intents: aim
            .map(|target| {
                vec![AimIntent {
                    source: entities[0].handle,
                    target,
                }]
            })
            .unwrap_or_default()
            .into(),
        entities,
        ..Default::default()
    }
}

fn update(
    emitter: &mut Emitters,
    frame: &RenderFramePacket,
    config: &VisualConfig,
    alpha: &[Option<i64>],
    effects: &mut Vec<Effect>,
    budget: usize,
) -> usize {
    emitter.update(
        Observation {
            cues: &[],
            frame,
            config: Some(config),
            assets: None,
            host: None,
            terrain: None,
            alpha,
        },
        effects,
        budget,
    )
}
#[test]
fn health_period_visibility_and_full_handle_generation_control_births() {
    let config = visual(
        "[Emitter:Tank:Smoke]\nMode=Point\nHealthBelow=50\nPeriod=2\nCount=1\nLifetime=4\nVelocity=0,0,16\n",
    );
    let mut emitter = Emitters::default();
    let mut effects = Vec::new();
    let mut current = frame(1, vec![unit(1, 0, 40)], None);
    assert_eq!(
        update(&mut emitter, &current, &config, &[], &mut effects, 16),
        0
    );
    assert_eq!(effects.len(), 1);
    update(&mut emitter, &current, &config, &[], &mut effects, 16);
    assert_eq!(effects.len(), 1, "same frame cannot emit twice");
    current.frame = 2;
    current.entities[0].x = 1 << 32;
    update(&mut emitter, &current, &config, &[], &mut effects, 16);
    assert_eq!(effects.len(), 1);
    current.frame = 3;
    update(&mut emitter, &current, &config, &[], &mut effects, 16);
    assert_eq!(effects.len(), 2);
    assert!(matches!(effects[1].shape, Shape::Particle { origin, .. } if origin[0] == 1.0));
    current.frame = 4;
    current.entities[0].health.as_mut().unwrap().current = 90;
    update(&mut emitter, &current, &config, &[], &mut effects, 16);
    assert!(emitter.active.is_empty());
    assert_eq!(
        effects.len(),
        2,
        "previous particles survive emitter disable"
    );
    current.frame = 5;
    current.entities[0] = unit((1_u64 << 32) | 1, 3, 40);
    update(
        &mut emitter,
        &current,
        &config,
        &[Some(0)],
        &mut effects,
        16,
    );
    assert_eq!(effects.len(), 2, "invisible source emits nothing");
    current.frame = 6;
    update(&mut emitter, &current, &config, &[], &mut effects, 16);
    assert_eq!(effects.len(), 3);
    assert!(
        emitter
            .active
            .keys()
            .all(|(handle, _)| *handle == Handle((1_u64 << 32) | 1))
    );
    effects.retain(|effect| effect.opacity(7) > 0.0);
    assert_eq!(effects.len(), 1, "children expire by their own birth frame");
}

#[test]
fn aim_line_moves_with_visible_target_and_respects_shared_budget() {
    let config = visual(
        "[Emitter:Tank:Beam]\nMode=Aim\nOffsetFacing=Target\nOffset=128,0,0\nVelocity=0,0,0\nSpeed=128\nAlong=0,1000\nCount=3\nPeriod=1\nLifetime=8\n",
    );
    let mut emitter = Emitters::default();
    let mut effects = Vec::new();
    let mut current = frame(
        1,
        vec![unit(1, 0, 100), unit(2, 4, 100)],
        Some(AimTarget::Entity(Handle(2))),
    );
    assert_eq!(
        update(&mut emitter, &current, &config, &[], &mut effects, 2),
        1
    );
    assert_eq!(effects.len(), 2);
    assert!(
        matches!(effects[0].shape, Shape::Particle { origin, velocity, .. } if origin[0] == 0.5 && velocity[0] == 0.5)
    );
    assert!(matches!(effects[1].shape, Shape::Particle { origin, .. } if origin[0] == 2.25));
    current.frame = 2;
    current.entities[1].x = 8 << 32;
    update(&mut emitter, &current, &config, &[], &mut effects, 16);
    assert!(matches!(effects[4].shape, Shape::Particle { origin, .. } if origin[0] == 8.0));
    current.frame = 3;
    current.entities.truncate(1);
    update(&mut emitter, &current, &config, &[], &mut effects, 16);
    assert_eq!(
        effects.len(),
        5,
        "an unobserved target cannot emit a stream"
    );
    assert!(emitter.active.is_empty());
}

#[test]
fn copied_clocks_do_not_reemit_during_paused_reload() {
    let config = visual("[Emitter:Tank:Smoke]\nMode=Point\nPeriod=3\n");
    let mut effects = Vec::new();
    let mut previous = Emitters::default();
    let mut packet = frame(7, vec![unit(1, 0, 100)], None);
    update(&mut previous, &packet, &config, &[], &mut effects, 16);
    let changed = visual(
        "[Emitter:Tank:Before]\nMode=Point\nTag=Active\n[Emitter:Tank:Smoke]\nMode=Point\nPeriod=3\n",
    );
    let mut reloaded = Emitters::compatible(&previous, Some(&changed));
    update(&mut reloaded, &packet, &changed, &[], &mut effects, 16);
    packet.frame = 8;
    update(&mut reloaded, &packet, &changed, &[], &mut effects, 16);
    assert_eq!(effects.len(), 1);
    packet.frame = 10;
    update(&mut reloaded, &packet, &changed, &[], &mut effects, 16);
    assert_eq!(effects.len(), 2);
}

#[test]
fn alpha_uses_template_not_packet_position() {
    let config = visual("[Emitter:Tank:Smoke]\nMode=Point\nPeriod=1\n");
    let mut other = unit(2, 0, 100);
    other.template_id = 1;
    let packet = frame(1, vec![other, unit(1, 0, 100)], None);
    let mut effects = Vec::new();
    let mut emitters = Emitters::default();
    update(
        &mut emitters,
        &packet,
        &config,
        &[Some(1_i64 << 32), Some(0)],
        &mut effects,
        16,
    );
    assert_eq!(
        effects.len(),
        1,
        "the visible Tank is packet slot 1 but template 0"
    );
}

#[test]
fn authored_visual_alpha_controls_source_and_target() {
    use super::super::{SceneVisuals, runtime_tests::Practice};
    let rules = compile_ini("rules.ini", "[Entity:Tank]\n[Entity:Target]\n").unwrap();
    let config = VisualConfig::compile("visuals.ini", "[Visual:Tank]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nAlpha=50%\n[Visual:Target]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nAlpha=50%\n[Emitter:Tank:Beam]\nMode=Aim\nPeriod=1\n", &rules.rules, &rules.symbols).unwrap();
    let mut target = unit(2, 4, 100);
    target.template_id = 1;
    let packet = frame(
        1,
        vec![unit(1, 0, 100), target],
        Some(AimTarget::Entity(Handle(2))),
    );
    let mut scene = SceneVisuals::load(config, &Practice, None).unwrap();
    scene
        .update_with_terrain(&packet, &[], &[Some(0), Some(0)], None, None)
        .unwrap();
    assert_eq!(
        scene.effects.len(),
        1,
        "authored positive alpha wins for both endpoints"
    );
}

#[test]
fn missing_optional_art_uses_marker_alpha_for_source_and_target() {
    use super::super::{SceneVisuals, runtime_tests::Practice};
    for (missing_source, visual_alpha, expected) in [(true, 0, 0), (false, 0, 0), (true, 50, 1)] {
        let rules = compile_ini("rules.ini", "[Entity:Tank]\n[Entity:Target]\n").unwrap();
        let source_image = if missing_source {
            "missing.shp"
        } else {
            "practice.shp"
        };
        let target_image = if missing_source {
            "practice.shp"
        } else {
            "missing.shp"
        };
        let text = format!(
            "[Visual:Tank]\nKind=SHP\nOptional=yes\nImage={source_image}\nPalette=practice.pal\nAlpha={visual_alpha}%\n[Visual:Target]\nKind=SHP\nOptional=yes\nImage={target_image}\nPalette=practice.pal\nAlpha=50%\n[Emitter:Tank:Beam]\nMode=Aim\nPeriod=1\n"
        );
        let config =
            VisualConfig::compile("visuals.ini", &text, &rules.rules, &rules.symbols).unwrap();
        let marker_alpha = config.marker_alphas();
        let mut scene = SceneVisuals::load(config, &Practice, None).unwrap();
        let mut target = unit(2, 4, 100);
        target.template_id = 1;
        let packet = frame(
            1,
            vec![unit(1, 0, 100), target],
            Some(AimTarget::Entity(Handle(2))),
        );
        scene
            .update_with_terrain(&packet, &[], &marker_alpha, None, None)
            .unwrap();
        assert_eq!(
            scene.effects.len(),
            expected,
            "missing_source={missing_source} visual={visual_alpha}"
        );
    }
}

#[test]
fn turret_offset_uses_the_displayed_turret_yaw() {
    use super::super::{SceneVisuals, runtime_tests::Practice};
    let rules = compile_ini("rules.ini", "[Entity:Tank]\n[Entity:Target]\n").unwrap();
    let tank_id = rules.symbols.template("Tank").unwrap().0;
    let target_id = rules.symbols.template("Target").unwrap().0;
    let text = "[Visual:Tank]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n[Layer:Tank:Turret]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nFacing=Turret\nIdle.Start=1\nIdle.Facings=8\n[Emitter:Tank:Smoke]\nMode=Point\nOffsetFacing=Turret\nOffset=256,0,0\nPeriod=1\n";
    let config = VisualConfig::compile("v", text, &rules.rules, &rules.symbols).unwrap();
    let mut scene = SceneVisuals::load(config, &Practice, None).unwrap();
    let shooter = unit(1, 0, 100);
    let mut target = unit(2, 0, 100);
    target.template_id = target_id;
    target.y = 2_i64 << 32;
    assert_eq!(shooter.template_id, tank_id);
    let mut packet = frame(1, vec![shooter, target], None);
    scene
        .update_with_terrain(&packet, &[], &[], None, None)
        .unwrap();
    packet.frame = 2;
    packet.entities[0].turret_facing = Some(4096);
    packet.aim_intents = vec![AimIntent {
        source: shooter.handle,
        target: AimTarget::Entity(target.handle),
    }]
    .into();
    scene
        .update_with_terrain(&packet, &[], &[], None, None)
        .unwrap();
    assert!(
        matches!(scene.effects.last().unwrap().shape, Shape::Particle { origin, .. }
        if (origin[0] - 0.9238795).abs() < 0.001 && (origin[1] - 0.3826834).abs() < 0.001),
        "the second particle follows the authorized 4096-turn axis despite a conflicting intent"
    );
}

#[test]
fn span_spacing_uses_true_distance_and_helix_keeps_a_perpendicular_radius() {
    let config = visual(
        "[Emitter:Tank:Stream]\nMode=Aim\nSpacing=10\nSpiralRadius=6\nTwist=35\nRadialSpeed=40\nVelocity=0,0,0\nSize=1\n",
    );
    let mut current = frame(
        1,
        vec![unit(1, 0, 100), unit(2, 4, 100)],
        Some(AimTarget::Entity(Handle(2))),
    );
    for vertical in [false, true] {
        if vertical {
            current.entities[1].x = 0;
            current.entities[1].z = 4 << 32;
        }
        let mut output = Vec::new();
        let lost = update(
            &mut Emitters::default(),
            &current,
            &config,
            &[],
            &mut output,
            90,
        );
        assert_eq!((output.len(), lost), (90, 12));
        for (i, v) in output.iter().enumerate() {
            let Shape::Particle {
                origin, velocity, ..
            } = v.shape
            else {
                unreachable!()
            };
            let distance = if vertical { origin[2] } else { origin[0] };
            assert!((distance - 4. * i as f32 / 102.).abs() < 0.0001);
            let normal = if vertical { 0 } else { 2 };
            assert!((origin[normal].hypot(origin[1]) * 256. - 6.).abs() < 0.001);
            assert!((velocity[normal].hypot(velocity[1]) * 256. - 0.4).abs() < 0.001);
        }
    }
}

#[test]
fn native_emitter_config_rejects_invalid_values() {
    let rules = compile_ini("rules.ini", "[Entity:Tank]\n[Tag:Active]\n").unwrap();
    let compile =
        |text: &str| VisualConfig::compile("visuals.ini", text, &rules.rules, &rules.symbols);
    for field in [
        "Mode=Unknown",
        "Mode=Point\nPeriod=0",
        "Mode=Point\nCount=17",
        "Mode=Point\nLifetime=0",
        "Mode=Point\nTag=Missing",
        "Mode=Point\nOffset=1,2",
        "Mode=Aim\nAlong=900,100",
        "Mode=Point\nOffsetFacing=Target",
        "Mode=Point\nSpeed=1",
        "Mode=Point\nAlong=0,1000",
        "Mode=Point\nUnknown=1",
        "Mode=Point\nSpacing=1",
        "Mode=Aim\nSpacing=4\nMinCount=1",
        "Mode=Aim\nSpacing=0",
        "Mode=Aim\nSpacing=10\nTwist=10",
        "Mode=Aim\nSpacing=5\nDirectionScatter=20",
    ] {
        let ini = format!("[Emitter:Tank:Smoke]\n{field}\n");
        assert!(compile(&ini).is_err(), "accepted {field}");
    }
    assert!(compile("[Emitter:Missing:Smoke]\nMode=Point\n").is_err());
    let mut ini = String::new();
    for index in 0..17 {
        ini.push_str(&format!("[Emitter:Tank:Emitter{index}]\nMode=Point\n"));
    }
    assert!(compile(&ini).is_err());
}

#[test]
fn sandbox_emitters_follow_real_health_and_aim_observations() {
    use crate::app::skirmish::yr_sandbox_behavior::{entity, request, sandbox_cell, session};
    use engine_sim::{AbilityTarget, Command, HouseId};
    let mut session = session();
    let host = &mut session.host;
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/yr-sandbox/visuals.ini");
    let config = VisualConfig::compile(
        "visuals.ini",
        &std::fs::read_to_string(path).unwrap(),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let tank_template = host.symbols().template("VisualTank").unwrap().0;
    let beam_template = host.symbols().template("BeamStation").unwrap().0;
    let console = entity(host, "SandboxConsole");
    let tank = entity(host, "VisualTank");
    let beam = entity(host, "BeamStation");
    let target = entity(host, "TargetVehicle");
    host.step(&[
        request(host, console, "ConsoleYellow"),
        Command::Move {
            house: HouseId(0),
            entities: vec![beam],
            target: sandbox_cell(55, 16),
            append: false,
        },
    ])
    .unwrap();
    let mut emitters = Emitters::default();
    let mut effects = Vec::new();
    let mut saw_smoke = false;
    let mut stream_observations = 0;
    let mut observed_aims = 0;
    for tick in 0..200 {
        if tick == 80 {
            host.step(&[Command::ForceAttack {
                house: HouseId(0),
                entities: vec![beam],
                target: AbilityTarget::Entity(target),
            }])
            .unwrap();
        }
        host.step(&[]).unwrap();
        let packet = host.snapshot();
        observed_aims += packet
            .aim_intents
            .iter()
            .filter(|aim| aim.source == Handle(beam.to_wire()))
            .count();
        emitters.update(
            Observation {
                cues: &[],
                frame: &packet,
                config: Some(&config),
                assets: None,
                host: Some(host),
                terrain: None,
                alpha: &[],
            },
            &mut effects,
            4096,
        );
        saw_smoke |= emitters
            .active
            .values()
            .any(|active| active.template == tank_template);
        stream_observations += usize::from(
            emitters
                .active
                .values()
                .any(|active| active.template == beam_template),
        );
        if saw_smoke && stream_observations >= 4 {
            break;
        }
    }
    assert!(
        host.sim().health(tank).unwrap().0 < 150,
        "console should leave the sample below half health"
    );
    assert!(saw_smoke, "damaged VisualTank never emitted smoke");
    assert!(
        stream_observations >= 4,
        "BeamStation did not sustain the stream (aim: {observed_aims}, stream: {stream_observations})"
    );
}

#[test]
fn typed_particles_respect_health_boundaries_variant_identity_and_limit() {
    let text = "[Emitter:Tank:First]\nMode=Point\nHealthAtLeast=25\nHealthAtMost=50\nPeriod=1\nCount=3\nLimit=2\nVariantGroup=One\nColorList=FFFFFF,000000\nColorRate=25\nSize=1\nWind=1,2,0\nScatter=16,16,8\nSpawnLift=10\nSpawnRadius=4\nVelocity=1,1,7\nDrag=10\nGravity=1\nBounces=1\nRestitution=80\n";
    let ini = format!("{text}{}", text.replace(":First", ":Second"));
    let config = visual(&ini);
    for (health, n) in [(51, 0), (50, 2), (25, 2), (24, 0)] {
        let mut emitter = Emitters::default();
        let mut output = Vec::new();
        let mut packet = frame(1, vec![unit(14, 3, health)], None);
        let count = update(&mut emitter, &packet, &config, &[], &mut output, 8);
        assert_eq!(count, usize::from(n != 0));
        assert_eq!(output.len(), n);
        packet.frame += 1;
        assert_eq!(
            update(&mut emitter, &packet, &config, &[], &mut output, 8),
            0
        );
        assert_eq!(output.len(), n);
        for e in &output {
            let Shape::Particle {
                origin,
                motion: Some(ref state),
                ..
            } = e.shape
            else {
                panic!("expected a particle")
            };
            assert_eq!(origin[2], 10. / 256.);
            assert_eq!(state.tint(0), Some([1.; 3]));
            assert_eq!(state.tint(2), Some([0.5; 3]));
            assert_eq!(state.tint(11), Some([0.; 3]));
        }
    }
    let rules = compile_ini("r", "[Entity:Tank]\n").unwrap();
    for (from, to) in [
        ("VariantGroup=One", "VariantGroup=Single"),
        ("Bounces=1", "Bounces=0"),
        ("Restitution=80", "Restitution=101"),
        ("Wind=1", "Wind=-257"),
        ("Drag=10", "Drag=1001"),
        ("Gravity=1", "Gravity=257"),
        ("HealthAtLeast=25", "HealthAtLeast=51"),
        ("Count=3", "Count=3\nMinCount=4"),
        ("ColorList=FFFFFF,000000", "ColorList=FFFFFF"),
        ("ColorRate=25", "ColorRate=0"),
        ("SpawnRadius=4", "SpawnRadius=4097"),
        ("Size=1", "Size=17"),
        ("Limit=2", "Limit=0"),
        ("Mode=Point", "Mode=Point\nOnBeam=Arc"),
    ] {
        assert!(
            VisualConfig::compile(
                "v",
                &ini.replacen(from, to, 1),
                &rules.rules,
                &rules.symbols
            )
            .is_err(),
            "{to}"
        );
    }
}
