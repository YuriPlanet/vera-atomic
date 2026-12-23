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

fn frame_profile(hold: u16, reuse_delay: u32) -> Box<str> {
    let ini = INI.replace(
        "SpeedPerTick=0.5",
        &format!("SpeedPerTick=0.5\nLaunchDelay={hold}\nLaunchLink=Mount\nLifetime=400"),
    );
    format!(
        "{ini}{}",
        RACK.replace("ReuseDelay=4", &format!("ReuseDelay={reuse_delay}"))
    )
    .into_boxed_str()
}

fn collect_releases(sim: &Sim, into: &mut Vec<(EntityId, u64)>) {
    for event in sim.presentation_events() {
        if let crate::PresentationEvent::ProjectileLaunched { projectile, .. } = event {
            into.push((*projectile, sim.frame));
        }
    }
}

fn step_collect(sim: &mut Sim, into: &mut Vec<(EntityId, u64)>, commands: &[Command]) {
    sim.step(commands).unwrap();
    collect_releases(sim, into);
}

fn advance_collect(sim: &mut Sim, frame: u64, into: &mut Vec<(EntityId, u64)>) {
    while sim.frame < frame {
        step_collect(sim, into, &[]);
    }
}

fn fire_tracked(
    sim: &mut Sim,
    owner: SlotHandle,
    target: SlotHandle,
    shot: TemplateId,
) -> (SlotHandle, EntityId) {
    let handle = sim.launch_projectile(owner, target, shot, 1 << 32).unwrap();
    (handle, sim.registry.id(handle).unwrap())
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

    // Exact-frame extension: each released handle moves its own place into an
    // 80-frame cooldown. Reusing the first slot must not touch the second.
    for (second_launch, second_release, second_ready) in
        [(110_u64, 120_u64, 200_u64), (113, 123, 203)]
    {
        let (mut sim, owner, target, shot) = setup_ini(&frame_profile(10, 80));
        sim.set_presentation_enabled(true);
        set_position(&mut sim, target, pos(80));
        let q = engine_schema::QueueManagerId(0);
        let mut releases = Vec::new();
        advance_collect(&mut sim, 90, &mut releases);
        let (first_handle, first_id) = fire_tracked(&mut sim, owner, target, shot);
        advance_collect(&mut sim, 100, &mut releases);
        let _ = first_handle;
        advance_collect(&mut sim, second_launch, &mut releases);
        let (_second_handle, second_id) = fire_tracked(&mut sim, owner, target, shot);
        advance_collect(&mut sim, second_release, &mut releases);
        assert_eq!(
            releases,
            vec![(first_id, 100), (second_id, second_release)],
            "full handles release independently"
        );
        advance_collect(&mut sim, 179, &mut releases);
        assert_eq!(sim.local_queue_free(owner, q), 0, "both slots held");
        advance_collect(&mut sim, 180, &mut releases);
        assert_eq!(sim.local_queue_free(owner, q), 1, "first slot rearmed");
        let (_reused_handle, reused_id) = fire_tracked(&mut sim, owner, target, shot);
        assert_ne!(reused_id, first_id, "reused slot has a fresh handle");
        advance_collect(&mut sim, 189, &mut releases);
        assert_eq!(sim.local_queue_free(owner, q), 0, "rearmed slot reoccupied");
        advance_collect(&mut sim, 190, &mut releases);
        assert_eq!(
            releases.iter().filter(|(id, _)| *id == reused_id).count(),
            1
        );
        advance_collect(&mut sim, second_ready - 1, &mut releases);
        assert_eq!(
            sim.local_queue_free(owner, q),
            0,
            "second slot unavailable before its own R+80"
        );
        step_collect(&mut sim, &mut releases, &[]);
        assert_eq!(sim.frame, second_ready);
        assert_eq!(
            sim.local_queue_free(owner, q),
            1,
            "second slot recovers at R+80 without resetting the reused slot"
        );
    }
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

    // Platform loss between two releases: the released round keeps its own
    // trajectory, the held round expires with its source, and a fresh
    // generation occupying the same slot inherits no reservation or cooldown.
    let q = engine_schema::QueueManagerId(0);
    for (destroy_frame, kept_second) in [(119_u64, false), (120, false), (121, true)] {
        let (mut sim, owner, target, shot) = setup_ini(&frame_profile(10, 80));
        sim.set_presentation_enabled(true);
        set_position(&mut sim, target, pos(80));
        let mut releases = Vec::new();
        advance_collect(&mut sim, 90, &mut releases);
        let (first_handle, first_id) = fire_tracked(&mut sim, owner, target, shot);
        advance_collect(&mut sim, 110, &mut releases);
        let (second_handle, second_id) = fire_tracked(&mut sim, owner, target, shot);
        advance_collect(&mut sim, destroy_frame.saturating_sub(1), &mut releases);
        let template = sim.template_slot(owner).unwrap();
        let old_id = sim.registry.id(owner).unwrap();
        step_collect(
            &mut sim,
            &mut releases,
            &[
                Command::Despawn { entity: old_id },
                Command::Spawn {
                    template,
                    house: HouseId(0),
                    position: pos(1),
                },
            ],
        );
        assert!(sim.is_alive_slot(first_handle), "{destroy_frame}");
        assert_eq!(
            sim.is_alive_slot(second_handle),
            kept_second,
            "{destroy_frame}"
        );
        assert_eq!(
            releases.iter().filter(|(id, _)| *id == second_id).count(),
            usize::from(kept_second),
            "a slot hands off at most once"
        );
        assert_eq!(releases.iter().filter(|(id, _)| *id == first_id).count(), 1);
        let new_source = sim
            .entities()
            .find_map(|id| {
                let handle = sim.registry.get(id)?;
                if sim.template_slot(handle) == Some(template)
                    && sim.owner_slot(handle) == Some(HouseId(0))
                    && id != old_id
                {
                    Some(handle)
                } else {
                    None
                }
            })
            .expect("new generation on reused slot");
        assert_ne!(new_source.slot, 0xffff_ffff);
        assert_eq!(sim.retained_places(new_source, q), 0);
        assert_eq!(sim.local_queue_free(new_source, q), 2);
        let fresh = fire_tracked(&mut sim, new_source, target, shot);
        assert_ne!(fresh.1, first_id);
        assert_ne!(fresh.1, second_id);
        assert_eq!(sim.local_queue_free(new_source, q), 1);
        advance_collect(&mut sim, destroy_frame + 3, &mut releases);
        assert!(sim.is_alive_slot(first_handle));
    }

    // Destroying already-released rounds must not restart either slot's clock.
    let (mut sim, owner, target, shot) = setup_ini(&frame_profile(10, 80));
    sim.set_presentation_enabled(true);
    set_position(&mut sim, target, pos(80));
    let q = engine_schema::QueueManagerId(0);
    let mut releases = Vec::new();
    advance_collect(&mut sim, 90, &mut releases);
    let (first, _) = fire_tracked(&mut sim, owner, target, shot);
    advance_collect(&mut sim, 110, &mut releases);
    let (second, _) = fire_tracked(&mut sim, owner, target, shot);
    advance_collect(&mut sim, 120, &mut releases);
    assert_eq!(releases.len(), 2);
    let first_id = sim.registry.id(first).unwrap();
    let second_id = sim.registry.id(second).unwrap();
    step_collect(
        &mut sim,
        &mut releases,
        &[
            Command::Despawn { entity: first_id },
            Command::Despawn { entity: second_id },
        ],
    );
    advance_collect(&mut sim, 179, &mut releases);
    assert_eq!(sim.local_queue_free(owner, q), 0);
    advance_collect(&mut sim, 180, &mut releases);
    assert_eq!(sim.local_queue_free(owner, q), 1);
    advance_collect(&mut sim, 199, &mut releases);
    assert_eq!(sim.local_queue_free(owner, q), 1);
    advance_collect(&mut sim, 200, &mut releases);
    assert_eq!(sim.local_queue_free(owner, q), 2);

    // Same-frame order: once the release has been committed, removing the
    // platform in that same logical frame leaves the round independent and
    // gives a replacement generation a clean queue.
    let (mut sim, owner, target, shot) = setup_ini(&frame_profile(10, 80));
    sim.set_presentation_enabled(true);
    set_position(&mut sim, target, pos(80));
    let mut releases = Vec::new();
    advance_collect(&mut sim, 90, &mut releases);
    let (first, first_id) = fire_tracked(&mut sim, owner, target, shot);
    advance_collect(&mut sim, 110, &mut releases);
    let (second, second_id) = fire_tracked(&mut sim, owner, target, shot);
    advance_collect(&mut sim, 120, &mut releases);
    assert_eq!(releases, vec![(first_id, 100), (second_id, 120)]);
    let template = sim.template_slot(owner).unwrap();
    let old_id = sim.registry.id(owner).unwrap();
    sim.destroy_entity_with_refund::<false>(owner, false);
    assert_eq!(sim.frame, 120);
    assert!(sim.is_alive_slot(first));
    assert!(sim.is_alive_slot(second));
    let new_source = sim.entities().find_map(|id| {
        let handle = sim.registry.get(id)?;
        (sim.template_slot(handle) == Some(template) && id != old_id).then_some(handle)
    });
    assert!(
        new_source.is_none(),
        "source slot retired on the same frame"
    );
    assert_eq!(sim.retained_places(owner, q), 0);
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: pos(1),
    }])
    .unwrap();
    let new_source = sim
        .entities()
        .find_map(|id| {
            let handle = sim.registry.get(id)?;
            (sim.template_slot(handle) == Some(template) && id != old_id).then_some(handle)
        })
        .unwrap();
    assert_eq!(sim.retained_places(new_source, q), 0);
    assert_eq!(sim.local_queue_free(new_source, q), 2);
}

