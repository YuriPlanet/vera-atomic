// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const RULES: &str = "\
[Locomotor:Walk]\nMode=Infantry\nSpeed=0.5\n\
[Locomotor:Throw]\nMode=Ballistic\nSpeed=1\nGravity=1\nLifetime=30\n\
[Counter:Land]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Counter:Blocked]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Entity:Source]\n\
[Entity:Unit]\nLocomotor=Walk\nVitality.MaxHP=100\nEvents=Kick,Landed,Blocked\n\
[Event:Kick]\nEvent=OnFire\nEffect=Eff_ApplyImpulse(Self,Source,1,0,2,0,Throw)\n\
[Event:Landed]\nEvent=OnLanded\nEffect=Eff_AddCounter(Self,Land,1)\n\
[Event:Blocked]\nEvent=OnLandingBlocked\nEffect=Eff_AddCounter(Self,Blocked,1)\n";

fn setup(ini: &str, water: bool) -> (Sim, EntityId, EntityId, CounterId, CounterId) {
    setup_terrain(ini, water, None)
}

fn setup_terrain(
    ini: &str,
    water: bool,
    cliff_x: Option<i32>,
) -> (Sim, EntityId, EntityId, CounterId, CounterId) {
    setup_at(ini, water, cliff_x, 1)
}

fn setup_at(
    ini: &str,
    water: bool,
    cliff_x: Option<i32>,
    unit_x: i32,
) -> (Sim, EntityId, EntityId, CounterId, CounterId) {
    let compiled = engine_schema::compile_ini("impulse.ini", ini).unwrap();
    let source = compiled.symbols.template("Source").unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let landed = compiled.symbols.counter("Land").unwrap();
    let blocked = compiled.symbols.counter("Blocked").unwrap();
    let mut cells = Vec::new();
    for y in 0..=10 {
        for x in 0..=30 {
            cells.push((
                CellCoord { x, y },
                engine_map::TerrainCell {
                    land_type: if water && x >= 2 { 3 } else { 0 },
                    height: if cliff_x == Some(x) { 10 } else { 0 },
                    blocked: false,
                    edges: 15,
                },
            ));
        }
    }
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let position = |x| Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1_i64 << 31)),
        y: SimFixed::from_bits((5_i64 << 32) + (1_i64 << 31)),
    };
    sim.step(&[
        Command::Spawn {
            template: source,
            house: HouseId(0),
            position: position(0),
        },
        Command::Spawn {
            template: unit,
            house: HouseId(0),
            position: position(unit_x),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    (sim, ids[0], ids[1], landed, blocked)
}

fn kick(sim: &mut Sim, source: EntityId, unit: EntityId) {
    let source = sim.registry.get(source).unwrap();
    let unit = sim.registry.get(unit).unwrap();
    sim.drain::<false>(
        Event {
            bucket: Some(Bucket::Fire),
            subject: SlotTarget::Entity(unit),
            source: Some(source),
            caster_house: Some(HouseId(0)),
            target: None,
            target_cell: None,
            depth: 0,
            sequence_parent: None,
        },
        &[],
        &mut 0,
        &mut false,
    );
}

fn trigger(sim: &mut Sim, source: EntityId, unit: EntityId, bucket: Bucket) {
    let source = sim.registry.get(source).unwrap();
    let unit = sim.registry.get(unit).unwrap();
    sim.drain::<false>(
        Event {
            bucket: Some(bucket),
            subject: SlotTarget::Entity(unit),
            source: Some(source),
            caster_house: Some(HouseId(0)),
            target: None,
            target_cell: None,
            depth: 0,
            sequence_parent: None,
        },
        &[],
        &mut 0,
        &mut false,
    );
}

#[test]
fn impulse_preserves_live_identity_and_lands_with_occupancy() {
    let (mut sim, source, unit, landed, blocked) = setup(RULES, false);
    let slot = sim.registry.get(unit).unwrap();
    kick(&mut sim, source, unit);
    assert!(!sim.movement.has_anchor(slot));
    assert_eq!(sim.spatial_pose(unit).unwrap().layer, Layer::Air);
    for _ in 0..6 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.is_alive(unit));
    assert_eq!(sim.health(unit), Some((100, 100)));
    assert_eq!(sim.spatial_pose(unit).unwrap().layer, Layer::Ground);
    assert_eq!(
        sim.movement
            .occupant(sim.position(unit).unwrap().cell_floor()),
        Some(slot)
    );
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), landed), Some(1));
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), blocked), Some(0));
}

