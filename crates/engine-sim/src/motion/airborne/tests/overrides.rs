// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn advance_body(sim: &mut Sim, derived: &mut usize, fused: &mut bool) {
    let mut budget = VECTOR_COLLISION_BUDGET;
    sim.advance_vector_bodies::<false>(MotionPhase::Body, derived, fused, &mut budget, &mut false);
}

#[test]
fn missing_profile_leaves_original_occupancy_intact() {
    let ini = RULES.replace("1,0,2,0,Throw", "1,0,2,0");
    let (mut sim, source, unit, _, _) = setup(&ini, false);
    let slot = sim.registry.get(unit).unwrap();
    kick(&mut sim, source, unit);
    assert!(sim.movement.has_anchor(slot));
    assert_eq!(sim.spatial_pose(unit).unwrap().layer, Layer::Ground);
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::InvalidImpulse)
    );
}

#[test]
fn active_status_override_supplies_vector_parameters() {
    let ini = RULES
        .replace(
            "Events=Kick,Landed,Blocked",
            "Statuses=Lift\nEvents=Kick,Landed,Blocked",
        )
        .replace("1,0,2,0,Throw", "1,0,2,0")
        + "[Status:Lift]\nOverrideLocomotor=Throw\n";
    let (mut sim, source, unit, _, _) = setup(&ini, false);
    kick(&mut sim, source, unit);
    assert_eq!(sim.spatial_pose(unit).unwrap().layer, Layer::Air);
}

#[test]
fn removed_midair_override_restores_original_launch_controller() {
    let ini = RULES
        .replace(
            "Events=Kick,Landed,Blocked",
            "Statuses=A\nEvents=Kick,Landed,Blocked,Switch,Reset",
        )
        .replace("1,0,2,0,Throw", "1,0,2,0")
        + "[Status:A]\nOverrideLocomotor=Throw\n\
           [Locomotor:NoGravity]\nMode=Ballistic\nSpeedPerTick=1.5625\nGravity=0\nLifetime=30\n\
           [Status:B]\nOverrideLocomotor=NoGravity\n\
           [Event:Switch]\nEvent=OnEnterContainer\nEffect=Eff_RemoveStatus(Self,A),Eff_ApplyStatus(Self,B)\n\
           [Event:Reset]\nEvent=OnExitContainer\nEffect=Eff_RemoveStatus(Self,B)\n";
    let (mut sim, source, unit, _, _) = setup(&ini, false);
    kick(&mut sim, source, unit);
    sim.step(&[]).unwrap();
    trigger(&mut sim, source, unit, Bucket::EnterContainer);
    sim.step(&[]).unwrap();
    trigger(&mut sim, source, unit, Bucket::ExitContainer);
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.spatial_pose(unit).unwrap().z.to_bits(), 1_i64 << 32);
}

#[test]
fn merged_impulse_cancels_existing_velocity_before_saturating() {
    let ini = RULES.replace("1,0,2,0,Throw", "-1500000000,0,2,0,Throw")
        .replace("Eff_AddCounter(Self,Land,1)", "Eff_ApplyImpulse(Self,Source,1500000000,0,0,0,Throw),Eff_ApplyImpulse(Self,Source,1500000000,0,0,0,Throw)");
    let (mut sim, source, unit, _, _) = setup(&ini, false);
    kick(&mut sim, source, unit);
    trigger(&mut sim, source, unit, Bucket::Landed);
    let entity = sim.registry.get(unit).unwrap();
    assert_eq!(
        sim.entities
            .vector_bodies
            .get(entity.slot)
            .unwrap()
            .motion
            .velocity
            .x,
        1_500_000_000_i64 << 32
    );
}

#[test]
fn override_cache_is_cleared_on_entity_slot_reuse() {
    let ini = RULES.replace(
        "Events=Kick,Landed,Blocked",
        "Statuses=Lift\nEvents=Kick,Landed,Blocked",
    ) + "[Status:Lift]\nOverrideLocomotor=Throw\n";
    let (mut sim, source, unit, _, _) = setup(&ini, false);
    let old = sim.registry.get(unit).unwrap();
    assert!(sim.entities.statuses.locomotor(old).unwrap().is_some());
    let source_template = sim.template(source).unwrap();
    let position = sim.position(unit).unwrap();
    sim.step(&[
        Command::Despawn { entity: unit },
        Command::Spawn {
            template: source_template,
            house: HouseId(0),
            position,
        },
    ])
    .unwrap();
    let replacement = sim
        .slot_handles()
        .find(|entity| entity.slot == old.slot)
        .unwrap();
    assert_ne!(replacement.generation, old.generation);
    assert_eq!(sim.entities.statuses.locomotor(replacement), Ok(None));
}

