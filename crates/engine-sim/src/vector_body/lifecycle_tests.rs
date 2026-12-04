// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::vector_body::{GroundContactPolicy, MotionPhase, VectorGuidance};
use crate::*;
use engine_map::TerrainCell;
use engine_schema::{TagId, compile_ini};

// Runtime scenario: motion, status transitions, interception and landing are
// configured in INI; there is no test-side carrier or pose handoff.
const RULES: &str = "\
[Tag:Persistent]\n[Tag:Interceptable]\n[Tag:Found]\n[Tag:Landed]\n\
[Counter:Launch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Counter:Switch]\nScope=Entity\nMin=0\nMax=2\nInitial=0\n\
[Counter:Hits]\nScope=Entity\nMin=0\nMax=10\nInitial=0\n\
[Locomotor:Walk]\nMode=Infantry\nSpeed=0.5\n\
[Locomotor:Throw]\nMode=Ballistic\nSpeed=1\nGravity=0.25\nLifetime=30\nBlockedByTerrain=yes\n\
[Locomotor:Fly]\nMode=Flight\nSpeed=0.5\nMinSpeed=0\nPreferredHeight=6\nLiftRate=0.5\n\
[Locomotor:Fall]\nMode=Flight\nSpeed=0.5\nMinSpeed=0\nGravity=0.5\n\
[Status:Armed]\nOverrideLocomotor=Throw\n\
[Status:Flying]\nOverrideLocomotor=Fly\n\
[Status:Falling]\nOverrideLocomotor=Fall\n\
[Event:Kick]\nEvent=OnCounterChanged(Launch)\nEffect=Eff_ApplyImpulse(Self,Self,0.5,0,4,0)\n\
[Event:BeginFlight]\nEvent=OnCounterChanged(Switch)\nCondition=Cond_CounterLT(Self,Switch,2)\nEffect=Eff_RemoveStatus(Self,Armed),Eff_ApplyStatus(Self,Flying)\n\
[Event:BeginFall]\nEvent=OnCounterChanged(Switch)\nCondition=Cond_CounterGTE(Self,Switch,2)\nEffect=Eff_RemoveStatus(Self,Flying),Eff_ApplyStatus(Self,Falling)\n\
[Event:Landing]\nEvent=OnLanded\nEffect=Eff_SetTag(Self,Landed,true)\n\
[Entity:Unit]\nComponents=Transform,Vitality,Counters,EcaHost,CommandQueue\nLocomotor=Walk\nVitality.MaxHP=100\nCounters=Launch,Switch,Hits\nStatuses=Armed\nTags=Persistent,Interceptable\nEvents=Kick,BeginFlight,BeginFall,Landing\n\
[Entity:Decoy]\nLocomotor=Walk\nVitality.MaxHP=100\nCounters=Hits\nTags=Interceptable\n\
[Entity:Blocker]\nLocomotor=Walk\nVitality.MaxHP=100\n\
[Entity:Detector]\nEvents=Scan\n\
[Event:Scan]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,Incoming,Mark)\n\
[SearchArea:Incoming]\nRadius=8\nShape=Cylinder\nLayer=Air\nSurfaceId=0\nIndexTag=Interceptable\nTargetFilter=Hostile\n\
[Filter:Hostile]\nAllowRelation=Enemy\n\
[Effect:Mark]\nSet=MarkTag,CountHit\n\
[Effect:MarkTag]\nOp=Eff_SetTag(Target,Found,true)\n\
[Effect:CountHit]\nOp=Eff_AddCounter(Target,Hits,1)\n";

struct Fixture {
    sim: Sim,
    unit: EntityId,
    unit_template: TemplateId,
    decoy: EntityId,
    blocker: TemplateId,
    detector: TemplateId,
    launch: CounterId,
    switch: CounterId,
    hits: CounterId,
    persistent: TagId,
    found: TagId,
    landed: TagId,
}

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn position(x: i32, y: i32) -> Position {
    Position::at_cell_center(cell(x, y))
}

fn fixture(ini: &str) -> Fixture {
    fixture_with_water(ini, false)
}

