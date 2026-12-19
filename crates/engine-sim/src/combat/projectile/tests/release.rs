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

fn source() -> String {
    format!(
        "{}{}",
        INI.replace(
            "Speed=32",
            "Speed=32\nLaunchDelay=3\nLaunchLink=Mount\nLifetime=15"
        ),
        RACK
    )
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