#[test]
fn impulses_merge_independently_of_event_names_and_conflicting_profiles_reject() {
    let ini = RULES.replace(
        "Events=Kick,Landed,Blocked",
        "Events=Kick,Other,Landed,Blocked",
    ) + "[Event:Other]\nEvent=OnFire\nEffect=Eff_ApplyImpulse(Self,Source,-0.25,0,0,0,Throw)\n";
    let renamed = ini.replace("Kick", "ZKick").replace("Other", "AOther");
    let mut result = Vec::new();
    for text in [&ini, &renamed] {
        let (mut sim, source, unit, _, _) = setup(text, false);
        kick(&mut sim, source, unit);
        let handle = sim.registry.get(unit).unwrap();
        result.push(
            sim.entities
                .vector_bodies
                .get(handle.slot)
                .unwrap()
                .motion
                .velocity,
        );
    }
    assert_eq!(result[0], result[1]);
    assert_eq!(result[0].x, 3_i64 << 30);

    let conflict = ini.replace("-0.25,0,0,0,Throw", "-0.25,0,0,0,Throw2")
        + "[Locomotor:Throw2]\nMode=Ballistic\nSpeedPerTick=1.5625\nGravity=0.5\nLifetime=30\n";
    let (mut sim, source, unit, _, _) = setup(&conflict, false);
    let handle = sim.registry.get(unit).unwrap();
    kick(&mut sim, source, unit);
    assert!(sim.movement.has_anchor(handle));
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::ConflictingImpulseProfiles)
    );
}

#[test]
fn ground_status_gain_and_loss_change_movement_speed() {
    let ini = RULES
        .replace(
            "Mode=Ground\nSpeedPerTick=0.5",
            "Mode=Ground\nSpeedPerTick=0.25",
        )
        .replace(
            "Eff_ApplyImpulse(Self,Source,1,0,2,0,Throw)",
            "Eff_ApplyStatus(Self,Boost)",
        )
        .replace(
            "Eff_AddCounter(Self,Land,1)",
            "Eff_RemoveStatus(Self,Boost)",
        )
        + "[Locomotor:Fast]\nMode=Ground\nSpeedPerTick=0.5\n[Status:Boost]\nOverrideLocomotor=Fast\n";
    let (mut sim, source, unit, _, _) = setup(&ini, false);
    kick(&mut sim, source, unit);
    let before = sim.position(unit).unwrap().x.to_bits();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![unit],
        target: CellCoord { x: 8, y: 5 },
        append: false,
    }])
    .unwrap();
    let fast = sim.position(unit).unwrap().x.to_bits();
    assert_eq!(fast - before, 1_i64 << 31);
    let handle = sim.registry.get(unit).unwrap();
    sim.drain::<false>(
        Event {
            bucket: Some(Bucket::Landed),
            subject: SlotTarget::Entity(handle),
            source: None,
            caster_house: Some(HouseId(0)),
            target: None,
            target_cell: None,
            target_surface: None,
            depth: 0,
            sequence_parent: None,
        },
        &[],
        &mut 0,
        &mut false,
    );
    sim.step(&[]).unwrap();
    assert_eq!(sim.position(unit).unwrap().x.to_bits() - fast, 1_i64 << 30);
}

#[test]
fn landing_at_timeout_is_exclusive_and_survives_fuse() {
    let ini = RULES
        .replace("Lifetime=30", "Lifetime=3")
        .replace(
            "Events=Kick,Landed,Blocked",
            "Events=Kick,Landed,Blocked,Timeout",
        )
        .replace("Eff_AddCounter(Self,Land,1)", "Eff_SetCounter(Self,Land,1)")
        + "[Event:Timeout]\nEvent=OnMotionTimeout\nEffect=Eff_AddCounter(Self,Land,2)\n";
    let (mut sim, source, unit, landed, _) = setup(&ini, false);
    kick(&mut sim, source, unit);
    let handle = sim.registry.get(unit).unwrap();
    for _ in 0..3 {
        sim.frame += 1;
        advance_body(&mut sim, &mut 0, &mut true);
    }
    assert_eq!(sim.spatial_pose(unit).unwrap().layer, Layer::Ground);
    assert!(sim.entities.vector_events.get(handle.slot).is_some());
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), landed), Some(0));
    advance_body(&mut sim, &mut 0, &mut false);
    // Landing and timeout coincide; only the landing root may start.
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), landed), Some(1));
    assert!(sim.entities.vector_events.get(handle.slot).is_none());
}

