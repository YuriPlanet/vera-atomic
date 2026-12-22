// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const RACK: &str = "
[QueueManager:Local]
Capacity=2
[DataLink:Mount]
OnSourceLost=Detach
RetainQueue=Local
ReuseDelay=4
[Tag:Attached]
";

fn source() -> Box<str> {
    format!(
        "{}{}",
        INI.replace(
            "SpeedPerTick=0.5",
            "SpeedPerTick=0.5\nLaunchDelay=3\nLaunchLink=Mount\nLifetime=15"
        ),
        RACK
    )
    .into_boxed_str()
}

#[test]
fn independent_holds_end_at_release_then_rearm() {
    let (mut sim, owner, target, shot) = setup_ini(&source());
    let fire = |sim: &mut Sim| sim.launch_projectile(owner, target, shot, 1 << 32);
    let q = engine_schema::QueueManagerId(0);
    let a = fire(&mut sim).unwrap();
    sim.step(&[]).unwrap();
    fire(&mut sim).unwrap();
    assert!(fire(&mut sim).is_err());
    set_position(&mut sim, owner, pos(1));
    sim.step(&[]).unwrap();
    assert_eq!(sim.position_slot(a), Some(pos(1)));
    sim.step(&[]).unwrap();
    assert_eq!(sim.retained_places(owner, q), 2);
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.retained_places(owner, q), 2);
    sim.step(&[]).unwrap();
    assert_eq!(sim.retained_places(owner, q), 1);
    fire(&mut sim).unwrap();
    assert!(fire(&mut sim).is_err());
    sim.step(&[]).unwrap();
    assert_eq!(sim.retained_places(owner, q), 1);
}

#[test]
fn source_generation_is_required_until_release_only() {
    for (ticks, kept) in [(2, false), (3, true)] {
        let (mut sim, owner, target, shot) = setup_ini(&source());
        let id = sim.launch_projectile(owner, target, shot, 1 << 32).unwrap();
        for _ in 0..ticks {
            sim.step(&[]).unwrap();
        }
        let template = sim.template_slot(owner).unwrap();
        sim.step(&[
            Command::Despawn {
                entity: sim.registry.id(owner).unwrap(),
            },
            Command::Spawn {
                template,
                house: HouseId(0),
                position: pos(1),
            },
        ])
        .unwrap();
        assert_eq!(sim.is_alive_slot(id), kept);
    }
}

#[test]
fn malformed_reservations_are_rejected() {
    for (old, new) in [
        ("LaunchDelay=3", "LaunchDelay=0"),
        ("LaunchDelay=3", "LaunchDelay=15"),
        ("LaunchLink=Mount", ""),
        ("LaunchLink=Mount", "LaunchLink=Missing"),
        ("OnSourceLost=Detach", "OnSourceLost=Keep"),
        ("RetainQueue=Local", ""),
        ("Mode=Ballistic", "Mode=Ground"),
    ] {
        assert!(
            compile_ini("invalid.ini", &source().replace(old, new)).is_err(),
            "{new}"
        );
    }
}

#[test]
fn rise_coast_then_arrive_once_without_a_second_integrator() {
    let profile = source()
        .replace(
            "SpeedPerTick=0.5",
            "SpeedPerTick=0.1875\nInitialAim=None\nClimbHeight=1\nClimbPitch=0.5\n\
            RestPitch=0.1\nTiltDelay=1\nTurnSpeed=0.04\nThrust=0.01",
        )
        .replace("Lifetime=15", "Lifetime=200");
    let (mut sim, owner, target, shot) = setup_ini(&profile);
    set_position(&mut sim, target, pos(9));
    let launched = sim.launch_projectile(owner, target, shot, 1 << 32).unwrap();
    let mut peak = 0;
    let mut descending = false;
    let mut previous = 0;
    for n in 1..160 {
        sim.step(&[]).unwrap();
        let Some(p) = sim.spatial_pose_slot(launched) else {
            break;
        };
        if n <= 3 {
            assert_eq!(p.position, pos(0));
        }
        let height = p.z.to_bits();
        peak = peak.max(height);
        descending |= height < previous;
        previous = height;
    }
    assert!(peak >= 1 << 32 && descending);
    assert_eq!(
        sim.health(sim.registry.id(target).unwrap()),
        Some((60, 100))
    );
    assert!(!sim.is_alive_slot(launched));
    for (k, v) in [
        ("TiltDelay=1", "TiltDelay=3"),
        ("ClimbPitch=0.5", "ClimbPitch=1.5"),
        ("InitialAim=None", "InitialAim=Full"),
        ("Thrust=0.01", "Thrust=0"),
    ] {
        assert!(
            compile_ini("bad.ini", &profile.replace(k, v)).is_err(),
            "{k}"
        );
    }
}
