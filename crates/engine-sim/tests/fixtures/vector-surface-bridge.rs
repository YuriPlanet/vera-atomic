// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Runtime INI scenarios staged here until the surface implementation is ready.
use engine_map::{CellCoord, StaticMap, SurfaceId, SurfaceNode, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{CounterId, TemplateId, compile_ini};
use engine_sim::{Command, EntityId, HouseId, HouseSetup, Layer, Position, ScopeTarget, Sim};
use std::sync::Arc;

const BRIDGE: &str = include_str!("vector-surface-bridge.ini");
const FLAT: &str = include_str!("vector-surface-flat.ini");
const CELL: CellCoord = CellCoord { x: 0, y: 0 };

fn replace_once(input: &str, from: &str, to: &str) -> String {
    assert_eq!(
        input.matches(from).count(),
        1,
        "fixture key changed: {from}"
    );
    input.replacen(from, to, 1)
}

struct Fixture {
    sim: Sim,
    unit: EntityId,
    blocker: Option<TemplateId>,
    launch: CounterId,
    low: Option<CounterId>,
    switch: Option<CounterId>,
    close: Option<CounterId>,
    landed: CounterId,
    blocked: Option<CounterId>,
}

fn node(surface: u16) -> SurfaceNode {
    SurfaceNode {
        surface: SurfaceId(surface),
        cell: CELL,
    }
}

fn position() -> Position {
    Position {
        x: SimFixed::from_bits(1 << 31),
        y: SimFixed::from_bits(1 << 31),
    }
}

fn fixture(ini: &str, surface: u16) -> Fixture {
    fixture_with_width(ini, surface, 1)
}

fn fixture_with_width(ini: &str, surface: u16, width: i32) -> Fixture {
    fixture_on_map(ini, surface, width, true)
}

fn fixture_on_map(ini: &str, surface: u16, width: i32, block_right: bool) -> Fixture {
    let compiled = compile_ini("vector-surface.ini", ini).unwrap();
    let unit_template = compiled.symbols.template("Unit").unwrap();
    let blocker = compiled.symbols.template("Blocker");
    let launch = compiled.symbols.counter("Launch").unwrap();
    let low = compiled.symbols.counter("LowLaunch");
    let switch = compiled.symbols.counter("Switch");
    let close = compiled.symbols.counter("Close");
    let landed = compiled.symbols.counter("Landed").unwrap();
    let blocked = compiled.symbols.counter("Blocked");
    let map = Arc::new(
        StaticMap::from_cells(
            (0..width)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            height: 0,
                            edges: 15,
                            land_type: 0,
                            blocked: block_right && x != 0,
                        },
                    )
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
    sim.step(&[Command::SpawnOnSurface {
        template: unit_template,
        house: HouseId(0),
        position: position(),
        surface_id: surface,
    }])
    .unwrap();
    let unit = sim
        .entities()
        .find(|&id| sim.template(id) == Some(unit_template))
        .unwrap();
    Fixture {
        sim,
        unit,
        blocker,
        launch,
        low,
        switch,
        close,
        landed,
        blocked,
    }
}

fn counter(f: &Fixture, id: CounterId) -> i64 {
    f.sim.counter(ScopeTarget::Entity(f.unit), id).unwrap()
}

fn increment(f: &mut Fixture, id: CounterId) {
    f.sim
        .step(&[Command::AddCounter {
            target: ScopeTarget::Entity(f.unit),
            counter: id,
            delta: 1,
        }])
        .unwrap();
}

fn spawn_blocker(f: &mut Fixture, surface: u16) -> EntityId {
    let template = f.blocker.unwrap();
    f.sim
        .step(&[Command::SpawnOnSurface {
            template,
            house: HouseId(0),
            position: position(),
            surface_id: surface,
        }])
        .unwrap();
    f.sim
        .entities()
        .find(|&id| {
            f.sim.template(id) == Some(template)
                && f.sim.spatial_pose(id).unwrap().surface_id == surface
        })
        .unwrap()
}

fn step_until(f: &mut Fixture, limit: usize, condition: impl Fn(&Fixture) -> bool) {
    for _ in 0..limit {
        if condition(f) {
            return;
        }
        f.sim.step(&[]).unwrap();
    }
    assert!(condition(f), "condition not reached in {limit} frames");
}

fn assert_ground(f: &Fixture, surface: u16, z: SimFixed) {
    let pose = f.sim.spatial_pose(f.unit).unwrap();
    assert_eq!(
        (
            pose.layer,
            pose.surface_id,
            pose.position.cell_floor(),
            pose.z
        ),
        (Layer::Ground, surface, CELL, z)
    );
    let movement = f.sim.debug_movement(f.unit).unwrap();
    let lease = movement.occupied.expect("landed unit has a lease");
    assert_eq!((lease.surface, lease.cell), (surface, CELL));
    assert!(movement.velocity_q32.is_none());
    assert!(f.sim.debug_node_occupied(node(surface)));
    assert_eq!(counter(f, f.landed), 1);
}

#[test]
fn flat_map_impulse_preserves_existing_landing_behavior() {
    let mut f = fixture(FLAT, 0);
    let launch = f.launch;
    increment(&mut f, launch);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Air);
    assert!(!f.sim.debug_node_occupied(node(0)));
    step_until(&mut f, 80, |f| counter(f, f.landed) == 1);
    assert_ground(&f, 0, SimFixed::from_int(0));
}

