// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{
    Command, EntityId, HouseId, HouseSetup, Layer, MovementDiagnosticKind, Position, ScopeTarget,
    Sim,
};
use std::sync::Arc;

fn cell(x: i32, y: i32) -> CellCoord {
    CellCoord { x, y }
}
fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}
type FlightFixture = (
    Sim,
    EntityId,
    EntityId,
    engine_schema::CounterId,
    engine_schema::TagId,
    engine_schema::TagId,
);

fn setup(profile: &str) -> FlightFixture {
    setup_with_fall(profile, "SpeedPerTick=0.78125\nGravity=0.5")
}

fn setup_with_fall(profile: &str, fall: &str) -> FlightFixture {
    flight_fixture(profile, fall, "", 6)
}

fn flight_fixture(profile: &str, fall: &str, orders: &str, range: u32) -> FlightFixture {
    let ini = format!(
        "\
[Tag:Victim]\n[Tag:Landed]\n[Tag:Blocked]\n\
[Counter:Switch]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Locomotor:Air]\nMode=Flight\n{profile}\n\
[Locomotor:Fall]\nMode=Flight\n{fall}\n\
[Status:Falling]\nOverrideLocomotor=Fall\n\
[Event:BeginFall]\nEvent=OnCounterChanged(Switch)\nCondition=Cond_ValueGT(Counter(Self,Switch),0)\nEffect=Eff_ApplyStatus(Self,Falling)\n\
[Event:EndFall]\nEvent=OnCounterChanged(Switch)\nCondition=Cond_ValueLT(Counter(Self,Switch),1)\nEffect=Eff_RemoveStatus(Self,Falling)\n\
[Event:Landing]\nEvent=OnLanded\nEffect=Eff_SetTag(Self,Landed,true)\n\
[Event:BlockedLanding]\nEvent=OnLandingBlocked\nEffect=Eff_SetTag(Self,Blocked,true)\n\
[Entity:Plane]\n{orders}\nLocomotor=Air\nAbilities=Fire\nCounters=Switch\nEvents=BeginFall,EndFall,Landing,BlockedLanding\n\
[Entity:Target]\nVitality.MaxHP=100\nTags=Victim\n\
[SearchArea:Range]\nRadius={range}\n\
[Filter:Enemy]\nAllowRelation=Enemy\nRequireTags=Victim\n\
[Ability:Fire]\nSearchArea=Range\nTargetFilter=Enemy\nTriggerMode=Auto\nCooldown=100\nEffects=Eff_DealDamage(Target,10)\n"
    );
    let compiled = compile_ini("air-flight.ini", &ini).unwrap();
    let plane = compiled.symbols.template("Plane").unwrap();
    let target = compiled.symbols.template("Target").unwrap();
    let switch = compiled.symbols.counter("Switch").unwrap();
    let landed = compiled.symbols.tag("Landed").unwrap();
    let blocked = compiled.symbols.tag("Blocked").unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..4)
                .flat_map(|y| {
                    (0..8).map(move |x| {
                        (
                            cell(x, y),
                            TerrainCell {
                                ramp: 0,
                                land_type: 0,
                                height: 0,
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
            template: plane,
            house: HouseId(0),
            position: position(1, 1),
        },
        Command::Spawn {
            template: target,
            house: HouseId(1),
            position: position(3, 1),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    (sim, ids[0], ids[1], switch, landed, blocked)
}

#[test]
fn ordered_hover_pursuit_is_opt_in_and_holds_at_weapon_range_during_reload() {
    for (orders, pursues) in [("", false), ("AttackMove.Pursue=yes", true)] {
        let (mut sim, plane, target, ..) = flight_fixture(
            "SpeedPerTick=0.25\nMinSpeedPerTick=0\nPreferredHeight=2\nLiftRate=0.5",
            "SpeedPerTick=0.78125\nGravity=0.5",
            orders,
            1,
        );
        sim.step(&[Command::Attack {
            house: HouseId(0),
            entities: vec![plane],
            target,
        }])
        .unwrap();
        for _ in 0..16 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(
            sim.position(plane),
            Some(position(if pursues { 2 } else { 1 }, 1))
        );
        assert_eq!(
            sim.health(target),
            Some((if pursues { 90 } else { 100 }, 100))
        );
    }
}

#[test]
fn hover_spawns_in_air_can_fire_and_obeys_move_patrol_stop() {
    let (mut sim, plane, target, _, _, _) =
        setup("SpeedPerTick=0.78125\nMinSpeedPerTick=0\nPreferredHeight=2\nLiftRate=0.5");
    let pose = sim.spatial_pose(plane).unwrap();
    assert_eq!(pose.layer, Layer::Air);
    assert_eq!(pose.z, SimFixed::from_int(2));
    assert_eq!(sim.health(target), Some((90, 100)));
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![plane],
        target: cell(5, 1),
        append: false,
    }])
    .unwrap();
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(plane), Some(position(5, 1)));
    assert!(sim.movement_status(plane).unwrap().ready);
    sim.step(&[Command::Patrol {
        house: HouseId(0),
        entities: vec![plane],
        points: vec![cell(4, 1), cell(6, 1)],
        append: false,
    }])
    .unwrap();
    for _ in 0..16 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.movement_status(plane).unwrap().cycles > 0);
    sim.step(&[Command::Stop {
        house: HouseId(0),
        entities: vec![plane],
    }])
    .unwrap();
    let stopped = sim.position(plane).unwrap();
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.position(plane), Some(stopped));
}

