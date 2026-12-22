// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

fn position(x: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits(1 << 31),
    }
}

fn launch(profile: &str) -> (Sim, EntityId) {
    let ini = format!(
        "\
[Tag:Target]\n\
[Locomotor:Shell]\nMode=Ballistic\n{profile}\nLifetime=20\n\
[Entity:Shooter]\nVitality.MaxHP=100\nAbilities=Fire\n\
[Entity:Victim]\nVitality.MaxHP=100\nTags=Target\n\
[Entity:Shot]\nLocomotor=Shell\nEvents=Impact,Timeout\n\
[Event:Impact]\nEvent=OnReachTarget\nEffect=Eff_DestroyEntity(Self)\n\
[Event:Timeout]\nEvent=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)\n\
[SearchArea:Acquisition]\nRadius=8\n\
[Filter:Enemy]\nAllowRelation=Enemy\nRequireTags=Target\n\
[Ability:Fire]\nSearchArea=Acquisition\nTargetFilter=Enemy\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_SpawnEntity(Shot)\n"
    );
    let compiled = compile_ini("vector-flight.ini", &ini).unwrap();
    let shooter = compiled.symbols.template("Shooter").unwrap();
    let victim = compiled.symbols.template("Victim").unwrap();
    let shot = compiled.symbols.template("Shot").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..12)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    );
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ],
        map,
    )
    .unwrap();
    sim.step(&[
        Command::Spawn {
            template: shooter,
            house: HouseId(0),
            position: position(3),
        },
        Command::Spawn {
            template: victim,
            house: HouseId(1),
            position: position(8),
        },
    ])
    .unwrap();
    let projectile = sim
        .entities()
        .find(|&entity| sim.template(entity) == Some(shot))
        .unwrap();
    (sim, projectile)
}

#[test]
fn delayed_homing_respects_opposite_authored_launch_velocity() {
    let (mut sim, shot) = launch(
        "SpeedPerTick=1.5625\nHoming=yes\nHomingDelay=2\nSteeringGain=0.01\nInitialAim=None\nLaunchVelocity=Vector3(-1,0,0)",
    );
    let initial = sim.position(shot).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(
        sim.position(shot).unwrap().x.to_bits(),
        initial.x.to_bits() - (1_i64 << 32)
    );
    sim.step(&[]).unwrap();
    let before_homing = sim.position(shot).unwrap();
    assert_eq!(
        before_homing.x.to_bits(),
        initial.x.to_bits() - (2_i64 << 32)
    );
    sim.step(&[]).unwrap();
    assert!(sim.position(shot).unwrap().x < before_homing.x);
}

#[test]
fn homing_and_gravity_both_affect_flight() {
    let (mut sim, shot) = launch("SpeedPerTick=1.5625\nHoming=yes\nGravity=0.25");
    sim.step(&[]).unwrap();
    assert_eq!(sim.spatial_pose(shot).unwrap().z.to_bits(), -(1_i64 << 30));
    sim.step(&[]).unwrap();
    assert!(sim.spatial_pose(shot).unwrap().z.to_bits() < -(1_i64 << 30));
}