#[test]
fn deck_impulse_releases_and_reclaims_the_same_surface() {
    let mut f = fixture(BRIDGE, 7);
    let deck_z = engine_math::terrain_level_z(2);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().z, deck_z);
    let launch = f.launch;
    increment(&mut f, launch);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Air);
    assert!(!f.sim.debug_node_occupied(node(7)));
    assert!(f.sim.debug_movement(f.unit).unwrap().occupied.is_none());
    step_until(&mut f, 80, |f| counter(f, f.landed) == 1);
    assert_ground(&f, 7, deck_z);
    assert!(!f.sim.debug_node_occupied(node(0)));
}

#[test]
fn stacked_surfaces_land_on_first_crossing_not_lowest_surface_id() {
    let rules = format!(
        "{BRIDGE}\n[SurfaceSpan:High]\nSurfaceId=8\nFrom=0,0\nTo=0,0\nHeight=4\nLandType=Clear\n"
    );
    let mut f = fixture_with_width(&rules, 8, 2);
    let launch = f.launch;
    increment(&mut f, launch);
    assert!(!f.sim.debug_node_occupied(node(8)));
    step_until(&mut f, 80, |f| counter(f, f.landed) == 1);
    assert_ground(&f, 8, engine_math::terrain_level_z(4));
    assert!(!f.sim.debug_node_occupied(node(7)));
}

#[test]
fn entity_collision_wins_when_its_top_equals_deck_height() {
    let lf = BRIDGE.replace("\r\n", "\n");
    let crlf = lf.replace('\n', "\r\n");
    for input in [&lf, &crlf] {
        check_entity_collision(input);
    }
}

fn check_entity_collision(input: &str) {
    let normalized = input.replace("\r\n", "\n");
    let rules = replace_once(
        &normalized,
        "Mode=Ballistic\nSpeedPerTick=0.5\n",
        "Mode=Ballistic\nSpeedPerTick=0.5\nBlockedByTags=Solid\n",
    );
    let rules = replace_once(
        &rules,
        "[Entity:Blocker]",
        "[Entity:Blocker]\nTags=Solid\nCollider.Height=0.8125",
    );
    let rules = replace_once(
        &rules,
        "Events=Kick,KickLow,TakeOff,CloseDeck,Landed,Blocked",
        "Events=Kick,KickLow,TakeOff,CloseDeck,Landed,Blocked,Hit",
    ) + "\n[Tag:Solid]\n[Counter:Hit]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n[Event:Hit]\nEvent=OnReachTarget\nEffect=Eff_AddCounter(Self,Hit,1)\n";
    let hit = compile_ini("collision-tie.ini", &rules)
        .unwrap()
        .symbols
        .counter("Hit")
        .unwrap();
    let mut f = fixture(&rules, 7);
    let launch = f.launch;
    increment(&mut f, launch);
    let _blocker = spawn_blocker(&mut f, 0);
    step_until(&mut f, 80, |f| counter(f, hit) == 1);
    assert_eq!(counter(&f, f.landed), 0);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Air);
    assert!(!f.sim.debug_node_occupied(node(7)));
}