#[test]
fn timeout_freezes_airborne_motion_until_another_explicit_impulse() {
    let ini = RULES
        .replace("Lifetime=30", "Lifetime=3")
        .replace("1,0,2,0,Throw", "1,0,4,0,Throw")
        .replace(
            "Events=Kick,Landed,Blocked",
            "Events=Kick,Landed,Blocked,Timeout",
        )
        + "[Event:Timeout]\nEvent=OnMotionTimeout\nEffect=Eff_AddCounter(Self,Land,2)\n";
    let (mut sim, source, unit, landed, _) = setup(&ini, false);
    kick(&mut sim, source, unit);
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    let pose = sim.spatial_pose(unit).unwrap();
    assert_eq!(pose.layer, Layer::Air);
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), landed), Some(2));
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.spatial_pose(unit), Some(pose));
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), landed), Some(2));
}

#[test]
fn blocked_timeout_can_later_restore_safe_ground_occupancy() {
    let ini = RULES
        .replace("Lifetime=30", "Lifetime=5")
        .replace("1,0,2,0,Throw", "2,0,2,0,Throw")
        .replace(
            "Events=Kick,Landed,Blocked",
            "Events=Kick,Landed,Blocked,Timeout",
        )
        + "[Locomotor:Amphibious]\nMode=Ground\nSpeedPerTick=0.5\nSurfaces=Ground|Water\n\
           [Status:Amphibious]\nOverrideLocomotor=Amphibious\n\
           [Event:Timeout]\nEvent=OnMotionTimeout\nEffect=Eff_ApplyStatus(Self,Amphibious)\n";
    let (mut sim, source, unit, landed, blocked) = setup(&ini, true);
    kick(&mut sim, source, unit);
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    let slot = sim.registry.get(unit).unwrap();
    assert_eq!(sim.spatial_pose(unit).unwrap().layer, Layer::Air);
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), blocked), Some(1));
    sim.step(&[]).unwrap();
    assert_eq!(sim.spatial_pose(unit).unwrap().layer, Layer::Ground);
    assert_eq!(
        sim.movement
            .occupant(sim.position(unit).unwrap().cell_floor()),
        Some(slot)
    );
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), landed), Some(1));
}

#[test]
fn fused_blocked_notification_is_delivered_once_after_recovery() {
    let ini = RULES.replace("1,0,2,0,Throw", "2,0,2,0,Throw");
    let (mut sim, source, unit, _, blocked) = setup(&ini, true);
    kick(&mut sim, source, unit);
    for _ in 0..6 {
        sim.frame += 1;
        advance_body(&mut sim, &mut 0, &mut true);
    }
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), blocked), Some(0));
    advance_body(&mut sim, &mut 0, &mut false);
    advance_body(&mut sim, &mut 0, &mut false);
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), blocked), Some(1));
    assert_eq!(sim.spatial_pose(unit).unwrap().layer, Layer::Air);
}

#[test]
fn started_root_that_exhausts_budget_is_not_retried() {
    let (mut sim, source, unit, landed, _) = setup(RULES, false);
    kick(&mut sim, source, unit);
    for _ in 0..5 {
        sim.frame += 1;
        advance_body(&mut sim, &mut 0, &mut true);
    }
    let handle = sim.registry.get(unit).unwrap();
    assert!(sim.entities.vector_events.get(handle.slot).is_some());
    let mut derived = MAX_FRAME_DERIVED_EVENTS;
    let mut fused = false;
    advance_body(&mut sim, &mut derived, &mut fused);
    assert!(fused);
    assert!(sim.entities.vector_events.get(handle.slot).is_none());
    advance_body(&mut sim, &mut 0, &mut false);
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), landed), Some(0));
}

