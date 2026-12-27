// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn map(width: i32, height: i32) -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..height)
                .flat_map(|y| {
                    (0..width).map(move |x| {
                        (
                            cell(x, y),
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
                })
                .collect(),
        )
        .unwrap(),
    )
}

const SENSOR_RULES: &str = "\
[Tag:Submerged]\n[Tag:Sonar]\n\
[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=1\n\
[Entity:Sensor]\nLocomotor=Walk\nVision.Radius=4\nVision.Sensors=3\nTags=Sonar\n\
[Entity:Sub]\nLocomotor=Walk\nVitality.MaxHP=100\nTags=Submerged,Sonar\n\
Vision.Radius=4\nVision.Sensors=3\nVisibility.HiddenTag=Submerged\nVisibility.DetectorTag=Sonar\n";

fn setups(alliances: &[u32]) -> Vec<HouseSetup> {
    alliances
        .iter()
        .map(|&alliance| HouseSetup { side: 0, alliance })
        .collect()
}

#[test]
fn sensor_radius_is_strict_and_local_to_allied_detectors() {
    let compiled = compile_ini("sensor.ini", SENSOR_RULES).unwrap();
    let template = |name: &str| compiled.symbols.template(name).unwrap();
    let mut sim = Sim::try_new_on_map(compiled.rules, setups(&[0, 0, 1]), map(16, 16)).unwrap();
    sim.step(&[
        Command::Spawn {
            template: template("Sensor"),
            house: HouseId(1),
            position: position(2, 2),
        },
        Command::Spawn {
            template: template("Sub"),
            house: HouseId(2),
            position: position(5, 2),
        },
        Command::Spawn {
            template: template("Sub"),
            house: HouseId(2),
            position: position(4, 2),
        },
        Command::Spawn {
            template: template("Sub"),
            house: HouseId(2),
            position: position(4, 4),
        },
        Command::Spawn {
            template: template("Sub"),
            house: HouseId(2),
            position: position(6, 2),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let boundary = ids[1];
    let inside = ids[2];
    let diagonal = ids[3];
    let outside = ids[4];
    let mut budget = 100_000;
    assert_eq!(
        sim.visible_to(HouseId(0), boundary, &mut budget),
        Ok(false),
        "squared distance equal to radius squared is outside"
    );
    assert_eq!(
        sim.visible_to(HouseId(0), inside, &mut budget),
        Ok(true),
        "inside sensor circle is visible to an ally"
    );
    assert_eq!(
        sim.visible_to(HouseId(0), diagonal, &mut budget),
        Ok(true),
        "2x2 diagonal is strictly inside radius 3"
    );
    assert_eq!(sim.visible_to(HouseId(0), outside, &mut budget), Ok(false));
    sim.step(&[Command::SetAlliance {
        house: HouseId(1),
        alliance: 1,
    }])
    .unwrap();
    assert_eq!(
        sim.visible_to(HouseId(0), inside, &mut budget),
        Ok(false),
        "alliance change revokes the allied detector immediately"
    );
    sim.step(&[Command::SetAlliance {
        house: HouseId(1),
        alliance: 0,
    }])
    .unwrap();
    assert_eq!(sim.visible_to(HouseId(0), inside, &mut budget), Ok(true));
    let sensor = sim
        .entities()
        .find(|&id| sim.template(id) == Some(template("Sensor")))
        .unwrap();
    sim.step(&[Command::Despawn { entity: sensor }]).unwrap();
    assert_eq!(
        sim.visible_to(HouseId(0), inside, &mut budget),
        Ok(false),
        "removing the detector revokes local detection without clearing the hidden tag globally"
    );
    assert_eq!(
        sim.visible_to(HouseId(2), inside, &mut budget),
        Ok(true),
        "the hidden target remains visible to its own house"
    );
}

#[test]
fn moving_hidden_target_enters_sensor_coverage() {
    let compiled = compile_ini("sensor-move.ini", SENSOR_RULES).unwrap();
    let template = |name: &str| compiled.symbols.template(name).unwrap();
    let mut sim = Sim::try_new_on_map(compiled.rules, setups(&[0, 1]), map(16, 16)).unwrap();
    sim.step(&[
        Command::Spawn {
            template: template("Sensor"),
            house: HouseId(0),
            position: position(2, 2),
        },
        Command::Spawn {
            template: template("Sub"),
            house: HouseId(1),
            position: position(9, 2),
        },
    ])
    .unwrap();
    let sub = sim
        .entities()
        .find(|&id| sim.template(id) == Some(template("Sub")))
        .unwrap();
    let mut budget = 100_000;
    assert_eq!(sim.visible_to(HouseId(0), sub, &mut budget), Ok(false));
    sim.step(&[Command::Move {
        house: HouseId(1),
        entities: vec![sub],
        target: cell(4, 2),
        append: false,
    }])
    .unwrap();
    let mut revealed = false;
    for _ in 0..40 {
        sim.step(&[]).unwrap();
        if sim.visible_to(HouseId(0), sub, &mut budget) == Ok(true) {
            revealed = true;
            break;
        }
    }
    assert!(revealed, "approaching the sensor reveals the moving target");
}

const TRACKING_RULES: &str = "\
[Tag:Submerged]\n[Tag:Sonar]\n\
[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=1\n\
[Entity:Sensor]\nLocomotor=Walk\nVision.Sensors=3\nTags=Sonar\n\
[Entity:Target]\nLocomotor=Walk\nVitality.MaxHP=100\nTags=Submerged\n\
Visibility.HiddenTag=Submerged\nVisibility.DetectorTag=Sonar\n\
[Entity:Shooter]\nAbilities=Fire\n\
[SearchArea:Range]\nRadius=12\nTargetFilter=SubmergedTargets\n\
[Filter:SubmergedTargets]\nRequireTags=Submerged\n\
[Ability:Fire]\nTriggerMode=Auto\nSearchArea=Range\nCooldown=1000\n\
Effects=Eff_SpawnEntity(Torpedo)\n\
[Entity:Torpedo]\nLocomotor=TorpedoMotion\nEvents=Hit\n\
[Locomotor:TorpedoMotion]\nMode=Ballistic\n\
GuidedSteer.Speed=32\nGuidedSteer.SteeringGain=1\n\
GroundReachDelay=2\nReachTolerance=0.25\nPassRadius=2\nLifetime=200\n\
[Event:Hit]\nEvent=OnReachTarget\n\
Condition=Cond_Always\nEffect=Eff_DealDamage(Target,40),Eff_DestroyEntity(Self)\n";

fn tracking_run(destination: CellCoord) -> (bool, bool, Vec<Option<Position>>, Option<Position>) {
    let compiled = compile_ini("tracking.ini", TRACKING_RULES).unwrap();
    let template = |name: &str| compiled.symbols.template(name).unwrap();
    let mut sim = Sim::try_new_on_map(compiled.rules, setups(&[0, 1]), map(20, 20)).unwrap();
    sim.step(&[
        Command::Spawn {
            template: template("Shooter"),
            house: HouseId(0),
            position: position(0, 2),
        },
        Command::Spawn {
            template: template("Sensor"),
            house: HouseId(0),
            position: position(5, 2),
        },
        Command::Spawn {
            template: template("Target"),
            house: HouseId(1),
            position: position(7, 2),
        },
    ])
    .unwrap();
    let target = sim
        .entities()
        .find(|&id| sim.template(id) == Some(template("Target")))
        .unwrap();
    let sensor = sim
        .entities()
        .find(|&id| sim.template(id) == Some(template("Sensor")))
        .unwrap();
    let mut budget = 100_000;
    assert_eq!(sim.visible_to(HouseId(0), target, &mut budget), Ok(true));
    sim.step(&[]).unwrap();
    let shot = sim
        .entities()
        .find(|&id| sim.template(id) == Some(template("Torpedo")))
        .expect("weapon launched a tracking projectile");
    sim.step(&[Command::Despawn { entity: sensor }]).unwrap();
    let lost_visibility = sim.visible_to(HouseId(0), target, &mut budget) == Ok(false);
    let start = sim.position(target);
    sim.step(&[Command::Move {
        house: HouseId(1),
        entities: vec![target],
        target: destination,
        append: false,
    }])
    .unwrap();
    let mut trajectory = Vec::new();
    for _ in 0..160 {
        sim.step(&[]).unwrap();
        trajectory.push(sim.position(shot));
        if !sim.is_alive(shot) {
            break;
        }
    }
    let moved = sim.position(target) != start;
    let direct_hit = sim.health(target) != Some((100, 100));
    let ok = lost_visibility && moved && !direct_hit;
    (ok, direct_hit, trajectory, sim.position(target))
}

#[test]
fn lost_detection_freezes_projectile_and_never_reads_new_target_position() {
    let (ok, direct_hit, _, _) = tracking_run(cell(7, 8));
    assert!(
        ok,
        "target moved while projectile kept flying to the last point"
    );
    assert!(
        !direct_hit,
        "lost target association never deals direct damage"
    );
}

#[test]
fn hidden_target_loss_produces_identical_trajectory_for_different_turns() {
    let (ok_a, hit_a, trajectory_a, target_a) = tracking_run(cell(4, 8));
    let (ok_b, hit_b, trajectory_b, target_b) = tracking_run(cell(10, 8));
    assert!(ok_a && ok_b);
    assert!(!hit_a && !hit_b);
    assert_ne!(target_a, target_b, "the two submarines turned differently");
    assert_eq!(
        trajectory_a, trajectory_b,
        "trajectory is frozen after detection loss"
    );
}

#[test]
fn hidden_target_under_continuous_detection_stays_tracked_and_takes_damage() {
    let compiled = compile_ini("tracking-hit.ini", TRACKING_RULES).unwrap();
    let template = |name: &str| compiled.symbols.template(name).unwrap();
    let mut sim = Sim::try_new_on_map(compiled.rules, setups(&[0, 1]), map(20, 20)).unwrap();
    sim.step(&[
        Command::Spawn {
            template: template("Shooter"),
            house: HouseId(0),
            position: position(0, 2),
        },
        Command::Spawn {
            template: template("Sensor"),
            house: HouseId(0),
            position: position(5, 2),
        },
        Command::Spawn {
            template: template("Target"),
            house: HouseId(1),
            position: position(7, 2),
        },
    ])
    .unwrap();
    let target = sim
        .entities()
        .find(|&id| sim.template(id) == Some(template("Target")))
        .unwrap();
    for _ in 0..40 {
        sim.step(&[]).unwrap();
        if sim.health(target) != Some((100, 100)) {
            break;
        }
    }
    assert_eq!(sim.health(target), Some((60, 100)));
}

const FOG_TRACKING_RULES: &str = "\
[FogOfWar]\nEnabled=yes\nShareAllianceVision=no\n[Tag:Combatant]\n\
[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=1\n\
[Entity:Scout]\nLocomotor=Walk\nVision.Radius=2\n\
[Entity:Target]\nLocomotor=Walk\nVitality.MaxHP=100\nTags=Combatant\n\
[Entity:Shooter]\nAbilities=Fire\n\
[SearchArea:Range]\nRadius=12\nTargetFilter=AnyTargets\n\
[Filter:AnyTargets]\nRequireTags=Combatant\n\
[Ability:Fire]\nTriggerMode=Auto\nSearchArea=Range\nCooldown=1000\n\
Effects=Eff_SpawnEntity(Torpedo)\n\
[Entity:Torpedo]\nLocomotor=TorpedoMotion\nEvents=Hit\n\
[Locomotor:TorpedoMotion]\nMode=Ballistic\n\
GuidedSteer.Speed=32\nGuidedSteer.SteeringGain=1\n\
GroundReachDelay=2\nReachTolerance=0.25\nPassRadius=2\nLifetime=200\n\
[Event:Hit]\nEvent=OnReachTarget\n\
Condition=Cond_Always\nEffect=Eff_DealDamage(Target,40),Eff_DestroyEntity(Self)\n";

#[test]
fn ordinary_vision_loss_does_not_drop_projectile_lock() {
    let compiled = compile_ini("fog-track.ini", FOG_TRACKING_RULES).unwrap();
    let template = |name: &str| compiled.symbols.template(name).unwrap();
    let mut sim = Sim::try_new_on_map(compiled.rules, setups(&[0, 1]), map(20, 20)).unwrap();
    sim.step(&[
        Command::Spawn {
            template: template("Shooter"),
            house: HouseId(0),
            position: position(0, 2),
        },
        Command::Spawn {
            template: template("Scout"),
            house: HouseId(0),
            position: position(8, 2),
        },
        Command::Spawn {
            template: template("Target"),
            house: HouseId(1),
            position: position(7, 2),
        },
    ])
    .unwrap();
    let target = sim
        .entities()
        .find(|&id| sim.template(id) == Some(template("Target")))
        .unwrap();
    let scout = sim
        .entities()
        .find(|&id| sim.template(id) == Some(template("Scout")))
        .unwrap();
    let mut budget = 100_000;
    assert_eq!(sim.visible_to(HouseId(0), target, &mut budget), Ok(true));
    sim.step(&[]).unwrap();
    assert!(
        sim.entities()
            .any(|id| sim.template(id) == Some(template("Torpedo")))
    );
    sim.step(&[Command::Despawn { entity: scout }]).unwrap();
    assert_eq!(sim.visible_to(HouseId(0), target, &mut budget), Ok(false));
    sim.step(&[Command::Move {
        house: HouseId(1),
        entities: vec![target],
        target: cell(7, 8),
        append: false,
    }])
    .unwrap();
    for _ in 0..60 {
        sim.step(&[]).unwrap();
        if sim.health(target) != Some((100, 100)) {
            break;
        }
    }
    assert_eq!(
        sim.health(target),
        Some((60, 100)),
        "projectile kept tracking a non-hidden target after ordinary vision was lost"
    );
}
