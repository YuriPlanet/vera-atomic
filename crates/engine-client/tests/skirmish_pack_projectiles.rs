// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_client::visuals::VisualConfig;
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Compilation, RuleSources, compile_layers};
use engine_sim::{Command, HouseId, HouseSetup, Position, PresentationEvent, Sim};
use std::{path::PathBuf, sync::Arc};

const LEPTON: i64 = 1 << 24;

fn pack(name: &str) -> (PathBuf, Compilation) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("scenarios")
        .join(name);
    let sources = RuleSources::read(&root.join("rules.ini")).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    (root, compiled)
}

#[test]
fn retail_projectile_presets_use_their_muzzles_and_stock_shadow_policy() {
    for (name, rows) in [
        (
            "skirmish-pack",
            &[
                ("GrizzlyShell", [150, 0, 100], true, true),
                ("RhinoShell", [150, 0, 100], true, true),
                ("IFVMissile", [64, 48, 180], false, false),
                ("FlakGroundShell", [65, 0, 220], true, false),
                ("FlakAirShell", [65, 0, 220], false, false),
            ][..],
        ),
        (
            "yr-sandbox",
            &[("Retail120mmShell", [150, 0, 100], true, true)][..],
        ),
    ] {
        let (root, compiled) = pack(name);
        let ini = std::fs::read_to_string(root.join("visuals.ini")).unwrap();
        let visuals =
            VisualConfig::compile("visuals.ini", &ini, &compiled.rules, &compiled.symbols).unwrap();
        for &(name, [forward, left, up], arc, shadow) in rows {
            let id = compiled.symbols.template(name).unwrap();
            let template = &compiled.rules.templates()[id.0 as usize];
            let profile = &compiled.rules.locomotors[template.locomotor.unwrap().0 as usize];
            let motion = profile.vector_motion.as_ref().unwrap();
            assert_eq!(
                motion.launch_offset,
                (forward * LEPTON, left * LEPTON, up * LEPTON),
                "{name}"
            );
            assert_eq!(
                motion.initial_aim == engine_schema::InitialAim::Ballistic,
                arc,
                "{name}"
            );
            if arc {
                assert_eq!(motion.flight_time, 0, "{name}");
                assert_eq!(motion.gravity, 6 * LEPTON, "{name}");
                assert!(motion.blocked_by_terrain, "{name}");
            }
            let visual = visuals.definition(id.0).unwrap();
            assert_eq!(
                visual.shadow_image.as_deref(),
                shadow.then_some("120mm.shp")
            );
        }
    }
}

fn ground_shot(
    attacker: &str,
    forward: i64,
    up: i64,
    target_x: i32,
    target_height: i16,
    ridge: i16,
) -> u64 {
    let (_, compiled) = pack("skirmish-pack");
    let tank = compiled.symbols.template(attacker).unwrap();
    let target_template = compiled.symbols.template("AMCV").unwrap();
    let map = StaticMap::from_cells(
        (0..4)
            .flat_map(|y| {
                (0..9).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            height: if x == target_x {
                                target_height
                            } else if x == 4 {
                                ridge
                            } else {
                                0
                            },
                            ramp: 0,
                            blocked: false,
                            edges: 15,
                            land_type: 0,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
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
        Arc::new(map),
    )
    .unwrap();
    sim.set_presentation_enabled(true);
    let position = |x: i32| Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits(3 << 31),
    };
    sim.step(&[
        Command::Spawn {
            template: tank,
            house: HouseId(0),
            position: position(6),
        },
        Command::Spawn {
            template: target_template,
            house: HouseId(1),
            position: position(target_x),
        },
    ])
    .unwrap();
    let target = sim
        .entities()
        .find(|&id| sim.template(id) == Some(target_template))
        .unwrap();
    let hp = sim.health(target).unwrap().0;
    let mut shot = None;
    let mut max_z = i64::MIN;
    for _ in 0..48 {
        for event in sim.presentation_events() {
            match event {
                PresentationEvent::ProjectileLaunched {
                    projectile,
                    pose,
                    source_pose,
                    target: aimed,
                    ..
                } if shot.is_none() => {
                    assert_eq!(*aimed, Some(target));
                    assert_eq!(
                        pose.position.x.to_bits(),
                        source_pose.position.x.to_bits() - forward * LEPTON,
                        "{attacker} launch x"
                    );
                    assert_eq!(pose.position.y, source_pose.position.y);
                    assert_eq!(pose.z.to_bits(), up * LEPTON, "{attacker} launch z");
                    shot = Some((*projectile, sim.frame()));
                }
                PresentationEvent::ProjectileArrived {
                    projectile, pose, ..
                } if shot.is_some_and(|(id, _)| id == *projectile) => {
                    if ridge == 8 {
                        assert_eq!(pose.position.x, SimFixed::from_int(5), "cliff face");
                        assert_eq!(sim.health(target).unwrap().0, hp);
                    } else {
                        assert_eq!(pose.position.cell_floor().x, target_x);
                        assert_eq!(
                            pose.z.to_bits(),
                            i64::from(target_height) * engine_math::TERRAIN_LEVEL_Q32
                        );
                        assert!(
                            max_z > up * LEPTON,
                            "{attacker} never rose above the muzzle"
                        );
                        assert!(
                            sim.health(target).unwrap().0 < hp,
                            "{attacker} did no damage"
                        );
                    }
                    return sim.frame() - shot.unwrap().1;
                }
                _ => {}
            }
        }
        if let Some((id, _)) = shot
            && let Some(pose) = sim.spatial_pose(id)
        {
            max_z = max_z.max(pose.z.to_bits());
        }
        sim.step(&[]).unwrap();
    }
    panic!("{attacker} did not finish its first shot");
}

#[test]
fn ground_cannons_clear_a_low_ridge_and_still_collide_with_a_high_cliff() {
    for (attacker, forward, up) in [("GTNK", 150, 100), ("HTNK", 150, 100), ("HTK", 65, 220)] {
        let far = ground_shot(attacker, forward, up, 2, 0, 2);
        let near = ground_shot(attacker, forward, up, 4, 0, 0);
        assert!(near < far, "{attacker} flight time must follow distance");
    }
    ground_shot("HTNK", 150, 100, 2, 3, 0);
    ground_shot("HTNK", 150, 100, 2, 0, 8);
}