#[test]
fn conflicting_ground_overrides_pause_then_resume_without_losing_occupancy() {
    let ini = RULES
        .replace(
            "Eff_ApplyImpulse(Self,Source,1,0,2,0,Throw)",
            "Eff_ApplyStatus(Self,Boost)",
        )
        .replace("Eff_AddCounter(Self,Land,1)", "Eff_ApplyStatus(Self,Slow)")
        .replace(
            "Eff_AddCounter(Self,Blocked,1)",
            "Eff_RemoveStatus(Self,Slow)",
        )
        + "[Locomotor:Fast]\nMode=Ground\nSpeedPerTick=0.5\n[Locomotor:Slow]\nMode=Ground\nSpeedPerTick=0.25\n[Status:Boost]\nOverrideLocomotor=Fast\n[Status:Slow]\nOverrideLocomotor=Slow\n";
    let (mut sim, source, unit, _, _) = setup(&ini, false);
    kick(&mut sim, source, unit);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![unit],
        target: CellCoord { x: 8, y: 5 },
        append: false,
    }])
    .unwrap();
    let handle = sim.registry.get(unit).unwrap();
    let event = |bucket| Event {
        bucket: Some(bucket),
        subject: SlotTarget::Entity(handle),
        source: None,
        caster_house: Some(HouseId(0)),
        target: None,
        target_cell: None,
        target_surface: None,
        depth: 0,
        sequence_parent: None,
    };
    sim.drain::<false>(event(Bucket::Landed), &[], &mut 0, &mut false);
    let paused = sim.position(unit).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.position(unit), Some(paused));
    assert!(sim.movement.has_anchor(handle));
    sim.drain::<false>(event(Bucket::LandingBlocked), &[], &mut 0, &mut false);
    for _ in 0..10 {
        sim.step(&[]).unwrap();
        if sim.position(unit).unwrap().x > paused.x {
            break;
        }
    }
    assert!(sim.position(unit).unwrap().x > paused.x);
}

#[test]
fn status_takeoff_waits_for_a_deferred_landed_root() {
    let ini = RULES.replace(
        "Events=Kick,Landed,Blocked",
        "Counters=Switch\nEvents=Kick,Landed,Blocked,Takeoff",
    ) + "[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
         [Locomotor:Fly]\nMode=Flight\nSpeedPerTick=0.5\nPreferredHeight=2\nLiftRate=0.5\n\
         [Status:Fly]\nOverrideLocomotor=Fly\n\
         [Event:Takeoff]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_ApplyStatus(Self,Fly)\n";
    let switch = engine_schema::compile_ini("deferred.ini", &ini)
        .unwrap()
        .symbols
        .counter("Switch")
        .unwrap();
    let (mut sim, source, unit, landed, _) = setup(&ini, false);
    let handle = sim.registry.get(unit).unwrap();
    kick(&mut sim, source, unit);
    for _ in 0..5 {
        sim.frame += 1;
        advance_body(&mut sim, &mut 0, &mut true);
    }
    assert_eq!(sim.spatial_pose(unit).unwrap().layer, Layer::Ground);
    assert!(sim.air_event_pending(handle, 0));
    sim.drain::<false>(
        Event::counter(SlotTarget::Entity(handle), switch, 0),
        &[],
        &mut 0,
        &mut false,
    );
    assert_eq!(sim.spatial_pose(unit).unwrap().layer, Layer::Ground);
    assert!(sim.air_event_pending(handle, 0));
    advance_body(&mut sim, &mut 0, &mut false);
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), landed), Some(1));
    sim.step(&[]).unwrap();
    assert_eq!(sim.spatial_pose(unit).unwrap().layer, Layer::Air);
}