fn fixture_with_water(ini: &str, water: bool) -> Fixture {
    let compiled = compile_ini("carrier-lifecycle.ini", ini).unwrap();
    let unit_template = compiled.symbols.template("Unit").unwrap();
    let decoy_template = compiled.symbols.template("Decoy").unwrap();
    let blocker = compiled.symbols.template("Blocker").unwrap();
    let detector = compiled.symbols.template("Detector").unwrap();
    let launch = compiled.symbols.counter("Launch").unwrap();
    let switch = compiled.symbols.counter("Switch").unwrap();
    let hits = compiled.symbols.counter("Hits").unwrap();
    let persistent = compiled.symbols.tag("Persistent").unwrap();
    let found = compiled.symbols.tag("Found").unwrap();
    let landed = compiled.symbols.tag("Landed").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..6)
                .flat_map(|y| {
                    (0..12).map(move |x| {
                        (
                            cell(x, y),
                            TerrainCell {
                                land_type: if water && x >= 5 { 3 } else { 0 },
                                height: 2,
                                blocked: false,
                                edges: 15,
                            },
                        )
                    })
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
            template: unit_template,
            house: HouseId(0),
            position: position(2, 2),
        },
        Command::Spawn {
            template: decoy_template,
            house: HouseId(0),
            position: position(1, 2),
        },
    ])
    .unwrap();
    let unit = sim
        .entities()
        .find(|&id| sim.template(id) == Some(unit_template))
        .unwrap();
    let decoy = sim
        .entities()
        .find(|&id| sim.template(id) == Some(decoy_template))
        .unwrap();
    Fixture {
        sim,
        unit,
        unit_template,
        decoy,
        blocker,
        detector,
        launch,
        switch,
        hits,
        persistent,
        found,
        landed,
    }
}

fn increment(sim: &mut Sim, entity: EntityId, counter: CounterId) {
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(entity),
        counter,
        delta: 1,
    }])
    .unwrap();
}

// Check every cell for stale ground membership and duplicate occupancy.
fn check_membership(sim: &Sim, id: EntityId, handle: SlotHandle, grounded: bool) {
    assert_eq!(sim.registry.get(id), Some(handle));
    assert!(sim.is_alive(id));
    let pose = sim.spatial_pose(id).unwrap();
    assert_eq!(
        pose.layer,
        if grounded { Layer::Ground } else { Layer::Air }
    );
    assert_eq!(sim.movement.has_anchor(handle), grounded);
    let mut ground_count = 0;
    let mut occupant_count = 0;
    for y in 0..6 {
        for x in 0..12 {
            let at = cell(x, y);
            let mut ground = Vec::new();
            sim.spatial
                .ground_in_cell(at, &mut 100, &mut ground)
                .unwrap();
            let count = ground.iter().filter(|&&item| item == handle).count();
            ground_count += count;
            if count != 0 {
                assert_eq!(at, pose.position.cell_floor());
            }
            if sim.movement.occupant(at) == Some(handle) {
                occupant_count += 1;
                assert_eq!(at, pose.position.cell_floor());
            }
        }
    }
    assert_eq!(ground_count, usize::from(grounded));
    assert_eq!(occupant_count, usize::from(grounded));
    let mut seen = Vec::new();
    sim.spatial
        .visit_vitality(
            spatial::SearchArea::new(pose.position, 0).unwrap(),
            |slot| sim.indexed_pose(slot),
            &mut 100,
            |entity, indexed, _, _| {
                if entity == handle {
                    seen.push(indexed);
                }
                Ok(())
            },
        )
        .unwrap();
    assert_eq!(seen, [pose]);
}