#[test]
fn status_disables_lift_and_landing_event_does_not_destroy_entity() {
    let (mut sim, plane, _, switch, landed, _) =
        setup("SpeedPerTick=0.78125\nMinSpeedPerTick=0\nPreferredHeight=2\nLiftRate=0.5");
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(plane),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.has_tag(ScopeTarget::Entity(plane), landed));
    assert_eq!(sim.spatial_pose(plane).unwrap().layer, Layer::Ground);
}

#[test]
fn terrain_sweep_on_vertical_descent_dispatches_landed() {
    let (mut sim, plane, _, switch, landed, _) = setup_with_fall(
        "SpeedPerTick=0.78125\nMinSpeedPerTick=0\nPreferredHeight=2\nLiftRate=0.5",
        "SpeedPerTick=0.78125\nGravity=0.5\nBlockedByTerrain=yes",
    );
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(plane),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.has_tag(ScopeTarget::Entity(plane), landed));
    assert_eq!(sim.spatial_pose(plane).unwrap().layer, Layer::Ground);
}

#[test]
fn blocked_landing_stays_airborne_until_an_authored_lift_recovery() {
    let (mut sim, plane, target, switch, _, blocked) =
        setup("SpeedPerTick=0.78125\nMinSpeedPerTick=0\nPreferredHeight=2\nLiftRate=0.5");
    let target_template = sim.template(target).unwrap();
    let fill: Vec<_> = (0..4)
        .flat_map(|y| {
            (0..8).filter_map(move |x| {
                ((x, y) != (3, 1)).then_some(Command::Spawn {
                    template: target_template,
                    house: HouseId(1),
                    position: position(x, y),
                })
            })
        })
        .collect();
    sim.step(&fill).unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(plane),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.has_tag(ScopeTarget::Entity(plane), blocked));
    let blocked_pose = sim.spatial_pose(plane).unwrap();
    assert_eq!(blocked_pose.layer, Layer::Air);
    assert_eq!(blocked_pose.z, SimFixed::from_int(0));
    for _ in 0..2 {
        sim.step(&[]).unwrap();
        assert_eq!(sim.spatial_pose(plane), Some(blocked_pose));
    }
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(plane),
        counter: switch,
        delta: -1,
    }])
    .unwrap();
    assert!(sim.spatial_pose(plane).unwrap().z > SimFixed::from_int(0));
    assert_eq!(sim.spatial_pose(plane).unwrap().layer, Layer::Air);
}

