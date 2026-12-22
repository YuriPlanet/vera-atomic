// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn flight_reaches_fixed_aim_and_commits_damage_and_destruction() {
    let (mut sim, source, target, shot) = setup();
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let target_id = sim.registry.id(target).unwrap();
    let first_hash = sim.state_hash();
    sim.step(&[]).unwrap();
    assert_eq!(
        sim.position_slot(projectile).unwrap().x.to_bits(),
        1_i64 << 31
    );
    assert_ne!(sim.state_hash(), first_hash);
    for _ in 0..2 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(target_id), Some((100, 100)));
    sim.step(&[]).unwrap();
    assert_eq!(sim.health(target_id), Some((60, 100)));
    assert!(!sim.is_alive_slot(projectile));
    assert!(sim.entities.vector_bodies.get(projectile.slot).is_none());
}

#[test]
fn arrival_without_explicit_destroy_is_terminal_and_not_repeated() {
    let no_destroy = INI.replace(",Eff_DestroyEntity(Self)", "");
    let failed = format!(
        "[Tag:Never]\n{}",
        INI.replace("Cond_Always", "Cond_HasTag(Self,Never,true)")
    );
    for (ini, hp) in [(no_destroy, 60), (failed, 100)] {
        let (mut sim, source, target, shot) = setup_ini(&ini);
        let projectile = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        for _ in 0..4 {
            sim.step(&[]).unwrap();
        }
        assert!(sim.is_alive_slot(projectile));
        assert_eq!(sim.entities.health.get(target.slot), Some(&hp));
        for _ in 0..4 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.entities.health.get(target.slot), Some(&hp));
        sim.despawn_entity::<false>(projectile);
        let reused = sim
            .launch_projectile(source, target, shot, 1_i64 << 32)
            .unwrap();
        assert_eq!(reused.slot, projectile.slot);
        assert_ne!(reused.generation, projectile.generation);
    }
}

#[test]
fn physical_flight_defers_an_unstarted_arrival_after_event_fuse() {
    let (mut sim, source, target, shot) = setup_with("SpeedPerTick=1");
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let mut derived = 0;
    let mut fused = true;
    sim.advance_vector_bodies::<false>(
        crate::vector_body::MotionPhase::Projectile,
        &mut derived,
        &mut fused,
        &mut 65_536,
        &mut false,
    );
    assert_eq!(sim.position_slot(projectile), Some(pos(1)));
    sim.advance_vector_bodies::<false>(
        crate::vector_body::MotionPhase::Projectile,
        &mut derived,
        &mut fused,
        &mut 65_536,
        &mut false,
    );
    assert!(sim.is_alive_slot(projectile));
    fused = false;
    sim.advance_vector_bodies::<false>(
        crate::vector_body::MotionPhase::Projectile,
        &mut derived,
        &mut fused,
        &mut 65_536,
        &mut false,
    );
    sim.settle_effects::<false>(&mut derived, &mut fused);
    assert!(!sim.is_alive_slot(projectile));
    assert_eq!(sim.entities.health.get(target.slot), Some(&60));
}

#[test]
fn real_frame_fuse_defers_unstarted_arrival_to_next_frame() {
    let ini = format!(
        "{INI}[Counter:C]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n[Entity:Overflow]\nEvents=Increment\n[Event:Increment]\nEvent=OnSpawn\nEffect=Eff_AddCounter(Self,C,1)\n"
    );
    let (mut sim, source, target, shot) =
        setup_ini(&ini.replace("SpeedPerTick=0.5", "SpeedPerTick=1"));
    set_position(&mut sim, target, pos(1));
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let compiled = compile_ini("overflow.ini", &ini).unwrap();
    let overflow = compiled.symbols.template("Overflow").unwrap();
    let command = Command::Spawn {
        template: overflow,
        house: HouseId(0),
        position: pos(0),
    };
    sim.step(&vec![command; MAX_FRAME_DERIVED_EVENTS + 1])
        .unwrap();
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::FrameEventLimit)
    );
    assert!(sim.is_alive_slot(projectile));
    assert_eq!(sim.entities.health.get(target.slot), Some(&100));
    sim.step(&[]).unwrap();
    assert!(!sim.is_alive_slot(projectile));
    assert_eq!(sim.entities.health.get(target.slot), Some(&60));
}