#[test]
fn impulse_uses_stored_pose_and_discards_exhausted_motion() {
    let ini = terrain_collision_rules();
    let (mut sim, source, unit, _, _) = setup(&ini, false);
    let handle = sim.registry.get(unit).unwrap();
    kick(&mut sim, source, unit);
    let pose = sim.spatial_pose(unit).unwrap();
    let relocated = SpatialPose {
        position: Position {
            x: SimFixed::from_int(10),
            ..pose.position
        },
        z: SimFixed::from_int(3),
        ..pose
    };
    sim.commit_spatial_pose(handle, relocated);
    let before = *sim.entities.airborne.get(handle.slot).unwrap();
    let (mut derived, mut fused, mut exhausted) = (0, false, false);
    sim.advance_airborne_with_collision::<false>(&mut derived, &mut fused, &mut 0, &mut exhausted);
    assert!(exhausted);
    assert_eq!(sim.spatial_pose(unit), Some(relocated));
    let deferred = *sim.entities.airborne.get(handle.slot).unwrap();
    assert_eq!(deferred.age, before.age);
    assert_eq!(deferred.motion, before.motion);
    sim.advance_airborne_with_collision::<false>(&mut derived, &mut fused, &mut 100, &mut false);
    let moved = sim.spatial_pose(unit).unwrap();
    assert_eq!(moved.position.x, SimFixed::from_int(11));
    assert_eq!(moved.z, SimFixed::from_int(4));
}

fn terrain_collision_rules() -> impl std::ops::Deref<Target = str> {
    RULES
        .replace("Lifetime=30", "Lifetime=30\nBlockedByTerrain=yes")
        .replace(
            "Events=Kick,Landed,Blocked",
            "Events=Kick,Landed,Blocked,Reach",
        )
        + "[Counter:Reach]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n[Event:Reach]\nEvent=OnReachTarget\nEffect=Eff_AddCounter(Self,Reach,1)\n"
}

#[test]
fn downward_terrain_hit_uses_safe_landing_not_reach_event() {
    let ini = terrain_collision_rules();
    let reach = engine_schema::compile_ini("terrain-reach.ini", &ini)
        .unwrap()
        .symbols
        .counter("Reach")
        .unwrap();
    let (mut sim, source, unit, landed, blocked) = setup(&ini, false);
    let handle = sim.registry.get(unit).unwrap();
    kick(&mut sim, source, unit);
    for _ in 0..6 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.spatial_pose(unit).unwrap().layer, Layer::Ground);
    assert_eq!(
        sim.movement
            .occupant(sim.position(unit).unwrap().cell_floor()),
        Some(handle)
    );
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), landed), Some(1));
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), blocked), Some(0));
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), reach), Some(0));
}

#[test]
fn downward_terrain_hit_with_no_safe_cell_remains_blocked_in_air() {
    let ini = terrain_collision_rules().replace("1,0,2,0,Throw", "2,0,2,0,Throw");
    let reach = engine_schema::compile_ini("terrain-blocked.ini", &ini)
        .unwrap()
        .symbols
        .counter("Reach")
        .unwrap();
    let (mut sim, source, unit, landed, blocked) = setup(&ini, true);
    let handle = sim.registry.get(unit).unwrap();
    kick(&mut sim, source, unit);
    for _ in 0..7 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.spatial_pose(unit).unwrap().layer, Layer::Air);
    assert!(!sim.movement.has_anchor(handle));
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), landed), Some(0));
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), blocked), Some(1));
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), reach), Some(0));
    assert!(
        sim.entities
            .airborne
            .get(handle.slot)
            .unwrap()
            .landing_cell
            .is_some()
    );
}