#[test]
fn minimum_speed_flight_keeps_moving_and_turning_without_a_destination() {
    let (mut sim, plane, _, _, _, _) = setup(
        "SpeedPerTick=0.78125\nMinSpeedPerTick=0.390625\nFlightGuidance=Course\nSteeringGain=0.1\nPreferredHeight=2\nLiftRate=0.5\nCirclingRadius=2",
    );
    let start = sim.position(plane).unwrap();
    let facing = sim.facing(plane).unwrap();
    for _ in 0..8 {
        sim.step(&[]).unwrap();
    }
    assert_ne!(sim.position(plane), Some(start));
    assert_ne!(sim.facing(plane), Some(facing));
    assert_eq!(sim.spatial_pose(plane).unwrap().layer, Layer::Air);
}

#[test]
fn fixed_wing_stays_in_bounds_and_accepts_a_new_order_near_an_edge() {
    let (mut sim, plane, _, _, _, _) = setup(
        "SpeedPerTick=0.78125\nMinSpeedPerTick=0.390625\nFlightGuidance=Course\nSteeringGain=0.1\nPreferredHeight=2\nLiftRate=0.5\nCirclingRadius=2",
    );
    let mut limited = false;
    for _ in 0..200 {
        sim.step(&[]).unwrap();
        let cell = sim.position(plane).unwrap().cell_floor();
        assert!((0..8).contains(&cell.x) && (0..4).contains(&cell.y));
        limited |= sim
            .movement_diagnostics()
            .iter()
            .any(|d| d.kind == MovementDiagnosticKind::AirBoundary);
    }
    assert!(limited, "turn space too small must be diagnosable");
    let before = sim.position(plane).unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![plane],
        target: cell(4, 2),
        append: false,
    }])
    .unwrap();
    let mut moved = false;
    for _ in 0..80 {
        sim.step(&[]).unwrap();
        let position = sim.position(plane).unwrap();
        let cell = position.cell_floor();
        assert!((0..8).contains(&cell.x) && (0..4).contains(&cell.y));
        moved |= position != before;
    }
    assert!(
        moved,
        "a legal new order can recover from the boundary hold"
    );
}

#[test]
fn air_templates_reject_ground_blueprints_and_multicell_footprints() {
    for fields in [
        "Blueprint=yes\nFootprint=Offset(0,0)",
        "Footprint=Rect(2,2)",
    ] {
        let ini =
            format!("[Locomotor:Air]\nMode=Flight\n[Entity:Plane]\nLocomotor=Air\n{fields}\n");
        assert!(compile_ini("invalid-flight.ini", &ini).is_err());
    }
}

#[test]
fn unsupported_status_override_pauses_with_a_visible_profile_diagnostic() {
    let (mut sim, plane, _, switch, _, _) = setup_with_fall(
        "SpeedPerTick=0.78125\nPreferredHeight=2\nLiftRate=0.5",
        "SpeedPerTick=0.78125\nScatter=1",
    );
    let before = sim.spatial_pose(plane).unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(plane),
        counter: switch,
        delta: 1,
    }])
    .unwrap();
    assert_eq!(sim.spatial_pose(plane), Some(before));
    assert!(
        sim.movement_diagnostics()
            .iter()
            .any(|diagnostic| diagnostic.kind == MovementDiagnosticKind::AirProfile)
    );
}

#[test]
fn landing_search_radius_belongs_to_the_descent_profile() {
    for radius in [0, 1] {
        let (mut sim, plane, target, switch, landed, blocked) = setup_with_fall(
            "SpeedPerTick=0.78125\nPreferredHeight=2\nLiftRate=0.5",
            &format!("SpeedPerTick=0.78125\nGravity=0.5\nLandingRadius={radius}"),
        );
        sim.step(&[
            Command::Spawn {
                template: sim.template(target).unwrap(),
                house: HouseId(1),
                position: position(1, 1),
            },
            Command::AddCounter {
                target: ScopeTarget::Entity(plane),
                counter: switch,
                delta: 1,
            },
        ])
        .unwrap();
        for _ in 0..6 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.has_tag(ScopeTarget::Entity(plane), landed), radius == 1);
        assert_eq!(
            sim.has_tag(ScopeTarget::Entity(plane), blocked),
            radius == 0
        );
    }
}