#[test]
fn unstarted_timeout_is_dispatched_after_fuse() {
    let (mut sim, source, target, shot) = setup_with("SpeedPerTick=0.5\nLifetime=2");
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let mut derived = 0;
    let mut fused = true;
    sim.advance_vector_bodies::<false>(
        crate::vector_body::MotionPhase::Projectile,
        &mut derived,
        &mut fused,
        &mut 65_536,
        &mut false,
    );
    sim.advance_vector_bodies::<false>(
        crate::vector_body::MotionPhase::Projectile,
        &mut derived,
        &mut fused,
        &mut 65_536,
        &mut false,
    );
    assert!(sim.is_alive_slot(projectile));
    assert_eq!(sim.entities.health.get(target.slot), Some(&100));
    fused = false;
    sim.advance_vector_bodies::<false>(
        crate::vector_body::MotionPhase::Projectile,
        &mut derived,
        &mut fused,
        &mut 65_536,
        &mut false,
    );
    assert!(!sim.is_alive_slot(projectile));
    assert_eq!(sim.entities.health.get(target.slot), Some(&100));
}

#[test]
fn deferred_arrival_does_not_bind_a_reused_target_slot() {
    let (mut sim, source, target, shot) = setup_with("SpeedPerTick=1");
    set_position(&mut sim, target, pos(1));
    let projectile = sim
        .launch_projectile(source, target, shot, 1 << 32)
        .unwrap();
    let mut derived = 0;
    let mut fused = true;
    sim.advance_vector_bodies::<false>(
        crate::vector_body::MotionPhase::Projectile,
        &mut derived,
        &mut fused,
        &mut 65_536,
        &mut false,
    );
    assert_eq!(
        sim.entities
            .vector_bodies
            .get(projectile.slot)
            .unwrap()
            .impact_target,
        Some(target)
    );
    let template = sim.template_slot(target).unwrap();
    sim.despawn_entity::<false>(target);
    sim.step(&[Command::Spawn {
        template,
        house: HouseId(1),
        position: pos(1),
    }])
    .unwrap();
    let replacement = sim
        .entities()
        .filter_map(|id| sim.registry.get(id))
        .find(|h| h.slot == target.slot)
        .unwrap();
    assert_ne!(replacement.generation, target.generation);
    assert_eq!(sim.entities.health.get(replacement.slot), Some(&100));
    assert!(!sim.is_alive_slot(projectile));
}

#[test]
fn older_deferred_arrival_precedes_new_arrival_even_with_higher_slot() {
    let ini = format!(
        "[Tag:Ready]\n{}[Entity:Early]\nLocomotor=Shell\nEvents=EarlyImpact\n[Event:EarlyImpact]\nEvent=OnReachTarget\nEffect=Eff_SetTag(Global,Ready,true),Eff_DestroyEntity(Self)\n",
        INI.replace("SpeedPerTick=0.5", "SpeedPerTick=1").replace(
            "Condition=Cond_Always",
            "Condition=Cond_HasTag(Global,Ready)"
        )
    );
    let compiled = compile_ini("ordering.ini", &ini).unwrap();
    let early = compiled.symbols.template("Early").unwrap();
    let (mut sim, source, target, late) = setup_ini(&ini);
    let late_entity = sim
        .launch_projectile(source, target, late, 1 << 32)
        .unwrap();
    set_position(&mut sim, source, pos(1));
    let early_entity = sim
        .launch_projectile(source, target, early, 1 << 32)
        .unwrap();
    assert!(early_entity.slot > late_entity.slot);
    let mut derived = 0;
    let mut fused = true;
    sim.advance_vector_bodies::<false>(
        crate::vector_body::MotionPhase::Projectile,
        &mut derived,
        &mut fused,
        &mut 65_536,
        &mut false,
    );
    assert_eq!(sim.entities.health.get(target.slot), Some(&100));
    sim.frame += 1;
    fused = false;
    sim.advance_vector_bodies::<false>(
        crate::vector_body::MotionPhase::Projectile,
        &mut derived,
        &mut fused,
        &mut 65_536,
        &mut false,
    );
    sim.settle_effects::<false>(&mut derived, &mut fused);
    assert!(!sim.is_alive_slot(early_entity));
    assert!(!sim.is_alive_slot(late_entity));
    assert_eq!(sim.entities.health.get(target.slot), Some(&60));
}

