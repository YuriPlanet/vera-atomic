// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use crate::air_flight::AirFlight;
use crate::*;
use engine_map::TerrainCell;
use engine_schema::{LocomotorId, RuleKind, TagId, compile_ini};

// Runtime scenario: all profiles, trigger, persistent tag and landing observation
// are authored through INI. The cross-carrier handoff below is test-only.
const RULES: &str = "\
[Tag:Persistent]\n[Tag:Landed]\n\
[Counter:Launch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Locomotor:Walk]\nMode=Infantry\nSpeed=0.5\n\
[Locomotor:Throw]\nMode=Ballistic\nSpeed=1\nGravity=0.25\nLifetime=30\n\
[Locomotor:Fall]\nMode=Flight\nSpeed=0.5\nMinSpeed=0\nGravity=0.5\n\
[Event:Kick]\nEvent=OnCounterChanged(Launch)\nEffect=Eff_ApplyImpulse(Self,Self,0.5,0,4,0,Throw)\n\
[Event:Landing]\nEvent=OnLanded\nEffect=Eff_SetTag(Self,Landed,true)\n\
[Entity:Unit]\nLocomotor=Walk\nVitality.MaxHP=100\nCounters=Launch\nTags=Persistent\nEvents=Kick,Landing\n\
[Entity:Blocker]\nLocomotor=Walk\nVitality.MaxHP=100\n";

struct Fixture {
    sim: Sim,
    unit: EntityId,
    blocker: TemplateId,
    launch: CounterId,
    persistent: TagId,
    landed: TagId,
    fall: LocomotorId,
}

