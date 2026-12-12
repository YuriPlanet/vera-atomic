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
        let ini = VisualConfig::read(root.join("visuals.ini")).unwrap();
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

fn duel(
    attacker: &str,
    target_x: i32,
    target_height: i16,
    ridge: i16,
    moving: bool,
) -> (Sim, engine_sim::EntityId) {
    let (_, compiled) = pack("skirmish-pack");
    let tank = compiled.symbols.template(attacker).unwrap();
    let target_template = compiled.symbols.template("AMCV").unwrap();
    let map = StaticMap::from_cells(
        (0..10)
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
    let attacker = Command::Spawn {
        template: tank,
        house: HouseId(0),
        position: position(6),
    };
    let defender = Command::Spawn {
        template: target_template,
        house: HouseId(1),
        position: position(target_x),
    };
    if moving {
        sim.step(&[defender]).unwrap();
        let id = sim.entities().next().unwrap();
        sim.step(&[Command::Move {
            house: HouseId(1),
            entities: vec![id],
            target: CellCoord { x: target_x, y: 8 },
            append: false,
        }])
        .unwrap();
        for _ in 0..60 {
            sim.step(&[]).unwrap();
            if sim.spatial_pose(id).unwrap().position.y > position(target_x).y {
                break;
            }
        }
        assert!(sim.spatial_pose(id).unwrap().position.y > position(target_x).y);
        sim.step(&[attacker]).unwrap();
    } else {
        sim.step(&[attacker, defender]).unwrap();
    }
    let target = sim
        .entities()
        .find(|&id| sim.template(id) == Some(target_template))
        .unwrap();
    (sim, target)
}

fn ground_shot(
    attacker: &str,
    forward: i64,
    up: i64,
    target_x: i32,
    target_height: i16,
    ridge: i16,
) -> u64 {
    let (mut sim, target) = duel(attacker, target_x, target_height, ridge, false);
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
                    if ridge >= 4 {
                        assert_eq!(pose.position.x, SimFixed::from_int(5), "cliff face");
                        assert_eq!(sim.health(target).unwrap().0, hp);
                    } else {
                        assert_eq!(pose.position.cell_floor().x, target_x);
                        assert_eq!(
                            pose.z.to_bits(),
                            i64::from(target_height) * engine_math::TERRAIN_LEVEL_Q32
                        );
                        if up == 100 && target_height == 0 {
                            assert!(
                                max_z <= 210 * LEPTON,
                                "{attacker} arc too high: {}",
                                max_z / LEPTON
                            );
                            if target_x == 1 {
                                assert!(max_z >= 185 * LEPTON);
                            }
                        }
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
    for (attacker, forward, up) in [("GTNK", 150, 100), ("HTNK", 150, 100), ("HTK", 145, 220)] {
        let far = ground_shot(attacker, forward, up, 2, 0, 1);
        let near = ground_shot(attacker, forward, up, 4, 0, 0);
        assert!(near < far, "{attacker} flight time must follow distance");
    }
    ground_shot("HTNK", 150, 100, 2, 3, 0);
    ground_shot("HTNK", 150, 100, 2, 0, 2);
    ground_shot("HTNK", 150, 100, 2, 0, 3);
    ground_shot("HTNK", 150, 100, 2, 0, 4);
    ground_shot("HTNK", 150, 100, 2, 0, 8);
    for name in ["GTNK", "HTNK"] {
        assert_eq!(ground_shot(name, 150, 100, 1, 0, 0), 14);
    }
}

#[test]
fn ifv_alternates_missile_mounts_within_one_burst() {
    let (mut sim, target) = duel("FV", 2, 0, 0, false);
    let mut shots = Vec::new();
    for _ in 0..8 {
        for event in sim.presentation_events() {
            if let PresentationEvent::ProjectileLaunched {
                pose,
                source_pose,
                target: Some(id),
                ..
            } = event
                && *id == target
            {
                shots.push((
                    (pose.position.x.to_bits() - source_pose.position.x.to_bits()) / LEPTON,
                    (pose.position.y.to_bits() - source_pose.position.y.to_bits()) / LEPTON,
                ));
            }
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(shots, [(-64, 48), (-64, -48)]);
}

#[test]
fn cannon_leads_a_moving_ground_target_only() {
    for moving in [false, true] {
        let (mut sim, target) = duel("GTNK", 3, 0, 0, moving);
        let mut found = false;
        for _ in 0..5 {
            for event in sim.presentation_events() {
                if let PresentationEvent::ProjectileLaunched {
                    target: Some(id),
                    aim,
                    ..
                } = event
                    && *id == target
                {
                    let actual = sim.spatial_pose(target).unwrap().position;
                    assert_eq!(aim.y > actual.y, moving, "{aim:?} against {actual:?}");
                    if !moving {
                        assert_eq!(*aim, actual);
                    }
                    found = true;
                }
            }
            sim.step(&[]).unwrap();
        }
        assert!(found);
    }
}