#[test]
fn started_arrival_that_fuses_after_damage_is_never_replayed() {
    let ini = format!(
        "[Counter:C]\nScope=Global\nMin=0\nMax=10\nInitial=0\n{}[Effect:Steps]\nSequence=First,Second\n[Effect:First]\nOp=Eff_AddCounter(Global,C,1)\n[Effect:Second]\nOp=Eff_AddCounter(Global,C,1)\n",
        INI.replace("SpeedPerTick=0.5", "SpeedPerTick=1").replace(
            "Eff_DealDamage(Target,40),Eff_DestroyEntity(Self)",
            "Eff_DealDamage(Target,40),Steps"
        )
    );
    let mut observed_partial_commit = false;
    for room in 1..=8 {
        let (mut sim, source, target, shot) = setup_ini(&ini);
        let projectile = sim
            .launch_projectile(source, target, shot, 1 << 32)
            .unwrap();
        let mut derived = 0;
        let mut fused = false;
        sim.advance_vector_bodies::<false>(
            crate::vector_body::MotionPhase::Projectile,
            &mut derived,
            &mut fused,
            &mut 65_536,
            &mut false,
        );
        derived = MAX_FRAME_DERIVED_EVENTS - room;
        sim.advance_vector_bodies::<false>(
            crate::vector_body::MotionPhase::Projectile,
            &mut derived,
            &mut fused,
            &mut 65_536,
            &mut false,
        );
        sim.settle_effects::<false>(&mut derived, &mut fused);
        if fused && sim.entities.health.get(target.slot) == Some(&60) {
            assert!(sim.is_alive_slot(projectile));
            assert!(!sim.vector_event_pending(projectile, crate::events::Bucket::ReachTarget));
            derived = 0;
            fused = false;
            sim.advance_vector_bodies::<false>(
                crate::vector_body::MotionPhase::Projectile,
                &mut derived,
                &mut fused,
                &mut 65_536,
                &mut false,
            );
            sim.settle_effects::<false>(&mut derived, &mut fused);
            assert_eq!(sim.entities.health.get(target.slot), Some(&60));
            observed_partial_commit = true;
            break;
        }
    }
    assert!(
        observed_partial_commit,
        "test must exercise damage committed before fuse"
    );
}

#[test]
fn guided_projectiles_read_the_same_pre_movement_positions() {
    let (mut sim, left, right, shot) =
        setup_with("GuidedSteer.Speed=32\nGuidedSteer.SteeringGain=1");
    let a = sim
        .launch_projectile(left, right, shot, 1_i64 << 32)
        .unwrap();
    let b = sim
        .launch_projectile(right, left, shot, 1_i64 << 32)
        .unwrap();
    sim.entities
        .vector_bodies
        .get_mut(a.slot)
        .unwrap()
        .point_guidance_mut()
        .unwrap()
        .target = Some(b);
    sim.entities
        .vector_bodies
        .get_mut(b.slot)
        .unwrap()
        .point_guidance_mut()
        .unwrap()
        .target = Some(a);
    sim.step(&[]).unwrap();
    assert_eq!(
        sim.entities
            .vector_bodies
            .get(a.slot)
            .unwrap()
            .point_guidance()
            .unwrap()
            .aim,
        pos(2)
    );
    assert_eq!(
        sim.entities
            .vector_bodies
            .get(b.slot)
            .unwrap()
            .point_guidance()
            .unwrap()
            .aim,
        pos(0)
    );
}

#[test]
fn sparse_iteration_order_keeps_hash_and_events_stable_and_reuses_buffer() {
    let (mut a, source_a, target_a, shot_a) = setup();
    let (mut b, source_b, target_b, shot_b) = setup();
    let first_a = a
        .launch_projectile(source_a, target_a, shot_a, 1_i64 << 32)
        .unwrap();
    a.launch_projectile(source_a, target_a, shot_a, 1_i64 << 32)
        .unwrap();
    let first_b = b
        .launch_projectile(source_b, target_b, shot_b, 1_i64 << 32)
        .unwrap();
    b.launch_projectile(source_b, target_b, shot_b, 1_i64 << 32)
        .unwrap();
    assert_eq!(first_a.slot, first_b.slot);
    let flight = b.entities.vector_bodies.remove(first_b.slot).unwrap();
    b.entities.vector_bodies.insert(first_b.slot, flight);
    assert_ne!(
        a.entities.vector_bodies.slots,
        b.entities.vector_bodies.slots
    );
    assert_eq!(a.state_hash(), b.state_hash());
    a.step(&[]).unwrap();
    b.step(&[]).unwrap();
    assert_eq!(a.state_hash(), b.state_hash());
    let buffer = a.vector_scratch.updates.as_ptr();
    assert!(a.vector_scratch.updates.capacity() >= 2);
    a.step(&[]).unwrap();
    b.step(&[]).unwrap();
    assert_eq!(a.vector_scratch.updates.as_ptr(), buffer);
    assert_eq!(a.state_hash(), b.state_hash());
    for _ in 0..2 {
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
        assert_eq!(a.state_hash(), b.state_hash());
    }
}