#[test]
fn ini_impulse_flight_interception_and_safe_landing_keep_one_identity() {
    let mut f = fixture(RULES);
    let handle = f.sim.registry.get(f.unit).unwrap();
    let ground = f.sim.spatial_pose(f.unit).unwrap();
    check_membership(&f.sim, f.unit, handle, true);
    increment(&mut f.sim, f.unit, f.launch);
    let launched = f.sim.spatial_pose(f.unit).unwrap();
    assert!(launched.z > ground.z);
    let initial_body = f.sim.entities.vector_bodies.get(handle.slot).unwrap();
    assert_eq!(initial_body.phase, MotionPhase::Body);
    assert_eq!(initial_body.guidance, VectorGuidance::Inertial);
    assert_eq!(initial_body.ground_contact, GroundContactPolicy::LandToGrid);
    check_membership(&f.sim, f.unit, handle, false);

    increment(&mut f.sim, f.unit, f.switch);
    let before_move = f.sim.spatial_pose(f.unit).unwrap();
    assert!(before_move.z > ground.z);
    assert!(matches!(
        f.sim
            .entities
            .vector_bodies
            .get(handle.slot)
            .unwrap()
            .guidance,
        VectorGuidance::Waypoints(_)
    ));
    f.sim
        .step(&[Command::Move {
            house: HouseId(0),
            entities: vec![f.unit],
            target: cell(6, 2),
            append: false,
        }])
        .unwrap();
    let flying = f.sim.spatial_pose(f.unit).unwrap();
    assert!(flying.position.x > before_move.position.x);
    assert!(flying.z > ground.z);
    check_membership(&f.sim, f.unit, handle, false);

    // SearchArea uses the same air-layer and tag index as point-defence rules.
    f.sim
        .step(&[Command::Spawn {
            template: f.detector,
            house: HouseId(1),
            position: position(0, 0),
        }])
        .unwrap();
    assert!(f.sim.has_tag(ScopeTarget::Entity(f.unit), f.found));
    assert_eq!(f.sim.counter(ScopeTarget::Entity(f.unit), f.hits), Some(1));
    assert_eq!(f.sim.counter(ScopeTarget::Entity(f.decoy), f.hits), Some(0));
    assert!(!f.sim.has_tag(ScopeTarget::Entity(f.decoy), f.found));

    // Wait for the actual waypoint to complete and horizontal motion to stop,
    // so the occupied cell is the descent's intended touchdown cell.
    for _ in 0..30 {
        let body = f.sim.entities.vector_bodies.get(handle.slot).unwrap();
        if f.sim.position(f.unit) == Some(position(6, 2))
            && body.motion.velocity.x == 0
            && body.motion.velocity.y == 0
        {
            break;
        }
        f.sim.step(&[]).unwrap();
    }
    let body = f.sim.entities.vector_bodies.get(handle.slot).unwrap();
    assert_eq!(f.sim.position(f.unit), Some(position(6, 2)));
    assert_eq!((body.motion.velocity.x, body.motion.velocity.y), (0, 0));
    let occupied_cell = f.sim.position(f.unit).unwrap().cell_floor();
    f.sim
        .step(&[Command::Spawn {
            template: f.blocker,
            house: HouseId(0),
            position: Position::at_cell_center(occupied_cell),
        }])
        .unwrap();
    let blocker = f
        .sim
        .entities()
        .find(|&id| f.sim.template(id) == Some(f.blocker))
        .unwrap();
    let blocker_handle = f.sim.registry.get(blocker).unwrap();
    assert_eq!(f.sim.movement.occupant(occupied_cell), Some(blocker_handle));
    increment(&mut f.sim, f.unit, f.switch);
    for _ in 0..40 {
        if f.sim.has_tag(ScopeTarget::Entity(f.unit), f.landed) {
            break;
        }
        assert_eq!(f.sim.position(f.unit).unwrap().cell_floor(), occupied_cell);
        f.sim.step(&[]).unwrap();
    }
    assert!(f.sim.has_tag(ScopeTarget::Entity(f.unit), f.landed));
    assert!(f.sim.has_tag(ScopeTarget::Entity(f.unit), f.persistent));
    assert!(f.sim.entities.vector_bodies.get(handle.slot).is_none());
    check_membership(&f.sim, f.unit, handle, true);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().z, ground.z);
    assert_ne!(f.sim.position(f.unit).unwrap().cell_floor(), occupied_cell);
    assert_eq!(f.sim.movement.occupant(occupied_cell), Some(blocker_handle));

    f.sim
        .step(&[Command::Spawn {
            template: f.detector,
            house: HouseId(1),
            position: position(0, 1),
        }])
        .unwrap();
    assert_eq!(f.sim.counter(ScopeTarget::Entity(f.unit), f.hits), Some(1));
    f.sim.step(&[Command::Despawn { entity: f.unit }]).unwrap();
    f.sim
        .step(&[Command::Spawn {
            template: f.unit_template,
            house: HouseId(0),
            position: position(4, 4),
        }])
        .unwrap();
    let replacement = f
        .sim
        .entities()
        .find(|&id| f.sim.template(id) == Some(f.unit_template))
        .unwrap();
    let next_handle = f.sim.registry.get(replacement).unwrap();
    assert_eq!(next_handle.slot, handle.slot);
    assert_ne!(next_handle.generation, handle.generation);
    assert!(!f.sim.is_alive(f.unit));
    assert!(!f.sim.has_tag(ScopeTarget::Entity(replacement), f.found));
    assert_eq!(
        f.sim.counter(ScopeTarget::Entity(replacement), f.hits),
        Some(0)
    );
    assert!(f.sim.entities.vector_bodies.get(next_handle.slot).is_none());
    check_membership(&f.sim, replacement, next_handle, true);
}

