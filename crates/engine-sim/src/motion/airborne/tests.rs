// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const RULES: &str = "\
[Locomotor:Walk]\nMode=Ground\nSpeedPerTick=0.5\n\
[Locomotor:Throw]\nMode=Ballistic\nSpeedPerTick=1.5625\nGravity=1\nLifetime=30\n\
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
                    ramp: 0,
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
            bucket: Some(Bucket::Fire(None)),
            subject: SlotTarget::Entity(unit),
            source: Some(source),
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
            target_surface: None,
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
fn inertial_impulse_obeys_explicit_hover_contact() {
    let ini = RULES.replace(
        "Gravity=1\nLifetime=30",
        "Gravity=1\nLifetime=30\nGroundContact=HoverClamp",
    );
    let (mut sim, source, unit, landed, _) = setup(&ini, false);
    kick(&mut sim, source, unit);
    for _ in 0..6 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.spatial_pose(unit).unwrap().layer, Layer::Air);
    assert_eq!(sim.spatial_pose(unit).unwrap().z, SimFixed::from_int(0));
    assert_eq!(sim.counter(ScopeTarget::Entity(unit), landed), Some(0));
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
    let before = *sim.entities.vector_bodies.get(handle.slot).unwrap();
    let (mut derived, mut fused, mut exhausted) = (0, false, false);
    sim.advance_vector_bodies::<false>(
        MotionPhase::Body,
        &mut derived,
        &mut fused,
        &mut 0,
        &mut exhausted,
    );
    assert!(exhausted);
    assert_eq!(sim.spatial_pose(unit), Some(relocated));
    let deferred = *sim.entities.vector_bodies.get(handle.slot).unwrap();
    assert_eq!(deferred.age, before.age);
    assert_eq!(deferred.motion, before.motion);
    sim.advance_vector_bodies::<false>(
        MotionPhase::Body,
        &mut derived,
        &mut fused,
        &mut 100,
        &mut false,
    );
    let moved = sim.spatial_pose(unit).unwrap();
    assert_eq!(moved.position.x, SimFixed::from_int(11));
    assert_eq!(moved.z, SimFixed::from_int(4));
}

#[test]
fn exhausted_landing_sweep_defers_without_an_obstruction_event() {
    let ini = terrain_collision_rules()
        .replace("1,0,2,0,Throw", "2,0,2,0,Throw")
        .replace(
            "Gravity=1\nLifetime=30",
            "Gravity=1\nLifetime=30\nLandingRadius=0",
        );
    let (mut sim, source, unit, _, blocked) = setup(&ini, true);
    let slot = sim.registry.get(unit).unwrap();
    kick(&mut sim, source, unit);
    let mut deferred = false;
    for _ in 0..7 {
        let body = *sim.entities.vector_bodies.get(slot.slot).unwrap();
        if body.motion.velocity.z <= 0 && !body.blocked {
            let before_pose = sim.spatial_pose(unit).unwrap();
            let before_body = body;
            let (mut derived, mut fused, mut exhausted) = (0, false, false);
            sim.advance_vector_bodies::<false>(
                MotionPhase::Body,
                &mut derived,
                &mut fused,
                &mut 0,
                &mut exhausted,
            );
            assert!(exhausted);
            assert_eq!(sim.spatial_pose(unit), Some(before_pose));
            assert_eq!(sim.counter(ScopeTarget::Entity(unit), blocked), Some(0));
            let after = *sim.entities.vector_bodies.get(slot.slot).unwrap();
            assert!(!after.blocked);
            assert_eq!(after.age, before_body.age);
            for _ in 0..20 {
                sim.step(&[]).unwrap();
            }
            assert_eq!(sim.counter(ScopeTarget::Entity(unit), blocked), Some(1));
            deferred = true;
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(deferred, "descent must expose a budgeted sweep frame");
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
            .vector_bodies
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
            "Mode=Ground\nSpeedPerTick=0.5",
            "Mode=Ground\nSpeedPerTick=0.5\nSurfaces=Ground|Water",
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

mod overrides;