#[test]
fn flight_override_takes_off_and_returns_to_the_deck() {
    let mut f = fixture(BRIDGE, 7);
    let deck_z = engine_math::terrain_level_z(2);
    let switch = f.switch.unwrap();
    increment(&mut f, switch);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Air);
    assert!(!f.sim.debug_node_occupied(node(7)));
    let mut rose_above_deck = false;
    for _ in 0..5 {
        rose_above_deck |= f.sim.spatial_pose(f.unit).unwrap().z > deck_z;
        f.sim.step(&[]).unwrap();
    }
    assert!(rose_above_deck, "lift target is relative to launch support");
    step_until(&mut f, 120, |f| counter(f, f.landed) == 1);
    assert_ground(&f, 7, deck_z);
}

#[test]
fn controlled_zero_height_descent_lands_on_an_empty_deck_not_under_it() {
    let normalized = BRIDGE.replace("\r\n", "\n");
    let rules = replace_once(&normalized, "PreferredHeight=0.5", "PreferredHeight=0");
    let rules = replace_once(
        &rules,
        "GroundContact=HoverClamp",
        "GroundContact=LandToGrid",
    );
    let mut f = fixture(&rules, 7);
    let switch = f.switch.unwrap();
    increment(&mut f, switch);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Air);
    step_until(&mut f, 80, |f| counter(f, f.landed) == 1);
    assert_ground(&f, 7, engine_math::terrain_level_z(2));
    assert!(!f.sim.debug_node_occupied(node(0)));
}

#[test]
fn controlled_zero_height_descent_waits_above_an_occupied_deck() {
    let normalized = BRIDGE.replace("\r\n", "\n");
    let rules = replace_once(&normalized, "PreferredHeight=0.5", "PreferredHeight=0");
    let rules = replace_once(
        &rules,
        "GroundContact=HoverClamp",
        "GroundContact=LandToGrid",
    );
    let mut f = fixture(&rules, 7);
    let deck_z = engine_math::terrain_level_z(2);
    let switch = f.switch.unwrap();
    increment(&mut f, switch);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Air);
    let blocker = spawn_blocker(&mut f, 7);
    let blocked = f.blocked.unwrap();
    // The intact deck stays the first physical support even while occupied;
    // free ground below it is not a cheaper landing surface.
    step_until(&mut f, 80, |f| counter(f, blocked) == 1);
    assert_eq!(
        f.sim.spatial_pose(f.unit).unwrap().layer,
        Layer::Air,
        "an occupied intact deck must not be crossed to reach free ground"
    );
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().z, deck_z);
    assert_eq!(counter(&f, f.landed), 0);
    assert!(f.sim.debug_movement(f.unit).unwrap().occupied.is_none());
    for _ in 0..10 {
        f.sim.step(&[]).unwrap();
    }
    assert_eq!(counter(&f, blocked), 1);
    assert_eq!(counter(&f, f.landed), 0);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().z, deck_z);
    assert_eq!(
        f.sim
            .debug_movement(blocker)
            .unwrap()
            .occupied
            .unwrap()
            .surface,
        7
    );
    f.sim.step(&[Command::Despawn { entity: blocker }]).unwrap();
    step_until(&mut f, 60, |f| counter(f, f.landed) == 1);
    assert_ground(&f, 7, deck_z);
}

#[test]
fn controlled_zero_height_descent_rechecks_real_support_after_the_deck_closes() {
    let normalized = BRIDGE.replace("\r\n", "\n");
    let rules = replace_once(&normalized, "PreferredHeight=0.5", "PreferredHeight=0");
    let rules = replace_once(
        &rules,
        "GroundContact=HoverClamp",
        "GroundContact=LandToGrid",
    );
    let mut f = fixture(&rules, 7);
    let switch = f.switch.unwrap();
    let close = f.close.unwrap();
    increment(&mut f, switch);
    increment(&mut f, close);
    step_until(&mut f, 80, |f| counter(f, f.landed) == 1);
    assert_ground(&f, 0, SimFixed::from_int(0));
    assert!(!f.sim.debug_node_occupied(node(7)));
}