#[test]
fn body_and_projectile_phases_consume_the_same_collision_budget() {
    let ini = RULES.replace("0.5,0,4,0", "0,0,4,0")
        + "[Locomotor:Shell]\nMode=Ballistic\nSpeed=0.25\nBlockedByTerrain=yes\n\
           [Entity:Shot]\nLocomotor=Shell\n";
    let compiled = compile_ini("shared-budget.ini", &ini).unwrap();
    let shot = compiled.symbols.template("Shot").unwrap();
    let mut f = fixture(&ini);
    increment(&mut f.sim, f.unit, f.launch);
    let body_handle = f.sim.registry.get(f.unit).unwrap();
    let source = f.sim.registry.get(f.decoy).unwrap();
    let projectile = f
        .sim
        .launch_projectile(source, body_handle, shot, 1_i64 << 32)
        .unwrap();
    let projectile_id = f.sim.registry.id(projectile).unwrap();
    let before_body = f.sim.spatial_pose(f.unit).unwrap();
    let before_projectile = f.sim.spatial_pose(projectile_id).unwrap();
    let before_motion = f
        .sim
        .entities
        .vector_bodies
        .get(projectile.slot)
        .unwrap()
        .motion;
    let before_age = f
        .sim
        .entities
        .vector_bodies
        .get(projectile.slot)
        .unwrap()
        .age;
    let (mut derived, mut fused, mut budget, mut exhausted) = (0, false, 1, false);
    f.sim.advance_vector_bodies::<false>(
        MotionPhase::Body,
        &mut derived,
        &mut fused,
        &mut budget,
        &mut exhausted,
    );
    assert_ne!(f.sim.spatial_pose(f.unit).unwrap(), before_body);
    assert_eq!(budget, 0);
    assert!(!exhausted);
    let committed_body = f.sim.spatial_pose(f.unit).unwrap();
    f.sim.advance_vector_bodies::<false>(
        MotionPhase::Projectile,
        &mut derived,
        &mut fused,
        &mut budget,
        &mut exhausted,
    );
    assert!(exhausted);
    assert_eq!(f.sim.spatial_pose(f.unit), Some(committed_body));
    assert_eq!(f.sim.spatial_pose(projectile_id), Some(before_projectile));
    let deferred = f.sim.entities.vector_bodies.get(projectile.slot).unwrap();
    assert_eq!(deferred.motion, before_motion);
    assert_eq!(deferred.age, before_age);
    assert_eq!(deferred.phase, MotionPhase::Projectile);
    budget = 1;
    exhausted = false;
    f.sim.advance_vector_bodies::<false>(
        MotionPhase::Projectile,
        &mut derived,
        &mut fused,
        &mut budget,
        &mut exhausted,
    );
    assert!(!exhausted);
    assert_ne!(f.sim.spatial_pose(projectile_id), Some(before_projectile));
    assert_eq!(f.sim.spatial_pose(f.unit), Some(committed_body));
    check_membership(&f.sim, f.unit, body_handle, false);
}