#[test]
fn destroy_commits_after_modifiers_and_reused_source_has_no_links() {
    let ini = INI.replace(
        "Eff_DealDamage(Target,40),Eff_DestroyEntity(Self)",
        "Eff_DestroyEntity(Self),Eff_SetModifier(Target,Self,WeaponDamage,2)",
    );
    let compiled = compile_ini("destroy.ini", &ini).unwrap();
    let attacker = compiled.symbols.template("Attacker").unwrap();
    let target_template = compiled.symbols.template("Target").unwrap();
    let shot = compiled.symbols.template("Shot").unwrap();
    let mut sim = Sim::new(compiled.rules, 2);
    sim.step(&[
        Command::Spawn {
            template: attacker,
            house: HouseId(0),
            position: pos(0),
        },
        Command::Spawn {
            template: attacker,
            house: HouseId(0),
            position: pos(1),
        },
        Command::Spawn {
            template: target_template,
            house: HouseId(1),
            position: pos(2),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let source = sim.registry.get(ids[0]).unwrap();
    let target = sim.registry.get(ids[2]).unwrap();
    sim.step(&[Command::Despawn { entity: ids[1] }]).unwrap();
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    assert!(projectile.slot < target.slot);
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive_slot(projectile));
    assert_eq!(
        sim.entities
            .modifiers
            .factor(target, engine_schema::ModifierKind::WeaponDamage),
        1_i64 << 32
    );
    let reused = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    assert_eq!(reused.slot, projectile.slot);
    sim.step(&[]).unwrap();
    assert_eq!(
        sim.entities
            .modifiers
            .factor(target, engine_schema::ModifierKind::WeaponDamage),
        1_i64 << 32
    );
    sim.despawn_entity::<false>(reused);
}

#[test]
fn target_reuse_does_not_redirect_a_projectile() {
    let (mut sim, source, target, shot) = setup();
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let target_id = sim.registry.id(target).unwrap();
    let template = sim.template_slot(target).unwrap();
    sim.step(&[
        Command::Despawn { entity: target_id },
        Command::Spawn {
            template,
            house: HouseId(1),
            position: pos(2),
        },
    ])
    .unwrap();
    let replacement = sim
        .entities()
        .find(|&id| sim.template(id) == Some(template))
        .unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(replacement), Some((100, 100)));
    assert!(!sim.is_alive_slot(projectile));
}

#[test]
fn deterministic_state_and_moving_target_miss() {
    let (mut a, source, target, shot) = setup();
    let (mut b, source_b, target_b, shot_b) = setup();
    a.launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    b.launch_projectile(source_b, target_b, shot_b, 1_i64 << 32)
        .unwrap();
    assert_eq!(a.state_hash(), b.state_hash());
    set_position(&mut a, target, pos(3));
    set_position(&mut b, target_b, pos(3));
    for _ in 0..4 {
        a.step(&[]).unwrap();
        b.step(&[]).unwrap();
        assert_eq!(a.state_hash(), b.state_hash());
    }
    assert_eq!(a.entities.health.get(target.slot), Some(&100));
}

#[test]
fn in_flight_aim_participates_in_hash() {
    let (mut sim, source, target, shot) = setup();
    let projectile = sim
        .launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    let before = sim.state_hash();
    sim.entities
        .vector_bodies
        .get_mut(projectile.slot)
        .unwrap()
        .point_guidance_mut()
        .unwrap()
        .aim = pos(3);
    assert_ne!(sim.state_hash(), before);
}

#[test]
fn launch_firepower_participates_in_hash_before_impact() {
    let (mut a, source_a, target_a, shot_a) = setup();
    let (mut b, source_b, target_b, shot_b) = setup();
    a.launch_projectile(source_a, target_a, shot_a, 1_i64 << 32)
        .unwrap();
    b.launch_projectile(source_b, target_b, shot_b, 2_i64 << 32)
        .unwrap();
    assert_ne!(a.state_hash(), b.state_hash());
}

#[test]
fn projectile_does_not_claim_or_release_ground_occupancy() {
    use engine_map::TerrainCell;
    let compiled = compile_ini("projectile.ini", INI).unwrap();
    let attacker = compiled.symbols.template("Attacker").unwrap();
    let target = compiled.symbols.template("Target").unwrap();
    let shot = compiled.symbols.template("Shot").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..3)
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
                alliance: 0
            };
            2
        ],
        map,
    )
    .unwrap();
    let center = |x| Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits(1_i64 << 31),
    };
    sim.step(&[
        Command::Spawn {
            template: attacker,
            house: HouseId(0),
            position: center(0),
        },
        Command::Spawn {
            template: target,
            house: HouseId(1),
            position: center(2),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let source = sim.registry.get(ids[0]).unwrap();
    let target = sim.registry.get(ids[1]).unwrap();
    sim.launch_projectile(source, target, shot, 1_i64 << 32)
        .unwrap();
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.movement.can_spawn(sim.map.as_deref(), center(0)));
    assert!(!sim.movement.can_spawn(sim.map.as_deref(), center(2)));
    assert!(sim.movement.can_spawn(sim.map.as_deref(), center(1)));
}