#[test]
fn held_rise_is_a_vertical_offset_not_a_pitch_rotation() {
    let profile = source()
        .replace(
            "LaunchDelay=3",
            "LaunchDelay=10\nInitialAim=None\nClimbHeight=3\nClimbPitch=1\n\
             RestPitch=1\nTiltDelay=2\nRaiseRate=0.00390625\nTurnSpeed=0.04\nThrust=0.01",
        )
        .replace("Lifetime=15", "Lifetime=400");
    let (mut sim, owner, target, shot) = setup_ini(&profile);
    set_position(&mut sim, target, pos(80));
    let id = sim.launch_projectile(owner, target, shot, 1 << 32).unwrap();
    let id_entity = sim.registry.id(id).unwrap();
    let start = sim.spatial_pose_slot(id).unwrap();
    for age in 1..=2 {
        sim.step(&[]).unwrap();
        let pose = sim.spatial_pose_slot(id).unwrap();
        assert_eq!(pose.position, start.position, "wait age {age}");
        assert_eq!(pose.z, start.z, "wait age {age}");
        let direction = sim.held_direction(id_entity).unwrap();
        assert_eq!(direction[2], 1_i64 << 32, "vertical held pitch");
    }
    for age in 1..=8 {
        sim.step(&[]).unwrap();
        let pose = sim.spatial_pose_slot(id).unwrap();
        assert_eq!(pose.position, start.position, "rise age {age}");
        assert_eq!(
            pose.z.to_bits() - start.z.to_bits(),
            i64::from(age) << 24,
            "one lepton per frame"
        );
        let direction = sim.held_direction(id_entity).unwrap();
        assert_eq!(direction[2], 1_i64 << 32, "rise is not rotation");
    }
    for (old, new) in [
        ("RaiseRate=0.00390625", "RaiseRate=-0.00390625"),
        ("RaiseRate=0.00390625", "RaiseRate=17"),
        ("TiltDelay=2", "TiltDelay=10"),
    ] {
        assert!(
            compile_ini("bad-rise.ini", &profile.replace(old, new)).is_err(),
            "{new}"
        );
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
