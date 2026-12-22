// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn arc_height_and_time_are_ini_driven() {
    let (mut sim, source, target, shot) = setup_with("Arc.Height=2\nArc.Frames=4");
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let id = sim.registry.id(projectile).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.projectile_altitude(id).unwrap().to_bits(), 3_i64 << 31);
    sim.step(&[]).unwrap();
    assert_eq!(sim.position(id), Some(pos(1)));
    assert_eq!(sim.projectile_altitude(id), Some(SimFixed::from_int(2)));
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.entities.health.get(target.slot), Some(&60));
    assert!(!sim.is_alive(id));
}

#[test]
fn guided_turns_toward_moving_target_with_limit() {
    let (mut sim, source, target, shot) =
        setup_with("GuidedSteer.Speed=32\nGuidedSteer.SteeringGain=0.25\nLifetime=200");
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    set_position(
        &mut sim,
        target,
        Position {
            x: SimFixed::from_int(2),
            y: SimFixed::from_int(2),
        },
    );
    sim.step(&[]).unwrap();
    let flight = sim.entities.vector_bodies.get(projectile.slot).unwrap();
    assert!(flight.motion.facing.x < 1_i64 << 32);
    assert!(flight.motion.facing.y > 0 && flight.motion.facing.y < (1_i64 << 31));
    for _ in 0..199 {
        if !sim.is_alive_slot(projectile) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.entities.health.get(target.slot), Some(&60));
}

#[test]
fn diagonal_flights_keep_euclidean_speed_and_reach_the_target() {
    for profile in [
        "Linear.Speed=64",
        "GuidedSteer.Speed=64\nGuidedSteer.SteeringGain=1",
        "Raise.Height=2\nRaise.Speed=64",
    ] {
        let (mut sim, source, target, shot) = setup_with(profile);
        set_position(
            &mut sim,
            target,
            Position {
                x: SimFixed::from_int(2),
                y: SimFixed::from_int(2),
            },
        );
        let projectile = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        let mut previous = sim.position_slot(projectile).unwrap();
        for _ in 0..16 {
            sim.step(&[]).unwrap();
            let Some(next) = sim.position_slot(projectile) else {
                break;
            };
            let dx = i128::from(next.x.to_bits()) - i128::from(previous.x.to_bits());
            let dy = i128::from(next.y.to_bits()) - i128::from(previous.y.to_bits());
            assert!(dx * dx + dy * dy <= (1_i128 << 64), "{profile}");
            previous = next;
        }
        assert!(!sim.is_alive_slot(projectile), "{profile}");
        assert_eq!(sim.entities.health.get(target.slot), Some(&60), "{profile}");
    }
}

#[test]
fn guided_flight_with_minimum_turn_rate_lands_on_a_forward_target() {
    let profile = "GuidedSteer.Speed=64\nGuidedSteer.SteeringGain=0.0000000003";
    let (mut sim, source, target, shot) = setup_with(profile);
    set_position(
        &mut sim,
        target,
        Position {
            x: SimFixed::from_int(1),
            y: SimFixed::from_int(2),
        },
    );
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive_slot(projectile));
    assert_eq!(sim.entities.health.get(target.slot), Some(&60));
}