#[test]
fn blocked_deck_landing_revalidates_ground_after_the_deck_closes() {
    let normalized = BRIDGE.replace("\r\n", "\n");
    let rules = replace_once(&normalized, "PreferredHeight=0.5", "PreferredHeight=0");
    let rules = replace_once(
        &rules,
        "GroundContact=HoverClamp",
        "GroundContact=LandToGrid",
    );
    let mut f = fixture(&rules, 7);
    let deck_z = engine_math::terrain_level_z(2);
    let switch = f.switch.unwrap();
    increment(&mut f, switch);
    let blocker = spawn_blocker(&mut f, 7);
    let blocked = f.blocked.unwrap();
    let close = f.close.unwrap();
    step_until(&mut f, 80, |f| counter(f, blocked) == 1);
    assert_eq!(
        (
            f.sim.spatial_pose(f.unit).unwrap().layer,
            f.sim.spatial_pose(f.unit).unwrap().z
        ),
        (Layer::Air, deck_z)
    );
    f.sim
        .step(&[
            Command::Despawn { entity: blocker },
            Command::AddCounter {
                target: ScopeTarget::Entity(f.unit),
                counter: close,
                delta: 1,
            },
        ])
        .unwrap();
    step_until(&mut f, 60, |f| counter(f, f.landed) == 1);
    assert_ground(&f, 0, SimFixed::from_int(0));
    assert_eq!(counter(&f, blocked), 1);
    assert!(!f.sim.debug_node_occupied(node(7)));
}

#[test]
fn bridge_flight_move_uses_deck_relative_waypoint_altitude() {
    let normalized = BRIDGE.replace("\r\n", "\n");
    let rules = replace_once(&normalized, "To=0,0", "To=2,0");
    let mut f = fixture_with_width(&rules, 7, 3);
    let deck_z = engine_math::terrain_level_z(2);
    let switch = f.switch.unwrap();
    increment(&mut f, switch);
    f.sim
        .step(&[Command::Move {
            house: HouseId(0),
            entities: vec![f.unit],
            target: CellCoord { x: 1, y: 0 },
            append: false,
        }])
        .unwrap();
    step_until(&mut f, 12, |f| {
        let pose = f.sim.spatial_pose(f.unit).unwrap();
        pose.layer == Layer::Air
            && pose.position.cell_floor() == CellCoord { x: 1, y: 0 }
            && pose.z > deck_z
            && f.sim
                .movement_status(f.unit)
                .is_some_and(|status| status.ready)
    });
    step_until(&mut f, 80, |f| counter(f, f.landed) == 1);
    let pose = f.sim.spatial_pose(f.unit).unwrap();
    assert_eq!(
        (
            pose.layer,
            pose.surface_id,
            pose.position.cell_floor(),
            pose.z
        ),
        (Layer::Ground, 7, CellCoord { x: 1, y: 0 }, deck_z)
    );
}

fn assert_falls_through_deck_before_landing(f: &mut Fixture) {
    let deck_z = engine_math::terrain_level_z(2);
    step_until(f, 80, |f| {
        let pose = f.sim.spatial_pose(f.unit).unwrap();
        pose.layer == Layer::Air && pose.z < deck_z
    });
    assert_eq!(
        counter(f, f.landed),
        0,
        "crossing the deck must not land early"
    );
    step_until(f, 80, |f| counter(f, f.landed) == 1);
    assert_ground(f, 0, SimFixed::from_int(0));
}

#[test]
fn closed_deck_drops_to_ground_only_after_crossing_it() {
    let mut f = fixture(BRIDGE, 7);
    let launch = f.launch;
    increment(&mut f, launch);
    let close = f.close.unwrap();
    increment(&mut f, close);
    assert_falls_through_deck_before_landing(&mut f);
    assert!(!f.sim.debug_node_occupied(node(7)));
}