#[test]
fn pending_timeout_survives_repeated_fuses_before_new_profile_rearms() {
    let ini = RULES
        .replace("Gravity=1\nLifetime=30", "Gravity=0\nLifetime=2")
        .replace("1,0,2,0,Throw", "0,0,1,0")
        .replace(
            "Events=Kick,Landed,Blocked",
            "Statuses=Armed\nCounters=Switch,Timeouts\nEvents=Kick,Landed,Blocked,Switch,Timeout",
        )
        + "[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
           [Counter:Timeouts]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
           [Status:Armed]\nOverrideLocomotor=Throw\n\
           [Locomotor:Fly]\nMode=Flight\nSpeedPerTick=0.5\nPreferredHeight=2\nLiftRate=0.5\nLifetime=2\n\
           [Status:Fly]\nOverrideLocomotor=Fly\n\
           [Event:Switch]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_RemoveStatus(Self,Armed),Eff_ApplyStatus(Self,Fly)\n\
           [Event:Timeout]\nEvent=OnMotionTimeout\nEffect=Eff_AddCounter(Self,Timeouts,1)\n";
    let compiled = engine_schema::compile_ini("deferred-timeout.ini", &ini).unwrap();
    let switch = compiled.symbols.counter("Switch").unwrap();
    let timeouts = compiled.symbols.counter("Timeouts").unwrap();
    let (mut sim, source, unit, _, _) = setup(&ini, false);
    let handle = sim.registry.get(unit).unwrap();
    kick(&mut sim, source, unit);
    for _ in 0..2 {
        sim.frame += 1;
        advance_body(&mut sim, &mut 0, &mut true);
    }
    assert!(sim.air_event_pending(handle, 2));
    sim.drain::<false>(
        Event::counter(SlotTarget::Entity(handle), switch, 0),
        &[],
        &mut 0,
        &mut false,
    );
    let paused = sim.spatial_pose(unit).unwrap();
    for _ in 0..4 {
        sim.frame += 1;
        advance_body(&mut sim, &mut 0, &mut true);
        assert_eq!(sim.spatial_pose(unit), Some(paused));
        assert!(sim.air_event_pending(handle, 2));
        assert_eq!(sim.counter(ScopeTarget::Entity(unit), timeouts), Some(0));
    }
    advance_body(&mut sim, &mut 0, &mut false);
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), timeouts), Some(1));
    for _ in 0..5 {
        sim.step(&[]).unwrap();
        if sim.counter(ScopeTarget::Entity(unit), timeouts) == Some(2) {
            break;
        }
    }
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), timeouts), Some(2));
}

#[test]
fn blocked_and_timeout_notifications_precede_rearming_after_repeated_fuses() {
    let ini = RULES
        .replace("Lifetime=30", "Lifetime=3")
        .replace("1,0,2,0,Throw", "4,0,2,0")
        .replace(
            "Events=Kick,Landed,Blocked",
            "Statuses=Armed\nCounters=Switch\nEvents=Kick,Landed,Blocked,Switch,Timeout",
        )
        + "[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
           [Status:Armed]\nOverrideLocomotor=Throw\n\
           [Locomotor:Fly]\nMode=Flight\nSpeedPerTick=0.5\nPreferredHeight=2\nLiftRate=0.5\n\
           [Status:Fly]\nOverrideLocomotor=Fly\n\
           [Event:Switch]\nEvent=OnCounterChanged(Switch)\nEffect=Eff_RemoveStatus(Self,Armed),Eff_ApplyStatus(Self,Fly)\n\
           [Event:Timeout]\nEvent=OnMotionTimeout\nCondition=Cond_ValueGT(Counter(Self,Blocked),0)\nEffect=Eff_AddCounter(Self,Land,3)\n";
    let switch = engine_schema::compile_ini("deferred-blocked.ini", &ini)
        .unwrap()
        .symbols
        .counter("Switch")
        .unwrap();
    let (mut sim, source, unit, landed, blocked) = setup(&ini, true);
    let handle = sim.registry.get(unit).unwrap();
    kick(&mut sim, source, unit);
    for _ in 0..3 {
        sim.frame += 1;
        advance_body(&mut sim, &mut 0, &mut true);
    }
    assert!(
        sim.air_event_pending(handle, 1),
        "pose={:?} timeout={}",
        sim.spatial_pose(unit),
        sim.air_event_pending(handle, 2)
    );
    assert!(sim.air_event_pending(handle, 2));
    sim.drain::<false>(
        Event::counter(SlotTarget::Entity(handle), switch, 0),
        &[],
        &mut 0,
        &mut false,
    );
    for _ in 0..3 {
        sim.frame += 1;
        advance_body(&mut sim, &mut 0, &mut true);
        assert!(sim.air_event_pending(handle, 1));
        assert!(sim.air_event_pending(handle, 2));
    }
    advance_body(&mut sim, &mut 0, &mut false);
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), blocked), Some(1));
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), landed), Some(3));
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), blocked), Some(1));
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), landed), Some(3));
}