#[test]
fn removing_flight_override_returns_same_body_to_inertial_motion() {
    let ini = RULES.replace(
        "Eff_RemoveStatus(Self,Flying),Eff_ApplyStatus(Self,Falling)",
        "Eff_RemoveStatus(Self,Flying)",
    );
    let mut f = fixture(&ini);
    let handle = f.sim.registry.get(f.unit).unwrap();
    let ground = f.sim.spatial_pose(f.unit).unwrap();
    increment(&mut f.sim, f.unit, f.launch);
    increment(&mut f.sim, f.unit, f.switch);
    assert!(matches!(
        f.sim
            .entities
            .vector_bodies
            .get(handle.slot)
            .unwrap()
            .guidance,
        VectorGuidance::Waypoints(_)
    ));
    assert_eq!(
        f.sim
            .entities
            .vector_bodies
            .get(handle.slot)
            .unwrap()
            .ground_contact,
        GroundContactPolicy::HoverClamp
    );
    let before = f.sim.spatial_pose(f.unit).unwrap();
    increment(&mut f.sim, f.unit, f.switch);
    let after = f.sim.spatial_pose(f.unit).unwrap();
    assert_eq!(f.sim.registry.get(f.unit), Some(handle));
    let body = f.sim.entities.vector_bodies.get(handle.slot).unwrap();
    assert_eq!(body.guidance, VectorGuidance::Inertial);
    assert_eq!(body.ground_contact, GroundContactPolicy::LandToGrid);
    assert!(after.z >= before.z);
    check_membership(&f.sim, f.unit, handle, false);
    for _ in 0..40 {
        if f.sim.has_tag(ScopeTarget::Entity(f.unit), f.landed) {
            break;
        }
        f.sim.step(&[]).unwrap();
    }
    assert!(f.sim.has_tag(ScopeTarget::Entity(f.unit), f.landed));
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().z, ground.z);
    assert!(f.sim.entities.vector_bodies.get(handle.slot).is_none());
    check_membership(&f.sim, f.unit, handle, true);
}

#[test]
fn blocked_landing_precedes_timeout_when_both_occur_in_one_frame() {
    let ini = RULES
        .replace("Gravity=0.25\nLifetime=30", "Gravity=1\nLifetime=3")
        .replace("0.5,0,4,0", "0,0,2,0")
        .replace(
            "Events=Kick,BeginFlight,BeginFall,Landing",
            "Events=Kick,BeginFlight,BeginFall,Landing,Blocked,Timeout",
        )
        + "[Tag:BlockedFirst]\n[Tag:TimeoutAfterBlocked]\n\
           [Event:Blocked]\nEvent=OnLandingBlocked\nEffect=Eff_SetTag(Self,BlockedFirst,true)\n\
           [Event:Timeout]\nEvent=OnMotionTimeout\nCondition=Cond_HasTag(Self,BlockedFirst,true)\nEffect=Eff_SetTag(Self,TimeoutAfterBlocked,true)\n";
    let compiled = compile_ini("blocked-timeout.ini", &ini).unwrap();
    let blocked = compiled.symbols.tag("BlockedFirst").unwrap();
    let timeout = compiled.symbols.tag("TimeoutAfterBlocked").unwrap();
    let mut f = fixture(&ini);
    let handle = f.sim.registry.get(f.unit).unwrap();
    increment(&mut f.sim, f.unit, f.launch);
    let fill: Vec<_> = (0..6)
        .flat_map(|y| {
            (0..12).filter_map(move |x| {
                ((x, y) != (1, 2)).then_some(Command::Spawn {
                    template: f.blocker,
                    house: HouseId(0),
                    position: position(x, y),
                })
            })
        })
        .collect();
    f.sim.step(&fill).unwrap();
    assert!(!f.sim.has_tag(ScopeTarget::Entity(f.unit), blocked));
    assert!(!f.sim.has_tag(ScopeTarget::Entity(f.unit), timeout));
    f.sim.step(&[]).unwrap();
    assert!(f.sim.has_tag(ScopeTarget::Entity(f.unit), blocked));
    assert!(f.sim.has_tag(ScopeTarget::Entity(f.unit), timeout));
    assert_eq!(f.sim.registry.get(f.unit), Some(handle));
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Air);
    assert!(!f.sim.movement.has_anchor(handle));
}