#[test]
fn occupied_deck_keeps_a_falling_body_above_ground_without_displacing_blocker() {
    let mut f = fixture(BRIDGE, 7);
    let deck_z = engine_math::terrain_level_z(2);
    let launch = f.launch;
    increment(&mut f, launch);
    let blocker = spawn_blocker(&mut f, 7);
    let blocked = f.blocked.unwrap();
    step_until(&mut f, 80, |f| counter(f, blocked) == 1);
    let pose = f.sim.spatial_pose(f.unit).unwrap();
    assert_eq!(
        (pose.layer, pose.z),
        (Layer::Air, deck_z),
        "an occupied intact deck is physical support, not a hole to the ground"
    );
    assert_eq!(counter(&f, f.landed), 0);
    assert!(f.sim.debug_movement(f.unit).unwrap().occupied.is_none());
    for _ in 0..10 {
        f.sim.step(&[]).unwrap();
        assert_eq!(f.sim.spatial_pose(f.unit).unwrap().z, deck_z);
        assert_eq!(counter(&f, blocked), 1);
    }
    let occupied = f.sim.debug_movement(blocker).unwrap().occupied.unwrap();
    assert_eq!((occupied.surface, occupied.cell), (7, CELL));
    assert_eq!(counter(&f, f.landed), 0);
    f.sim.step(&[Command::Despawn { entity: blocker }]).unwrap();
    step_until(&mut f, 60, |f| counter(f, f.landed) == 1);
    assert_ground(&f, 7, deck_z);
    assert!(!f.sim.debug_node_occupied(node(0)));
}

#[test]
fn both_surfaces_blocked_stops_on_the_deck_and_resumes_when_it_frees() {
    let mut f = fixture(BRIDGE, 7);
    let deck_z = engine_math::terrain_level_z(2);
    let launch = f.launch;
    increment(&mut f, launch);
    let deck_blocker = spawn_blocker(&mut f, 7);
    let ground_blocker = spawn_blocker(&mut f, 0);
    let blocked = f.blocked.unwrap();
    step_until(&mut f, 80, |f| counter(f, blocked) == 1);
    let pose = f.sim.spatial_pose(f.unit).unwrap();
    assert_eq!((pose.layer, pose.z), (Layer::Air, deck_z));
    assert!(f.sim.debug_movement(f.unit).unwrap().occupied.is_none());
    for _ in 0..5 {
        f.sim.step(&[]).unwrap();
    }
    assert_eq!(counter(&f, blocked), 1);
    assert_eq!(counter(&f, f.landed), 0);
    // Freeing the lower floor must not pull a stalled body through the deck.
    f.sim
        .step(&[Command::Despawn {
            entity: ground_blocker,
        }])
        .unwrap();
    for _ in 0..5 {
        f.sim.step(&[]).unwrap();
    }
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Air);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().z, deck_z);
    assert_eq!(counter(&f, blocked), 1);
    assert_eq!(counter(&f, f.landed), 0);
    // Releasing the real upper support lets the waiting body land on it.
    f.sim
        .step(&[Command::Despawn {
            entity: deck_blocker,
        }])
        .unwrap();
    step_until(&mut f, 60, |f| counter(f, f.landed) == 1);
    assert_ground(&f, 7, deck_z);
    assert!(!f.sim.debug_node_occupied(node(0)));
}

#[test]
fn impulse_below_deck_cannot_land_on_a_higher_surface() {
    let mut f = fixture(BRIDGE, 0);
    let low = f.low.unwrap();
    increment(&mut f, low);
    let deck_z = engine_math::terrain_level_z(2);
    assert_eq!(f.sim.spatial_pose(f.unit).unwrap().layer, Layer::Air);
    for _ in 0..80 {
        let pose = f.sim.spatial_pose(f.unit).unwrap();
        assert!(pose.z < deck_z, "the lower launch must stay below the deck");
        if pose.layer == Layer::Ground {
            break;
        }
        f.sim.step(&[]).unwrap();
    }
    assert_ground(&f, 0, SimFixed::from_int(0));
    assert!(!f.sim.debug_node_occupied(node(7)));
}

