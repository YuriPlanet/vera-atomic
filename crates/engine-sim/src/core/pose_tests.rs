// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_map::TerrainCell;
use engine_schema::compile_ini;

fn position(x: i64) -> Position {
    Position {
        x: SimFixed::from_bits(x),
        y: SimFixed::from_bits(1 << 31),
    }
}

fn sim(map: bool) -> Sim {
    let input = if map {
        "[Locomotor:T]\nMode=Ground\nSpeedPerTick=0.25\n[Entity:Tank]\nLocomotor=T\nVitality.MaxHP=10\n"
    } else {
        "[Entity:Tank]\nVitality.MaxHP=10\n"
    };
    let rules = compile_ini("pose.ini", input).unwrap().rules;
    if !map {
        return Sim::new(rules, 1);
    }
    let map = StaticMap::from_cells(
        (0..3)
            .map(|x| {
                (
                    CellCoord { x, y: 0 },
                    TerrainCell {
                        ramp: 0,
                        land_type: 0,
                        height: [-3, 4, 9][x as usize],
                        blocked: false,
                        edges: 15,
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    Sim::try_new_on_map(
        rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        Arc::new(map),
    )
    .unwrap()
}

fn spawn(sim: &mut Sim) -> EntityId {
    sim.step(&[Command::Spawn {
        template: TemplateId(0),
        house: HouseId(0),
        position: position(1 << 31),
    }])
    .unwrap();
    sim.entities().next().unwrap()
}

#[test]
fn movement_samples_signed_height_on_actual_cell_crossing() {
    let mut sim = sim(true);
    let id = spawn(&mut sim);
    assert_eq!(
        sim.spatial_pose(id).unwrap().z.to_bits(),
        -3 * engine_math::TERRAIN_LEVEL_Q32
    );
    assert_eq!(sim.terrain_z(position(3 << 32)), None);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![id],
        target: CellCoord { x: 1, y: 0 },
        append: false,
    }])
    .unwrap();
    assert_eq!(sim.position(id).unwrap().x.to_bits(), 3 << 30);
    assert_eq!(
        sim.spatial_pose(id).unwrap().z.to_bits(),
        -3 * engine_math::TERRAIN_LEVEL_Q32
    );
    sim.step(&[]).unwrap();
    assert_eq!(sim.position(id).unwrap().x.to_bits(), 1 << 32);
    assert_eq!(
        sim.spatial_pose(id).unwrap().z.to_bits(),
        4 * engine_math::TERRAIN_LEVEL_Q32
    );
    sim.step(&[]).unwrap();
    assert_eq!(
        sim.spatial_pose(id).unwrap().z.to_bits(),
        4 * engine_math::TERRAIN_LEVEL_Q32
    );
}

#[test]
fn pose_hashes_and_reused_slots_are_canonical_without_map() {
    let mut a = sim(false);
    let mut b = sim(false);
    let id = spawn(&mut a);
    let id_b = spawn(&mut b);
    assert_eq!(a.spatial_pose(id).unwrap().z.to_bits(), 0);
    assert_eq!(a.state_hash(), b.state_hash());
    let handle = a.registry.get(id).unwrap();
    let original = a.spatial_pose(id).unwrap();
    for pose in [
        SpatialPose {
            z: SimFixed::from_bits(1),
            ..original
        },
        SpatialPose {
            layer: Layer::Air,
            ..original
        },
        SpatialPose {
            surface_id: 1,
            ..original
        },
    ] {
        a.commit_spatial_pose(handle, pose);
        assert_ne!(a.state_hash(), b.state_hash());
        a.commit_spatial_pose(handle, original);
        assert_eq!(a.state_hash(), b.state_hash());
    }
    a.commit_spatial_pose(
        handle,
        SpatialPose {
            z: SimFixed::from_bits(123),
            layer: Layer::Air,
            surface_id: 8,
            ..original
        },
    );
    a.step(&[Command::Despawn { entity: id }]).unwrap();
    b.step(&[Command::Despawn { entity: id_b }]).unwrap();
    let replacement = spawn(&mut a);
    spawn(&mut b);
    assert_eq!(a.registry.get(replacement).unwrap().slot, handle.slot);
    assert_eq!(a.spatial_pose(replacement).unwrap(), original);
    assert_eq!(a.spatial_pose(id), None);
    assert_eq!(a.state_hash(), b.state_hash());
}

#[test]
fn membership_tracks_same_cell_layer_and_surface_changes_and_vitality() {
    let mut sim = sim(true);
    let id = spawn(&mut sim);
    let handle = sim.registry.get(id).unwrap();
    let original = sim.spatial_pose(id).unwrap();
    let check = |sim: &Sim, ground: bool| {
        let mut occupants = Vec::new();
        sim.spatial
            .ground_in_cell(original.position.cell_floor(), &mut 8, &mut occupants)
            .unwrap();
        assert_eq!(occupants.contains(&handle), ground);
        let mut seen = Vec::new();
        sim.spatial
            .visit_vitality(
                spatial::SearchArea::new(original.position, 0).unwrap(),
                |slot| sim.indexed_pose(slot),
                &mut 8,
                |entity, pose, _, _| {
                    seen.push((entity, pose));
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(seen, [(handle, sim.spatial_pose(id).unwrap())]);
    };
    check(&sim, true);
    for pose in [
        SpatialPose {
            surface_id: 1,
            ..original
        },
        SpatialPose {
            layer: Layer::Air,
            ..original
        },
        SpatialPose {
            layer: Layer::Subterranean,
            ..original
        },
    ] {
        sim.commit_spatial_pose(handle, pose);
        check(&sim, false);
        sim.commit_spatial_pose(handle, original);
        check(&sim, true);
    }
    sim.commit_spatial_pose(
        handle,
        SpatialPose {
            z: SimFixed::from_bits(42),
            ..original
        },
    );
    check(&sim, true);
    sim.step(&[Command::Despawn { entity: id }]).unwrap();
    let next = spawn(&mut sim);
    let next_handle = sim.registry.get(next).unwrap();
    assert_eq!(handle.slot, next_handle.slot);
    let mut occupants = Vec::new();
    sim.spatial
        .ground_in_cell(original.position.cell_floor(), &mut 8, &mut occupants)
        .unwrap();
    assert_eq!(occupants, [next_handle]);
}