#[test]
fn authored_hover_clamps_at_terrain_without_false_wall_contact() {
    let ini = RULES.replace(
        "Speed=0.5\nMinSpeed=0\nPreferredHeight=6\nLiftRate=0.5",
        "Speed=0.5\nMinSpeed=0\nPreferredHeight=1\nLiftRate=0.25\nGravity=1\nBlockedByTerrain=yes",
    );
    let mut f = fixture(&ini);
    let handle = f.sim.registry.get(f.unit).unwrap();
    let ground = f.sim.spatial_pose(f.unit).unwrap().z;
    increment(&mut f.sim, f.unit, f.launch);
    increment(&mut f.sim, f.unit, f.switch);
    let mut touched = false;
    for _ in 0..40 {
        let pose = f.sim.spatial_pose(f.unit).unwrap();
        let body = f.sim.entities.vector_bodies.get(handle.slot).unwrap();
        assert_eq!(pose.layer, Layer::Air);
        assert_eq!(body.ground_contact, GroundContactPolicy::HoverClamp);
        assert!(!body.halted);
        assert!(pose.z >= ground);
        if pose.z == ground {
            touched = true;
            break;
        }
        f.sim.step(&[]).unwrap();
    }
    assert!(touched, "hover must reach the terrain in this profile");
    for _ in 0..3 {
        f.sim.step(&[]).unwrap();
        let pose = f.sim.spatial_pose(f.unit).unwrap();
        let body = f.sim.entities.vector_bodies.get(handle.slot).unwrap();
        assert_eq!(pose.layer, Layer::Air);
        assert!(pose.z >= ground);
        assert!(!body.halted);
        assert_eq!(body.ground_contact, GroundContactPolicy::HoverClamp);
    }
    check_membership(&f.sim, f.unit, handle, false);
}

#[test]
fn ground_override_after_waypoint_flight_controls_landing_surfaces() {
    for (surfaces, water_allowed) in [
        ("Surfaces=Water", true),
        ("Surfaces=Ground", false),
        ("Surfaces=Ground|Water\nSpeedByLand=Water(0)", false),
    ] {
        let ini = RULES.replace(
            "Eff_RemoveStatus(Self,Flying),Eff_ApplyStatus(Self,Falling)",
            "Eff_RemoveStatus(Self,Flying),Eff_ApplyStatus(Self,Grounded)",
        ) + &format!(
            "[Locomotor:Landing]\nMode=Infantry\nSpeed=0.5\n{surfaces}\n\
                     [Status:Grounded]\nOverrideLocomotor=Landing\n"
        );
        let mut f = fixture_with_water(&ini, true);
        let handle = f.sim.registry.get(f.unit).unwrap();
        increment(&mut f.sim, f.unit, f.launch);
        increment(&mut f.sim, f.unit, f.switch);
        assert!(matches!(
            f.sim
                .entities
                .vector_bodies
                .get(handle.slot)
                .unwrap()
                .guidance,
            VectorGuidance::Waypoints(_)
        ));
        f.sim
            .step(&[Command::Move {
                house: HouseId(0),
                entities: vec![f.unit],
                target: cell(6, 2),
                append: false,
            }])
            .unwrap();
        for _ in 0..30 {
            let body = f.sim.entities.vector_bodies.get(handle.slot).unwrap();
            if f.sim.position(f.unit) == Some(position(6, 2))
                && body.motion.velocity.x == 0
                && body.motion.velocity.y == 0
            {
                break;
            }
            f.sim.step(&[]).unwrap();
        }
        assert_eq!(f.sim.position(f.unit), Some(position(6, 2)), "{surfaces}");
        let before = f.sim.spatial_pose(f.unit).unwrap();
        increment(&mut f.sim, f.unit, f.switch);
        let body = f.sim.entities.vector_bodies.get(handle.slot).unwrap();
        assert_eq!(body.guidance, VectorGuidance::Inertial, "{surfaces}");
        assert_eq!(
            body.ground_contact,
            GroundContactPolicy::LandToGrid,
            "{surfaces}"
        );
        assert_eq!(f.sim.registry.get(f.unit), Some(handle));
        assert_eq!(f.sim.position(f.unit), Some(before.position));
        for _ in 0..40 {
            if f.sim.has_tag(ScopeTarget::Entity(f.unit), f.landed) {
                break;
            }
            f.sim.step(&[]).unwrap();
        }
        assert!(
            f.sim.has_tag(ScopeTarget::Entity(f.unit), f.landed),
            "{surfaces}"
        );
        assert!(f.sim.has_tag(ScopeTarget::Entity(f.unit), f.persistent));
        assert!(f.sim.entities.vector_bodies.get(handle.slot).is_none());
        check_membership(&f.sim, f.unit, handle, true);
        let landing = f.sim.position(f.unit).unwrap().cell_floor();
        if water_allowed {
            assert_eq!(landing, cell(6, 2), "{surfaces}");
        } else {
            assert!(landing.x < 5, "{surfaces}: {landing:?}");
        }
    }
}