#[test]
fn occupied_deck_never_swaps_to_free_ground_at_a_neighbor_cell() {
    let mut f = fixture_on_map(BRIDGE, 7, 2, false);
    let deck_z = engine_math::terrain_level_z(2);
    let launch = f.launch;
    increment(&mut f, launch);
    let blocker = spawn_blocker(&mut f, 7);
    let blocked = f.blocked.unwrap();
    step_until(&mut f, 80, |f| counter(f, blocked) == 1);
    for _ in 0..10 {
        f.sim.step(&[]).unwrap();
    }
    let pose = f.sim.spatial_pose(f.unit).unwrap();
    assert_eq!(
        (pose.layer, pose.z),
        (Layer::Air, deck_z),
        "a blocked specified deck must not be swapped for free ground nearby"
    );
    assert!(!f.sim.debug_node_occupied(node(0)));
    assert_eq!(counter(&f, f.landed), 0);
    assert_eq!(counter(&f, blocked), 1);
    f.sim.step(&[Command::Despawn { entity: blocker }]).unwrap();
    step_until(&mut f, 60, |f| counter(f, f.landed) == 1);
    assert_ground(&f, 7, deck_z);
}

#[test]
fn blocked_deck_relands_on_a_free_neighbor_of_the_same_surface() {
    let normalized = BRIDGE.replace("\r\n", "\n");
    let rules = replace_once(&normalized, "To=0,0", "To=1,0");
    let mut f = fixture_on_map(&rules, 7, 2, false);
    let deck_z = engine_math::terrain_level_z(2);
    let launch = f.launch;
    increment(&mut f, launch);
    let _blocker = spawn_blocker(&mut f, 7);
    step_until(&mut f, 80, |f| counter(f, f.landed) == 1);
    let pose = f.sim.spatial_pose(f.unit).unwrap();
    assert_eq!(
        (
            pose.layer,
            pose.surface_id,
            pose.position.cell_floor(),
            pose.z
        ),
        (Layer::Ground, 7, CellCoord { x: 1, y: 0 }, deck_z)
    );
    let lease = f.sim.debug_movement(f.unit).unwrap().occupied.unwrap();
    assert_eq!((lease.surface, lease.cell), (7, CellCoord { x: 1, y: 0 }));
    assert!(!f.sim.debug_node_occupied(node(0)));
}

#[test]
fn automatic_landing_uses_the_actual_top_surface_of_the_candidate_cell() {
    let normalized = BRIDGE.replace("\r\n", "\n");
    let rules = replace_once(&normalized, "From=0,0", "From=1,0");
    let rules = replace_once(&rules, "To=0,0", "To=1,0");
    let rules = replace_once(&rules, "Height=2", "Height=0");
    let mut f = fixture_on_map(&rules, 0, 2, false);
    let launch = f.launch;
    increment(&mut f, launch);
    let _blocker = spawn_blocker(&mut f, 0);
    step_until(&mut f, 80, |f| counter(f, f.landed) == 1);
    let pose = f.sim.spatial_pose(f.unit).unwrap();
    assert_eq!(
        (
            pose.layer,
            pose.surface_id,
            pose.position.cell_floor(),
            pose.z
        ),
        (
            Layer::Ground,
            7,
            CellCoord { x: 1, y: 0 },
            SimFixed::from_int(0)
        ),
        "ordinary landing search must recheck each candidate cell's real top surface"
    );
    let lease = f.sim.debug_movement(f.unit).unwrap().occupied.unwrap();
    assert_eq!((lease.surface, lease.cell), (7, CellCoord { x: 1, y: 0 }));
}

