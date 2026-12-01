// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;
use engine_schema::compile_ini;

fn position(x: i64) -> Position {
    Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits(1 << 31),
    }
}

fn setup(profile: &str) -> (Sim, SlotHandle, SlotHandle, TemplateId) {
    let ini = format!(
        "[Locomotor:Shot]\nMode=Ballistic\n{profile}\n\
[Entity:Source]\nComponents=Transform\n\
[Entity:Target]\nComponents=Transform,Vitality\nVitality.MaxHP=100\n\
[Entity:Shot]\nComponents=Transform,Locomotor_Ballistic,Collider,EcaHost\nLocomotor=Shot\nEvents=Hit\n\
[Event:Hit]\nEvent=OnReachTarget\nCondition=Cond_Always\nEffect=Eff_DealDamage(Target,40)\n"
    );
    let compiled = compile_ini("projectile-pose.ini", &ini).unwrap();
    let source = compiled.symbols.template("Source").unwrap();
    let target = compiled.symbols.template("Target").unwrap();
    let shot = compiled.symbols.template("Shot").unwrap();
    let map = StaticMap::from_cells(
        (0..5)
            .map(|x| {
                (
                    CellCoord { x, y: 0 },
                    TerrainCell {
                        height: x as i16 - 2,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0
            };
            2
        ],
        Arc::new(map),
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: source,
            house: HouseId(0),
            position: position(0),
        },
        Command::Spawn {
            template: target,
            house: HouseId(1),
            position: position(4),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let source = sim.registry.get(ids[0]).unwrap();
    let target = sim.registry.get(ids[1]).unwrap();
    (sim, source, target, shot)
}

#[test]
fn five_ini_trajectories_use_world_height_on_sloping_terrain() {
    let level = engine_math::TERRAIN_LEVEL_Q32;
    for (profile, first_x, first_z) in [
        ("Trajectory=Linear\nSpeed=1", 1, -level),
        ("Trajectory=Guided\nSpeed=1\nTurnRate=1", 1, -level),
        (
            "Trajectory=Arc\nHeight=2\nFlightTime=4",
            1,
            -level + (3_i64 << 31),
        ),
        (
            "Trajectory=Vertical\nHeight=2\nSpeed=1",
            1,
            -2 * level + (1_i64 << 32),
        ),
        (
            "Trajectory=Raise\nHeight=2\nSpeed=1",
            0,
            -2 * level + (1_i64 << 32),
        ),
    ] {
        let (mut sim, source, target, shot) = setup(profile);
        let projectile = sim
            .launch_projectile(source, target, shot, 1 << 32)
            .unwrap();
        let id = sim.registry.id(projectile).unwrap();
        let pose = sim.spatial_pose(id).unwrap();
        assert_eq!(pose.z.to_bits(), -2 * level, "{profile}");
        assert_eq!(pose.layer, Layer::Air);
        assert_eq!(pose.surface_id, 0);
        sim.step(&[]).unwrap();
        let pose = sim.spatial_pose(id).unwrap();
        assert_eq!(pose.position, position(first_x), "{profile}");
        assert_eq!(pose.z.to_bits(), first_z, "{profile}");
        assert_eq!(
            sim.projectile_altitude(id).unwrap().to_bits(),
            first_z - (first_x - 2) * level,
            "{profile}"
        );
        for _ in 0..32 {
            if !sim.is_alive(id) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert!(!sim.is_alive(id), "{profile}");
        assert_eq!(sim.entities.health.get(target.slot), Some(&60), "{profile}");
    }
}

#[test]
fn guided_keeps_last_aim_and_height_after_target_slot_reuse() {
    let (mut sim, source, target, shot) = setup("Trajectory=Guided\nSpeed=0.5\nTurnRate=1");
    let projectile = sim
        .launch_projectile(source, target, shot, 1 << 32)
        .unwrap();
    let mut pose = sim.spatial_pose_slot(target).unwrap();
    pose.z = SimFixed::from_int(7);
    sim.commit_spatial_pose(target, pose);
    sim.step(&[]).unwrap();
    let old = *sim.entities.projectiles.get(projectile.slot).unwrap();
    assert_eq!(old.aim_z, SimFixed::from_int(7));
    let template = sim.template_slot(target).unwrap();
    sim.despawn_entity(target);
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(1),
        position: position(3),
    }])
    .unwrap();
    let replacement = sim
        .entities()
        .map(|id| sim.registry.get(id).unwrap())
        .find(|h| h.slot == target.slot)
        .unwrap();
    assert_ne!(replacement.generation, target.generation);
    let flight = sim.entities.projectiles.get(projectile.slot).unwrap();
    assert_eq!((flight.aim, flight.aim_z), (old.aim, old.aim_z));
    for _ in 0..16 {
        if !sim.is_alive_slot(projectile) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.entities.health.get(replacement.slot), Some(&100));
}

#[test]
fn scatter_uses_terrain_or_target_height_based_on_aim_cell() {
    let (mut sim, source, target, shot) = setup("Speed=0.5\nScatter=1");
    let mut pose = sim.spatial_pose_slot(target).unwrap();
    pose.z = SimFixed::from_int(7);
    sim.commit_spatial_pose(target, pose);
    let mut same = false;
    let mut terrain = false;
    let mut missing = false;
    for _ in 0..100 {
        let projectile = sim
            .launch_projectile(source, target, shot, 1 << 32)
            .unwrap();
        let flight = *sim.entities.projectiles.get(projectile.slot).unwrap();
        if flight.aim.cell_floor() == pose.position.cell_floor() {
            assert_eq!(flight.aim_z, pose.z);
            same = true;
        } else if let Some(z) = sim.terrain_z(flight.aim) {
            assert_eq!(flight.aim_z, z);
            terrain = true;
        } else {
            assert_eq!(flight.aim_z, pose.z);
            missing = true;
        }
    }
    assert!(same && terrain && missing);
}

#[test]
fn vertical_and_raise_reach_absolute_cruise_then_descend_to_target() {
    for trajectory in ["Vertical", "Raise"] {
        let profile = format!("Trajectory={trajectory}\nHeight=2\nSpeed=1");
        let (mut sim, source, target, shot) = setup(&profile);
        let projectile = sim
            .launch_projectile(source, target, shot, 1 << 32)
            .unwrap();
        let mut saw_cruise = false;
        let mut saw_descent = false;
        for _ in 0..20 {
            sim.step(&[]).unwrap();
            if !sim.is_alive_slot(projectile) {
                break;
            }
            let pose = sim.spatial_pose_slot(projectile).unwrap();
            let flight = sim.entities.projectiles.get(projectile.slot).unwrap();
            if flight.phase == 2
                && pose.z.to_bits() == 2 * engine_math::TERRAIN_LEVEL_Q32 + (2_i64 << 32)
            {
                saw_cruise = true;
                assert_eq!(pose.position, position(4));
            }
            if flight.phase == 2
                && pose.z.to_bits() == 2 * engine_math::TERRAIN_LEVEL_Q32 + (1_i64 << 32)
            {
                saw_descent = true;
                assert_eq!(pose.position, position(4));
            }
        }
        assert!(saw_cruise && saw_descent, "{trajectory}");
        assert_eq!(sim.entities.health.get(target.slot), Some(&60));
    }
}

#[test]
fn same_xy_linear_and_guided_arrive_and_bind_target_despite_z_difference() {
    for profile in [
        "Trajectory=Linear\nSpeed=1",
        "Trajectory=Guided\nSpeed=1\nTurnRate=1",
    ] {
        let (mut sim, source, target, shot) = setup(profile);
        let target_pose = sim.spatial_pose_slot(target).unwrap();
        sim.commit_spatial_pose(
            target,
            SpatialPose {
                position: position(0),
                ..target_pose
            },
        );
        let projectile = sim
            .launch_projectile(source, target, shot, 1 << 32)
            .unwrap();
        sim.step(&[]).unwrap();
        assert!(!sim.is_alive_slot(projectile), "{profile}");
        assert_eq!(sim.entities.health.get(target.slot), Some(&60), "{profile}");
    }
}

#[test]
fn endpoint_height_snapshots_are_hashed_independently() {
    let (mut sim, source, target, shot) = setup("Trajectory=Arc\nHeight=2\nFlightTime=4");
    let projectile = sim
        .launch_projectile(source, target, shot, 1 << 32)
        .unwrap();
    let original = sim.state_hash();
    let flight = sim.entities.projectiles.get_mut(projectile.slot).unwrap();
    flight.origin_z = SimFixed::from_int(-1);
    assert_ne!(sim.state_hash(), original);
    let flight = sim.entities.projectiles.get_mut(projectile.slot).unwrap();
    flight.origin_z = engine_math::terrain_level_z(-2);
    flight.aim_z = SimFixed::from_int(3);
    assert_ne!(sim.state_hash(), original);
}
