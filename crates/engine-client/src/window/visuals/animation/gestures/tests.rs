// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::visuals::VisualConfig;
use crate::window::visuals::runtime_tests::Practice;
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{HouseSetup, Position};

const ASSETS: &str = r#"
[Visual:Actor]
Kind=SHP
Image=practice.shp
Palette=practice.pal
Sequence=Rig
[Sequence:Rig]
Action.Ready.Start=0
Action.Ready.Stride=0
Action.Cheer.Start=1
Action.Cheer.Frames=4
Action.Cheer.Stride=0
[TacticalFeedback]
Cheer=Salute,12
CheerTicksByRate=2,2,2,3,4,5
"#;

fn session() -> SessionHost {
    let compiled = compile_ini(
        "signals.ini",
        "[UiSlot:Salute]\n[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=0.125\n[Entity:Actor]\nLocomotor=Walk\n",
    )
    .unwrap();
    let template = compiled.symbols.template("Actor").unwrap();
    let map = StaticMap::from_cells(
        (0..9)
            .map(|x| {
                (
                    CellCoord { x, y: 0 },
                    TerrainCell {
                        ramp: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                        land_type: 0,
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    let initial = [(0, 0), (0, 1), (1, 8)].map(|(house, x)| Command::Spawn {
        template,
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((x << 32) + (1_i64 << 31)),
            y: SimFixed::from_bits(1_i64 << 31),
        },
    });
    SessionHost::new(
        map,
        compiled,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        initial.to_vec(),
    )
    .unwrap()
}

fn scene(host: &SessionHost) -> SceneVisuals {
    let cfg = VisualConfig::compile("v", ASSETS, host.rules(), host.symbols()).unwrap();
    let mut scene = SceneVisuals::load(cfg, &Practice, host.map().bounds()).unwrap();
    scene.set_animation_rate(15);
    scene
}

fn assert_pose(scene: &mut SceneVisuals, entity: &Entity, index: u32) {
    let displayed = scene
        .sprites
        .instances
        .iter()
        .find(|s| s.primary && s.entity == entity.handle)
        .unwrap()
        .frame
        .clone();
    let (config, assets) = scene.assets.as_mut().unwrap();
    let expected = assets
        .resolve_frame(config, entity, VisualPose::Frame { index })
        .unwrap()
        .frame;
    assert!(
        std::sync::Arc::ptr_eq(&displayed, &expected),
        "actor {:?} expected image {index}",
        entity.handle
    );
}

#[test]
fn local_broadcast_samples_only_idle_members_once_and_does_not_change_hashes() {
    let mut host = session();
    let mut control = session();
    host.enable_presentation();
    let mut scene = scene(&host);
    let house = HouseId(0);
    let signal = scene.cheer_command(host.sim(), house).unwrap();
    let mover = host.sim().entities().nth(1).unwrap();
    for tick in 0..=12 {
        let commands = match tick {
            0 | 3 => vec![signal.clone(), signal.clone()],
            1 => vec![Command::Move {
                house,
                entities: vec![mover],
                target: CellCoord { x: 6, y: 0 },
                append: false,
            }],
            2 => vec![Command::Stop {
                house,
                entities: vec![mover],
            }],
            _ => vec![],
        };
        host.step(&commands).unwrap();
        control.step(&commands).unwrap();
        assert_eq!(host.sim().state_hash(), control.sim().state_hash());
        assert_eq!(control.sim().ui_signal(house), None);
        if tick == 2 {
            scene.set_animation_rate(60);
        }
        let frame = host.snapshot();
        for pass in 0..2 {
            scene
                .update_with_terrain(&frame, &[], &[], None, Some(&host))
                .unwrap();
            assert_eq!(scene.take_cheer_sound(), tick == 0 && pass == 0);
            assert_eq!(scene.cheer_command(host.sim(), house).is_some(), tick >= 11);
            assert_pose(
                &mut scene,
                &frame.entities[0],
                if tick < 8 { 1 + tick / 2 } else { 0 },
            );
            if tick == 0 || tick >= 4 {
                assert_pose(&mut scene, &frame.entities[1], u32::from(tick == 0));
            }
            assert_pose(&mut scene, &frame.entities[2], 0);
        }
    }
}

#[test]
fn observer_switch_clears_broadcasts_and_other_houses_do_not_trigger_local_audio() {
    let mut host = session();
    host.enable_presentation();
    let mut scene = scene(&host);
    let signal = scene.cheer_command(host.sim(), HouseId(0)).unwrap();
    host.step(&[signal]).unwrap();
    let mut frame = host.snapshot();
    frame.observer = Some(1);
    scene
        .update_with_terrain(&frame, &[], &[], None, Some(&host))
        .unwrap();
    assert!(!scene.take_cheer_sound());
    assert_pose(&mut scene, &frame.entities[0], 1);
    host.step(&[]).unwrap();
    let mut next = host.snapshot();
    next.observer = Some(0);
    scene
        .update_with_terrain(&next, &[], &[], None, Some(&host))
        .unwrap();
    assert_pose(&mut scene, &next.entities[0], 0);
    assert!(!scene.take_cheer_sound());
}

#[test]
fn signals_require_a_declared_slot_and_bounded_timing() {
    let host = session();
    for broken in [
        ASSETS.replace("Salute", "Actor"),
        ASSETS.replace("Salute,12", "Salute,0"),
        ASSETS.replace("Salute,12", "Salute,36001"),
        ASSETS.replace("Cheer=Salute,12", ""),
        ASSETS.replace("2,2,2,3,4,5", "2,2,0,3,4,5"),
    ] {
        assert!(
            VisualConfig::compile("v", &broken, host.rules(), host.symbols()).is_err(),
            "{broken}"
        );
    }
    assert!(
        compile_ini(
            "c",
            "[Condition:Idle]\nOp=Cond_NavigationIdle(OwnerHouse)\n"
        )
        .is_err()
    );
}

#[test]
fn skirmish_pack_posture_and_cheer_use_authored_clips_in_eight_directions() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = engine_schema::RuleSources::read(&root.join("rules.ini")).unwrap();
    let c = engine_schema::compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let text = VisualConfig::read(root.join("visuals.ini")).unwrap();
    let config = VisualConfig::compile("visuals.ini", &text, &c.rules, &c.symbols).unwrap();
    let visual = |name: &str| {
        config
            .definition(c.symbols.template(name).unwrap().0)
            .unwrap()
    };
    let style = config.tactical.as_ref().unwrap().cheer.unwrap();
    assert_eq!(style.interval, 300);
    assert_eq!(style.ticks_by_rate, Some([2, 2, 3, 3, 4, 5]));
    for (name, cheer, down, fire) in [
        ("E1", 364, 260, 212),
        ("E2", 293, 260, 212),
        ("SNIPE", 293, 260, 212),
        ("SHK", 293, 260, 212),
        ("ENGINEER", 245, 212, 164),
        ("SENGINEER", 245, 212, 164),
        ("YENGINEER", 245, 212, 164),
        ("GHOST", 603, 260, 212),
        ("TANY", 603, 260, 212),
        ("GGI", 196, 164, 252),
        ("VIRUS", 196, 164, 252),
        ("INIT", 201, 169, 257),
    ] {
        let def = visual(name);
        assert_eq!(def.prone_tag, c.symbols.tag("Rank_Prone"), "{name}");
        let seq = def.infantry.as_ref().unwrap();
        for (action, start, stride, frames) in [
            (5, down, 2, 2),
            (7, down + 16, 2, 2),
            (8, fire, 6, 6),
            (6, if name == "INIT" { 91 } else { 86 }, 6, 6),
            (32, cheer, 0, 8),
        ] {
            let layout = seq.layout(action).unwrap();
            assert_eq!(
                (layout.start, layout.facing_stride, layout.frames),
                (start, stride, frames),
                "{name} {action}"
            );
            let mut indices = std::array::from_fn::<_, 8, _>(|d| {
                seq.frame(layout, (d as u16) * 8192, 0).unwrap()
            });
            indices.sort_unstable();
            assert_eq!(
                indices,
                std::array::from_fn(|d| start + (d as u32) * stride),
                "{name} {action}"
            );
        }
    }
    // These sheets contain clips, but the art disallows a Down transition.
    for name in ["FLAKT", "BORIS", "SLAV"] {
        let def = visual(name);
        assert!(def.infantry.as_ref().unwrap().layout(5).is_some());
        assert_eq!(def.prone_tag, None);
    }
}