#[test]
fn two_falling_units_contend_for_one_landing_slot_and_the_loser_resumes() {
    let compiled = compile_ini("vector-surface-race.ini", &BRIDGE.replace("\r\n", "\n")).unwrap();
    let unit_template = compiled.symbols.template("Unit").unwrap();
    let launch = compiled.symbols.counter("Launch").unwrap();
    let landed = compiled.symbols.counter("Landed").unwrap();
    let blocked = compiled.symbols.counter("Blocked").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(vec![(
            CELL,
            TerrainCell {
                ramp: 0,
                height: 0,
                edges: 15,
                land_type: 0,
                blocked: false,
            },
        )])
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
    let spawn_on_deck = Command::SpawnOnSurface {
        template: unit_template,
        house: HouseId(0),
        position: position(),
        surface_id: 7,
    };
    sim.step(std::slice::from_ref(&spawn_on_deck)).unwrap();
    let first = sim.entities().next().unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(first),
        counter: launch,
        delta: 1,
    }])
    .unwrap();
    sim.step(&[spawn_on_deck]).unwrap();
    let second = sim.entities().find(|&id| id != first).unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(second),
        counter: launch,
        delta: 1,
    }])
    .unwrap();
    let deck_z = engine_math::terrain_level_z(2);
    let count =
        |sim: &Sim, entity, counter| sim.counter(ScopeTarget::Entity(entity), counter).unwrap();
    let mut winner = None;
    for _ in 0..120 {
        sim.step(&[]).unwrap();
        let first_landed = count(&sim, first, landed);
        let second_landed = count(&sim, second, landed);
        assert!(
            first_landed + second_landed <= 1,
            "only one contender owns the last slot"
        );
        if first_landed + second_landed == 1 {
            winner = Some(if first_landed == 1 { first } else { second });
            break;
        }
    }
    let winner = winner.expect("one contender lands on the free deck");
    let loser = if winner == first { second } else { first };
    assert_eq!(count(&sim, loser, landed), 0);
    for _ in 0..80 {
        if count(&sim, loser, blocked) == 1 {
            break;
        }
        sim.step(&[]).unwrap();
        assert_eq!(count(&sim, loser, landed), 0);
    }
    assert_eq!(count(&sim, loser, blocked), 1);
    let waiting = sim.spatial_pose(loser).unwrap();
    assert_eq!((waiting.layer, waiting.z), (Layer::Air, deck_z));
    for _ in 0..20 {
        sim.step(&[]).unwrap();
        assert_eq!(
            count(&sim, loser, blocked),
            1,
            "waiting must not repeat the event"
        );
        assert_eq!(count(&sim, loser, landed), 0);
        assert_eq!(sim.spatial_pose(loser).unwrap().z, deck_z);
    }
    sim.step(&[Command::Despawn { entity: winner }]).unwrap();
    let mut landed_again = false;
    for _ in 0..80 {
        sim.step(&[]).unwrap();
        if count(&sim, loser, landed) == 1 {
            landed_again = true;
            break;
        }
    }
    assert!(
        landed_again,
        "a released slot lets the failed contender retry"
    );
    let pose = sim.spatial_pose(loser).unwrap();
    assert_eq!(
        (
            pose.layer,
            pose.surface_id,
            pose.position.cell_floor(),
            pose.z
        ),
        (Layer::Ground, 7, CELL, deck_z)
    );
    let lease = sim.debug_movement(loser).unwrap().occupied.unwrap();
    assert_eq!((lease.surface, lease.cell), (7, CELL));
    assert_eq!(count(&sim, loser, blocked), 1);
}

#[test]
fn deck_impulse_replays_the_same_frame_hashes() {
    let mut first = fixture(BRIDGE, 7);
    let mut second = fixture(BRIDGE, 7);
    assert_eq!(first.sim.state_hash(), second.sim.state_hash());
    let a = first.launch;
    let b = second.launch;
    increment(&mut first, a);
    increment(&mut second, b);
    for _ in 0..80 {
        assert_eq!(first.sim.state_hash(), second.sim.state_hash());
        if counter(&first, first.landed) == 1 {
            break;
        }
        first.sim.step(&[]).unwrap();
        second.sim.step(&[]).unwrap();
    }
    assert_ground(&first, 7, engine_math::terrain_level_z(2));
    assert_ground(&second, 7, engine_math::terrain_level_z(2));
}