#[test]
fn rising_cliff_side_hit_still_emits_reach_and_keeps_the_unit_airborne() {
    let ini = terrain_collision_rules();
    let reach = engine_schema::compile_ini("terrain-cliff.ini", &ini)
        .unwrap()
        .symbols
        .counter("Reach")
        .unwrap();
    let (mut sim, source, unit, landed, blocked) = setup_terrain(&ini, false, Some(2));
    kick(&mut sim, source, unit);
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.spatial_pose(unit).unwrap().layer, Layer::Air);
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), landed), Some(0));
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), blocked), Some(0));
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), reach), Some(1));
}

#[test]
fn descending_negative_boundary_lands_on_the_actual_hit_cell() {
    let ini = terrain_collision_rules()
        .replace("Gravity=1", "Gravity=0.75")
        .replace("1,0,2,0,Throw", "-1,0,1,0,Throw");
    let (mut sim, source, unit, landed, _) = setup_at(&ini, false, None, 5);
    kick(&mut sim, source, unit);
    sim.step(&[]).unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(sim.spatial_pose(unit).unwrap().layer, Layer::Ground);
    assert_eq!(
        sim.position(unit).unwrap().cell_floor(),
        CellCoord { x: 3, y: 5 }
    );
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), landed), Some(1));
}

#[test]
fn negative_radial_impulse_pulls_towards_origin() {
    let ini = RULES.replace("1,0,2,0,Throw", "0,0,2,-1,Throw");
    let (mut sim, source, unit, _, _) = setup(&ini, false);
    kick(&mut sim, source, unit);
    let before = sim.position(unit).unwrap();
    sim.step(&[]).unwrap();
    assert!(sim.position(unit).unwrap().x < before.x);
}

#[test]
fn unreachable_landing_remains_airborne_and_emits_once() {
    let ini = RULES.replace("1,0,2,0,Throw", "2,0,2,0,Throw");
    let (mut sim, source, unit, landed, blocked) = setup(&ini, true);
    let slot = sim.registry.get(unit).unwrap();
    kick(&mut sim, source, unit);
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.spatial_pose(unit).unwrap().layer, Layer::Air);
    assert!(!sim.movement.has_anchor(slot));
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), landed), Some(0));
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), blocked), Some(1));
}