fn fixture() -> Fixture {
    let compiled = compile_ini("carrier-lifecycle.ini", RULES).unwrap();
    let unit = compiled.symbols.template("Unit").unwrap();
    let blocker = compiled.symbols.template("Blocker").unwrap();
    let launch = compiled.symbols.counter("Launch").unwrap();
    let persistent = compiled.symbols.tag("Persistent").unwrap();
    let landed = compiled.symbols.tag("Landed").unwrap();
    let fall = LocomotorId(
        compiled
            .symbols
            .iter()
            .find(|symbol| symbol.kind == RuleKind::Locomotor && symbol.name == "Fall")
            .unwrap()
            .id,
    );
    let map = Arc::new(
        StaticMap::from_cells(
            (0..6)
                .flat_map(|y| {
                    (0..12).map(move |x| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                land_type: 0,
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
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    sim.step(&[Command::Spawn {
        template: unit,
        house: HouseId(0),
        position: Position::at_cell_center(CellCoord { x: 2, y: 2 }),
    }])
    .unwrap();
    let unit = sim.entities().next().unwrap();
    Fixture {
        sim,
        unit,
        blocker,
        launch,
        persistent,
        landed,
        fall,
    }
}

fn launch(f: &mut Fixture) {
    f.sim
        .step(&[Command::AddCounter {
            target: ScopeTarget::Entity(f.unit),
            counter: f.launch,
            delta: 1,
        }])
        .unwrap();
}

// Check all map cells, not just the current one: stale ground membership and
// duplicate occupancy must both be absent after every transition.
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
            let cell = CellCoord { x, y };
            let mut ground = Vec::new();
            sim.spatial
                .ground_in_cell(cell, &mut 100, &mut ground)
                .unwrap();
            let count = ground.iter().filter(|&&item| item == handle).count();
            ground_count += count;
            if count != 0 {
                assert_eq!(cell, pose.position.cell_floor());
            }
            if sim.movement.occupant(cell) == Some(handle) {
                occupant_count += 1;
                assert_eq!(cell, pose.position.cell_floor());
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
fn authored_ground_impulse_lands_without_changing_identity() {
    let mut f = fixture();
    let handle = f.sim.registry.get(f.unit).unwrap();
    let initial = f.sim.spatial_pose(f.unit).unwrap();
    check_membership(&f.sim, f.unit, handle, true);
    launch(&mut f);
    check_membership(&f.sim, f.unit, handle, false);
    assert!(f.sim.spatial_pose(f.unit).unwrap().z > initial.z);
    for _ in 0..30 {
        if f.sim.has_tag(ScopeTarget::Entity(f.unit), f.landed) {
            break;
        }
        f.sim.step(&[]).unwrap();
    }
    assert!(f.sim.has_tag(ScopeTarget::Entity(f.unit), f.landed));
    assert!(f.sim.has_tag(ScopeTarget::Entity(f.unit), f.persistent));
    assert!(f.sim.entities.airborne.get(handle.slot).is_none());
    assert!(f.sim.entities.air_flights.get(handle.slot).is_none());
    check_membership(&f.sim, f.unit, handle, true);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().z, initial.z);
}

#[test]
fn internal_handoff_preserves_pose_identity_and_safe_landing() {
    let mut f = fixture();
    let handle = f.sim.registry.get(f.unit).unwrap();
    let ground = f.sim.spatial_pose(f.unit).unwrap();
    launch(&mut f);
    let before = f.sim.spatial_pose(f.unit).unwrap();
    assert!(before.z > ground.z);
    check_membership(&f.sim, f.unit, handle, false);
    let motion = f.sim.entities.airborne.get(handle.slot).unwrap().motion();

    // V36 has no public impulse-to-controlled transition. This harness moves
    // only the carrier's computed kinematics; the committed absolute pose,
    // live handle and all entity components remain untouched.
    let mut controlled = AirFlight::new(before, f.fall, motion.velocity);
    controlled.motion = motion;
    f.sim.entities.airborne.remove(handle.slot);
    f.sim.entities.air_flights.insert(handle.slot, controlled);
    assert_eq!(f.sim.spatial_pose(f.unit), Some(before));
    assert_eq!(
        f.sim.entities.air_flights.get(handle.slot).unwrap().motion,
        motion
    );
    assert!(f.sim.entities.airborne.get(handle.slot).is_none());
    check_membership(&f.sim, f.unit, handle, false);

    f.sim.step(&[]).unwrap();
    let flying = f.sim.spatial_pose(f.unit).unwrap();
    assert_ne!(flying, before);
    assert!(flying.z > ground.z);
    assert!(f.sim.entities.air_flights.get(handle.slot).is_some());
    check_membership(&f.sim, f.unit, handle, false);

    // Occupy the intended landing cell while the unit is airborne; the normal
    // landing transaction must find another free cell without displacing it.
    let occupied_cell = flying.position.cell_floor();
    f.sim
        .step(&[Command::Spawn {
            template: f.blocker,
            house: HouseId(0),
            position: Position::at_cell_center(occupied_cell),
        }])
        .unwrap();
    let blocker = f.sim.entities().find(|&id| id != f.unit).unwrap();
    let blocker_handle = f.sim.registry.get(blocker).unwrap();
    assert_eq!(f.sim.movement.occupant(occupied_cell), Some(blocker_handle));
    for _ in 0..30 {
        if f.sim.has_tag(ScopeTarget::Entity(f.unit), f.landed) {
            break;
        }
        f.sim.step(&[]).unwrap();
    }
    assert!(f.sim.has_tag(ScopeTarget::Entity(f.unit), f.landed));
    assert!(f.sim.has_tag(ScopeTarget::Entity(f.unit), f.persistent));
    assert!(f.sim.entities.airborne.get(handle.slot).is_none());
    assert!(f.sim.entities.air_flights.get(handle.slot).is_none());
    check_membership(&f.sim, f.unit, handle, true);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().z, ground.z);
    assert_ne!(f.sim.position(f.unit).unwrap().cell_floor(), occupied_cell);
    assert_eq!(f.sim.movement.occupant(occupied_cell), Some(blocker_handle));
}