#[test]
fn vertical_approaches_then_descends_while_raise_lifts_before_cruise() {
    for (profile, first_x) in [("Vertical", 255_i64 << 24), ("Raise", 0)] {
        let config = format!("{profile}.Height=2\n{profile}.Speed=64");
        let (mut sim, source, target, shot) = setup_with(&config);
        let projectile = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        let id = sim.registry.id(projectile).unwrap();
        sim.step(&[]).unwrap();
        assert_eq!(
            sim.position(id),
            Some(Position {
                x: SimFixed::from_bits(first_x),
                y: SimFixed::from_int(0),
            })
        );
        assert_eq!(
            sim.projectile_altitude(id),
            Some(SimFixed::from_bits(255_i64 << 24))
        );
        for _ in 0..12 {
            if !sim.is_alive(id) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert!(!sim.is_alive(id));
        assert_eq!(sim.entities.health.get(target.slot), Some(&60));
    }
}

#[test]
fn seeded_scatter_is_reproducible_and_changes_aim() {
    let (mut a, source, target, shot) = setup_with("SpeedPerTick=0.5\nScatter=1");
    let (mut b, source_b, target_b, shot_b) = setup_with("SpeedPerTick=0.5\nScatter=1");
    let first = a
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let same = b
        .launch_projectile(source_b, target_b, shot_b, 1_i64 << 32)
        .unwrap();
    let second = a
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let flight = a
        .entities
        .vector_bodies
        .get(first.slot)
        .unwrap()
        .point_guidance()
        .unwrap();
    let copied = b
        .entities
        .vector_bodies
        .get(same.slot)
        .unwrap()
        .point_guidance()
        .unwrap();
    assert_eq!(flight.aim, copied.aim);
    assert_ne!(
        flight.aim,
        a.entities
            .vector_bodies
            .get(second.slot)
            .unwrap()
            .point_guidance()
            .unwrap()
            .aim
    );
    assert!((flight.aim.x.to_bits() - pos(2).x.to_bits()).abs() <= 1_i64 << 32);
    assert!(flight.aim.y.to_bits().abs() <= 1_i64 << 32);
}

#[test]
fn lifetime_expires_without_emitting_impact() {
    let (mut sim, source, target, shot) = setup_with("SpeedPerTick=0.5\nLifetime=2");
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert!(!sim.is_alive_slot(projectile));
    assert_eq!(sim.entities.health.get(target.slot), Some(&100));
}

#[test]
fn reach_and_timeout_are_exclusive_even_when_the_projectile_survives() {
    let ini = format!(
        "[Counter:ReachCount]\nScope=Global\nMin=0\nMax=5\nInitial=0\n[Counter:TimeoutCount]\nScope=Global\nMin=0\nMax=5\nInitial=0\n{}",
        INI.replace("SpeedPerTick=0.5", "SpeedPerTick=0.5\nLifetime=5")
            .replace(
                "Eff_DealDamage(Target,40),Eff_DestroyEntity(Self)",
                "Eff_AddCounter(Global,ReachCount,1)"
            )
            .replace(
                "Event=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)",
                "Event=OnMotionTimeout\nEffect=Eff_AddCounter(Global,TimeoutCount,1)"
            )
    );
    let compiled = compile_ini("exclusive.ini", &ini).unwrap();
    let reach = compiled.symbols.counter("ReachCount").unwrap();
    let timeout = compiled.symbols.counter("TimeoutCount").unwrap();
    let (mut sim, source, target, shot) = setup_ini(&ini);
    let projectile = sim
        .launch_projectile(source, target, shot, 1 << 32)
        .unwrap();
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.is_alive_slot(projectile));
    assert_eq!(sim.counter(ScopeTarget::Global, reach), Some(1));
    assert_eq!(sim.counter(ScopeTarget::Global, timeout), Some(0));
}

#[test]
fn off_axis_launch_passes_beside_target_and_times_out() {
    let ini = format!(
        "[Counter:TimeoutCount]\nScope=Global\nMin=0\nMax=5\nInitial=0\n{}",
        INI.replace("SpeedPerTick=0.5", "SpeedPerTick=0.5\nLifetime=2\nInitialAim=None\nLaunchVelocity=Vector3(2,1,0)")
            .replace("Event=OnMotionTimeout\nEffect=Eff_DestroyEntity(Self)", "Event=OnMotionTimeout\nEffect=Eff_AddCounter(Global,TimeoutCount,1),Eff_DestroyEntity(Self)")
    );
    let compiled = compile_ini("miss.ini", &ini).unwrap();
    let timeout = compiled.symbols.counter("TimeoutCount").unwrap();
    let (mut sim, source, target, shot) = setup_ini(&ini);
    set_position(
        &mut sim,
        target,
        Position {
            x: SimFixed::from_int(1),
            y: SimFixed::from_int(1),
        },
    );
    let projectile = sim
        .launch_projectile(source, target, shot, 1 << 32)
        .unwrap();
    sim.step(&[]).unwrap();
    assert!(sim.is_alive_slot(projectile));
    assert_eq!(sim.entities.health.get(target.slot), Some(&100));
    sim.step(&[]).unwrap();
    assert!(!sim.is_alive_slot(projectile));
    assert_eq!(sim.entities.health.get(target.slot), Some(&100));
    assert_eq!(sim.counter(ScopeTarget::Global, timeout), Some(1));
}

#[test]
fn vertical_diagonal_horizontal_step_respects_euclidean_speed() {
    let (mut sim, source, target, shot) = setup_with("Vertical.Height=2\nVertical.Speed=64");
    set_position(
        &mut sim,
        target,
        Position {
            x: SimFixed::from_int(2),
            y: SimFixed::from_int(2),
        },
    );
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let before = sim.position_slot(projectile).unwrap();
    sim.step(&[]).unwrap();
    let after = sim.position_slot(projectile).unwrap();
    let dx = i128::from(after.x.to_bits()) - i128::from(before.x.to_bits());
    let dy = i128::from(after.y.to_bits()) - i128::from(before.y.to_bits());
    assert!(dx > 0 && dy > 0);
    assert!(dx * dx + dy * dy <= (1_i128 << 32).pow(2));
    for _ in 0..12 {
        if !sim.is_alive_slot(projectile) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive_slot(projectile));
    assert_eq!(sim.entities.health.get(target.slot), Some(&60));
}

#[test]
fn guided_intercept_is_a_single_hit_even_on_the_timeout_frame() {
    let (mut sim, source, target, shot) = setup_with(
        "Guided.Speed=32\nGuided.TurnSpeed=0.125\nReachTolerance=0.5\nPassRadius=1\nExpireOnTargetLoss=yes\nLifetime=3",
    );
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    for _ in 0..2 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.is_alive_slot(projectile));
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive_slot(projectile));
    assert_eq!(sim.entities.health.get(target.slot), Some(&60));
}