#[test]
fn landing_checks_surface_permission_and_zero_land_speed() {
    let amphibious = RULES
        .replace(
            "Mode=Infantry\nSpeed=0.5",
            "Mode=Infantry\nSpeed=0.5\nSurfaces=Ground|Water",
        )
        .replace("1,0,2,0,Throw", "2,0,2,0,Throw");
    for (ini, should_land) in [
        (amphibious.clone(), true),
        (
            amphibious.replace(
                "Surfaces=Ground|Water",
                "Surfaces=Ground|Water\nSpeedByLand=Water(0)",
            ),
            false,
        ),
    ] {
        let (mut sim, source, unit, landed, blocked) = setup(&ini, true);
        kick(&mut sim, source, unit);
        for _ in 0..6 {
            sim.step(&[]).unwrap();
        }
        let slot = sim.registry.get(unit).unwrap();
        assert_eq!(sim.movement.has_anchor(slot), should_land);
        assert_eq!(
            sim.counter(ScopeTarget::Entity(unit), landed),
            Some(i64::from(should_land))
        );
        assert_eq!(
            sim.counter(ScopeTarget::Entity(unit), blocked),
            Some(i64::from(!should_land))
        );
    }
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
           [Locomotor:NoGravity]\nMode=Ballistic\nSpeed=1\nGravity=0\nLifetime=30\n\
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
            .airborne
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
                .airborne
                .get(handle.slot)
                .unwrap()
                .motion
                .velocity,
        );
    }
    assert_eq!(result[0], result[1]);
    assert_eq!(result[0].x, 3_i64 << 30);

    let conflict = ini.replace("-0.25,0,0,0,Throw", "-0.25,0,0,0,Throw2")
        + "[Locomotor:Throw2]\nMode=Ballistic\nSpeed=1\nGravity=0.5\nLifetime=30\n";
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
        .replace("Mode=Infantry\nSpeed=0.5", "Mode=Infantry\nSpeed=0.25")
        .replace(
            "Locomotor=Walk\nVitality",
            "Locomotor=Walk\nComponents=Transform,Vitality,CommandQueue\nVitality",
        )
        .replace(
            "Eff_ApplyImpulse(Self,Source,1,0,2,0,Throw)",
            "Eff_ApplyStatus(Self,Boost)",
        )
        .replace(
            "Eff_AddCounter(Self,Land,1)",
            "Eff_RemoveStatus(Self,Boost)",
        )
        + "[Locomotor:Fast]\nMode=Infantry\nSpeed=0.5\n[Status:Boost]\nOverrideLocomotor=Fast\n";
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
        sim.advance_airborne::<false>(&mut 0, &mut true);
    }
    assert_eq!(sim.spatial_pose(unit).unwrap().layer, Layer::Ground);
    assert!(sim.entities.airborne_events.get(handle.slot).is_some());
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), landed), Some(0));
    sim.advance_airborne::<false>(&mut 0, &mut false);
    // Landing and timeout coincide; only the landing root may start.
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), landed), Some(1));
    assert!(sim.entities.airborne_events.get(handle.slot).is_none());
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
        + "[Locomotor:Amphibious]\nMode=Infantry\nSpeed=0.5\nSurfaces=Ground|Water\n\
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
        sim.advance_airborne::<false>(&mut 0, &mut true);
    }
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), blocked), Some(0));
    sim.advance_airborne::<false>(&mut 0, &mut false);
    sim.advance_airborne::<false>(&mut 0, &mut false);
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), blocked), Some(1));
    assert_eq!(sim.spatial_pose(unit).unwrap().layer, Layer::Air);
}

#[test]
fn started_root_that_exhausts_budget_is_not_retried() {
    let (mut sim, source, unit, landed, _) = setup(RULES, false);
    kick(&mut sim, source, unit);
    for _ in 0..5 {
        sim.frame += 1;
        sim.advance_airborne::<false>(&mut 0, &mut true);
    }
    let handle = sim.registry.get(unit).unwrap();
    assert!(sim.entities.airborne_events.get(handle.slot).is_some());
    let mut derived = MAX_FRAME_DERIVED_EVENTS;
    let mut fused = false;
    sim.advance_airborne::<false>(&mut derived, &mut fused);
    assert!(fused);
    assert!(sim.entities.airborne_events.get(handle.slot).is_none());
    sim.advance_airborne::<false>(&mut 0, &mut false);
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), landed), Some(0));
}

#[test]
fn conflicting_ground_overrides_pause_then_resume_without_losing_occupancy() {
    let ini = RULES
        .replace(
            "Locomotor=Walk\nVitality",
            "Locomotor=Walk\nComponents=Transform,Vitality,CommandQueue\nVitality",
        )
        .replace(
            "Eff_ApplyImpulse(Self,Source,1,0,2,0,Throw)",
            "Eff_ApplyStatus(Self,Boost)",
        )
        .replace("Eff_AddCounter(Self,Land,1)", "Eff_ApplyStatus(Self,Slow)")
        .replace(
            "Eff_AddCounter(Self,Blocked,1)",
            "Eff_RemoveStatus(Self,Slow)",
        )
        + "[Locomotor:Fast]\nMode=Infantry\nSpeed=0.5\n[Locomotor:Slow]\nMode=Infantry\nSpeed=0.25\n[Status:Boost]\nOverrideLocomotor=Fast\n[Status:Slow]\nOverrideLocomotor=Slow\n";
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
