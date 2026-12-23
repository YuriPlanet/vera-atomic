// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! M10-3 D2: recoverable service slots, ownership transfer and fair auto-production.
use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, Position, PresentationEvent,
    ScopeTarget, Sim,
};

const RULES: &str = "\
[Tag:DeckClient]
[Counter:Credits]
Scope=House
Min=0
Max=1000
Initial=100
[Counter:Payload]
Scope=Entity
Min=0
Max=1
Initial=1
[Counter:RankXP]
Scope=Entity
Min=0
Max=100
Initial=0
[Counter:Hurt]
Scope=Entity
Min=0
Max=1
Initial=0
[Counter:Shots]
Scope=House
Min=0
Max=100
Initial=0
[Filter:Enemy]
AllowRelation=Enemy
RequireTags=Victim
[SearchArea:Aim]
Radius=8
TargetFilter=Enemy
[QueueManager:Wing]
Scope=Entity
Capacity=3
ExitOffsets=Offset(1,0),Offset(-1,0),Offset(0,1)
Service.Offset=Offset3(0,0,0)
Service.ClientTag=DeckClient
Service.Resource=Payload
Service.Period=150
Service.Pulse=Replenish
Service.Dispatch=10
Service.Release=20
Service.OffMap=yes
Service.Dependent=yes
Service.MaintainFull=yes
Service.VacancyDelay=600
[QueueManager:SoloWing]
Scope=Entity
Capacity=1
ExitOffsets=Offset(1,0)
Service.Offset=Offset3(0,0,0)
Service.ClientTag=DeckClient
Service.Resource=Payload
Service.Period=150
Service.Pulse=Replenish
Service.Dispatch=10
Service.Release=20
Service.OffMap=yes
Service.Dependent=yes
Service.MaintainFull=yes
Service.VacancyDelay=400
[Event:Replenish]
Event=OnCustomSignal(Replenish)
Effect=Eff_AddCounter(Self,Payload,1),Eff_Heal(Self,MaxHP(Self))
[Event:HurtEvent]
Event=OnCounterChanged(Hurt)
Effect=Eff_DealDamage(Self,30)
[Event:Fired]
Event=OnFire
Condition=Cond_HasTag(Target,Victim)
Effect=Eff_AddCounter(OwnerHouse,Shots,1)
[Locomotor:Hull]
Mode=Ground
SpeedPerTick=1
TurnSpeed=0.25
Surfaces=Ground
SpeedByLand=Clear(1)
[Locomotor:WingFlight]
Mode=Flight
SpeedPerTick=0.25
TurnSpeed=0.03125
MinSpeedPerTick=0.015625
FlightGuidance=Course
ApproachTolerance=0.5
ApproachAlignment=0.98
PreferredHeight=2
LiftRate=0.25
Thrust=0.015625
GroundContact=HoverClamp
[Entity:Platform]
Locomotor=Hull
Vitality.MaxHP=800
Abilities=CarrierAirGroup
[Ability:CarrierAirGroup]
TriggerMode=Vacancy
QueueManager=Wing
ProduceEntity=Drone
ProductPlacement=Exit
[Entity:SoloPlatform]
Locomotor=Hull
Vitality.MaxHP=600
Abilities=SoloAirGroup
[Ability:SoloAirGroup]
TriggerMode=Vacancy
QueueManager=SoloWing
ProduceEntity=Drone
ProductPlacement=Exit
[Entity:Drone]
Locomotor=WingFlight
Vitality.MaxHP=75
Vision.Radius=2
Tags=DeckClient
Counters=Payload,RankXP
Events=Replenish,HurtEvent,Fired
Abilities=Strike
[Ability:Strike]
TriggerMode=Auto
SearchArea=Aim
Cooldown=10
CostMode=PayOnCast
Cost=Payload(1)
Effects=Eff_DealDamage(Target,1)
[Entity:Victim]
Vitality.MaxHP=500
Tags=Victim
[Entity:Captor]
Abilities=Capture
[Ability:Capture]
TriggerMode=Active
CastSteps=Pick
[CastStep:Pick]
Input=Entity
Effects=Eff_TransferOwner(Target,CasterHouse)
";

#[test]
fn managed_slot_ownership_and_rebuild_timing_are_unambiguous() {
    for (old, new) in [
        (
            "Abilities=CarrierAirGroup",
            "Abilities=CarrierAirGroup,SoloAirGroup",
        ),
        ("QueueManager=Wing", "QueueManager=Wing\nCost=Credits(1)"),
        ("QueueManager=Wing", "QueueManager=Wing\nChargeTime=90"),
        (
            "QueueManager=Wing",
            "QueueManager=Wing\nEffects=Eff_AddCounter(OwnerHouse,Credits,1)",
        ),
        ("Service.Release=20", "Service.Release=0"),
        ("Service.Dispatch=10", "Service.Dispatch=0"),
        ("Capacity=3", "Capacity=0"),
        ("Service.VacancyDelay=600", "Service.Replace=600"),
        ("Service.VacancyDelay=600", "Service.VacancyDelay=0"),
        ("TriggerMode=Vacancy", "TriggerMode=Active"),
        ("TriggerMode=Vacancy", "TriggerMode=Vacancy,Auto"),
        ("TriggerMode=Vacancy", "TriggerMode=Auto"),
        ("Service.VacancyDelay=600", "Service.QueueVacancies=yes"),
    ] {
        assert!(
            compile_ini("invalid-service.ini", &RULES.replace(old, new)).is_err(),
            "{new}"
        );
    }
}

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..24)
                .flat_map(|x| {
                    (0..24).map(move |y| {
                        (
                            CellCoord { x, y },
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
    )
}

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn setup() -> (Sim, Symbols) {
    configured(RULES)
}

fn configured(rules: &str) -> (Sim, Symbols) {
    let compiled = compile_ini("d2-service.ini", rules).unwrap();
    let sim = Sim::try_new_on_map(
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
        map(),
    )
    .unwrap();
    let mut sim = sim;
    sim.set_presentation_enabled(true);
    (sim, compiled.symbols)
}

fn spawn(sim: &mut Sim, symbols: &Symbols, name: &str, house: u32, x: i32, y: i32) -> EntityId {
    let before: Vec<_> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: position(x, y),
    }])
    .unwrap();
    sim.entities().find(|id| !before.contains(id)).unwrap()
}

fn drones(sim: &Sim, symbols: &Symbols) -> Vec<EntityId> {
    let template = symbols.template("Drone").unwrap();
    sim.entities()
        .filter(|&id| sim.template(id) == Some(template))
        .collect()
}

fn step_until(sim: &mut Sim, limit: u32, mut done: impl FnMut(&Sim) -> bool) -> bool {
    for _ in 0..limit {
        if done(sim) {
            return true;
        }
        sim.step(&[]).unwrap();
    }
    done(sim)
}

fn payload(sim: &Sim, symbols: &Symbols, id: EntityId) -> Option<i64> {
    sim.counter(ScopeTarget::Entity(id), symbols.counter("Payload").unwrap())
}

fn fired_sources(events: &[PresentationEvent]) -> Vec<EntityId> {
    events
        .iter()
        .filter_map(|event| match event {
            PresentationEvent::WeaponFired { source, .. } => Some(*source),
            _ => None,
        })
        .collect()
}

#[test]
fn managed_wing_slots_are_off_map_parked_and_release_in_order_with_group_orders() {
    let (mut sim, symbols) = setup();
    let platform = spawn(&mut sim, &symbols, "Platform", 0, 4, 4);
    let target = spawn(&mut sim, &symbols, "Victim", 1, 10, 4);
    sim.step(&[]).unwrap();
    let mut wing = drones(&sim, &symbols);
    wing.sort_unstable();
    assert_eq!(wing.len(), 3, "the service host owns three slots");
    for &id in &wing {
        assert!(sim.is_alive(id));
        assert_eq!(sim.spatial_pose(id), None, "parked slots are off-map");
        assert_eq!(payload(&sim, &symbols, id), Some(1));
    }
    let mut rendered = Vec::new();
    sim.visit_render_entities(|entity| rendered.push(entity.entity));
    assert!(wing.iter().all(|id| !rendered.contains(id)), "not pickable");
    assert_eq!(
        sim.step(&[Command::ForceAttack {
            house: HouseId(0),
            entities: vec![platform],
            target: AbilityTarget::Entity(target),
        }])
        .unwrap(),
        4
    );
    let mut released = std::collections::BTreeMap::new();
    let mut fired = std::collections::BTreeSet::new();
    for _ in 0..400 {
        let frame = sim.step(&[]).unwrap();
        let events: Vec<_> = sim.presentation_events().to_vec();
        for source in fired_sources(&events) {
            if wing.contains(&source) {
                fired.insert(source);
            }
        }
        for &id in &wing {
            if !released.contains_key(&id) && sim.spatial_pose(id).is_some() {
                released.insert(id, frame);
            }
        }
        if fired.len() == 3 && released.len() == 3 {
            break;
        }
    }
    assert_eq!(released.len(), 3, "all three wing members take off");
    let times: Vec<u64> = released.values().copied().collect();
    for pair in times.windows(2) {
        assert!(
            pair[1] >= pair[0] + 20,
            "release cadence must stay separated: {times:?}"
        );
    }
    assert_eq!(
        fired.len(),
        3,
        "departed members all receive the group order"
    );
    assert!(sim.health(target).unwrap().0 < 500);
}

#[test]
fn managed_slots_follow_a_moving_platform_through_landing_and_release() {
    let (mut sim, symbols) = setup();
    let platform = spawn(&mut sim, &symbols, "Platform", 0, 4, 4);
    let target = spawn(&mut sim, &symbols, "Victim", 1, 14, 4);
    let wing = drones(&sim, &symbols);
    assert_eq!(wing.len(), 3);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![platform],
        target: CellCoord { x: 8, y: 4 },
        append: false,
    }])
    .unwrap();
    assert!(step_until(&mut sim, 100, |sim| {
        sim.position(platform)
            .is_some_and(|pose| pose.cell_floor() == (CellCoord { x: 8, y: 4 }))
    }));
    assert!(wing.iter().all(|&id| sim.spatial_pose(id).is_none()));
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![platform],
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    assert!(step_until(&mut sim, 80, |sim| {
        wing.iter().any(|&id| sim.spatial_pose(id).is_some())
    }));
    let released = wing
        .iter()
        .copied()
        .find(|&id| sim.spatial_pose(id).is_some())
        .unwrap();
    let host_cell = sim.position(platform).unwrap().cell_floor();
    let drone_cell = sim.spatial_pose(released).unwrap().position.cell_floor();
    assert!(
        matches!(
            (drone_cell.x - host_cell.x, drone_cell.y - host_cell.y),
            (1, 0) | (-1, 0) | (0, 1)
        ),
        "release uses the platform's current relative slot, host={host_cell:?}, drone={drone_cell:?}"
    );
    sim.step(&[Command::Stop {
        house: HouseId(0),
        entities: vec![platform],
    }])
    .unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![platform],
        target: CellCoord { x: 10, y: 4 },
        append: false,
    }])
    .unwrap();
    assert!(step_until(&mut sim, 400, |sim| {
        sim.position(platform)
            .is_some_and(|pose| pose.cell_floor() == (CellCoord { x: 10, y: 4 }))
            && wing.iter().all(|&id| sim.spatial_pose(id).is_none())
    }));
    assert!(step_until(&mut sim, 100, |sim| sim.is_alive(released)));
    // Releasing again from the new position still lands in a current slot.
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![platform],
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    assert!(step_until(&mut sim, 300, |sim| {
        wing.iter().any(|&id| sim.spatial_pose(id).is_some())
    }));
    let host_cell = sim.position(platform).unwrap().cell_floor();
    let released = wing
        .iter()
        .copied()
        .find(|&id| sim.spatial_pose(id).is_some())
        .unwrap();
    let drone_cell = sim.spatial_pose(released).unwrap().position.cell_floor();
    assert!(matches!(
        (drone_cell.x - host_cell.x, drone_cell.y - host_cell.y),
        (1, 0) | (-1, 0) | (0, 1)
    ));
}

#[test]
fn damaged_full_wing_member_recalls_for_maintenance_and_keeps_rank() {
    let (mut sim, symbols) = setup();
    let platform = spawn(&mut sim, &symbols, "Platform", 0, 4, 4);
    let target = spawn(&mut sim, &symbols, "Victim", 1, 10, 4);
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![platform],
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    assert!(step_until(&mut sim, 60, |sim| {
        drones(sim, &symbols)
            .iter()
            .any(|&id| sim.spatial_pose(id).is_some())
    }));
    let drone = drones(&sim, &symbols)
        .into_iter()
        .find(|&id| sim.spatial_pose(id).is_some())
        .unwrap();
    sim.step(&[
        Command::Stop {
            house: HouseId(0),
            entities: vec![platform],
        },
        Command::AddCounter {
            target: ScopeTarget::Entity(drone),
            counter: symbols.counter("RankXP").unwrap(),
            delta: 7,
        },
        Command::AddCounter {
            target: ScopeTarget::Entity(drone),
            counter: symbols.counter("Hurt").unwrap(),
            delta: 1,
        },
    ])
    .unwrap();
    assert_eq!(sim.health(drone), Some((45, 75)));
    assert_eq!(payload(&sim, &symbols, drone), Some(1));
    assert!(
        step_until(&mut sim, 300, |sim| sim.spatial_pose(drone).is_none()),
        "recalled member returns off-map"
    );
    assert!(
        sim.is_alive(drone),
        "maintenance reuses the original airframe"
    );
    let landed = sim.frame();
    for _ in 0..149 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(drone), Some((45, 75)));
    sim.step(&[]).unwrap();
    assert_eq!(sim.frame(), landed + 150);
    assert_eq!(sim.health(drone), Some((75, 75)));
    assert_eq!(payload(&sim, &symbols, drone), Some(1));
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(drone),
            symbols.counter("RankXP").unwrap()
        ),
        Some(7),
        "rank survives maintenance"
    );
}

fn prepare_capture(sim: &mut Sim, symbols: &Symbols, house: HouseId, captor: EntityId) {
    sim.step(&[Command::RequestAbility {
        house,
        caster: captor.into(),
        ability: symbols.ability("Capture").unwrap(),
    }])
    .unwrap();
}

fn finish_capture(sim: &mut Sim, house: HouseId, captor: EntityId, target: EntityId) -> u64 {
    let cast = sim
        .cast_sessions(captor)
        .into_iter()
        .next()
        .expect("capture waiting for target")
        .id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house,
        caster: captor.into(),
        cast,
        target: AbilityTarget::Entity(target),
    }])
    .unwrap()
}

#[test]
fn owner_change_reschedules_only_live_slots_and_destroyer_uses_its_own_rebuild_delay() {
    let (mut sim, symbols) = setup();
    let platform = spawn(&mut sim, &symbols, "Platform", 0, 4, 4);
    let target = spawn(&mut sim, &symbols, "Victim", 1, 10, 4);
    let captor_one = spawn(&mut sim, &symbols, "Captor", 1, 2, 4);
    let captor_zero = spawn(&mut sim, &symbols, "Captor", 0, 2, 2);
    let wing = drones(&sim, &symbols);
    assert_eq!(wing.len(), 3);
    let doomed = wing[2];
    simulate_to(&mut sim, 499);
    assert_eq!(
        sim.step(&[Command::Despawn { entity: doomed }]).unwrap(),
        500
    );
    // Let the wing be in the air across the ownership change.
    simulate_to(&mut sim, 950);
    sim.step(&[Command::ForceAttack {
        house: HouseId(0),
        entities: vec![platform],
        target: AbilityTarget::Entity(target),
    }])
    .unwrap();
    assert!(step_until(&mut sim, 100, |sim| {
        wing.iter()
            .any(|&id| sim.is_alive(id) && sim.spatial_pose(id).is_some())
    }));
    simulate_to(&mut sim, 998);
    prepare_capture(&mut sim, &symbols, HouseId(1), captor_one);
    assert_eq!(sim.frame(), 999);
    assert_eq!(
        finish_capture(&mut sim, HouseId(1), captor_one, platform),
        1000
    );
    assert_eq!(sim.owner(platform), Some(HouseId(1)));
    let alive: Vec<_> = wing
        .iter()
        .copied()
        .filter(|&id| sim.is_alive(id))
        .collect();
    assert!(
        alive.is_empty(),
        "old leases are revoked immediately: {alive:?}"
    );
    // Second transfer at 1050 must not reset the already rebuilding slot.
    simulate_to(&mut sim, 1048);
    prepare_capture(&mut sim, &symbols, HouseId(0), captor_zero);
    assert_eq!(
        finish_capture(&mut sim, HouseId(0), captor_zero, platform),
        1050
    );
    assert_eq!(sim.owner(platform), Some(HouseId(0)));
    simulate_to(&mut sim, 1099);
    assert!(
        drones(&sim, &symbols).is_empty(),
        "slot 2 remains due at 1100, not 1050 + 600"
    );
    sim.step(&[]).unwrap();
    assert_eq!(sim.frame(), 1100);
    let replaced = drones(&sim, &symbols);
    assert_eq!(
        replaced.len(),
        1,
        "third slot rebuilds at its original 1100"
    );
    assert_eq!(sim.owner(replaced[0]), Some(HouseId(0)));
    assert_eq!(sim.spatial_pose(replaced[0]), None);
    let first_deadline = 1600;
    simulate_to(&mut sim, first_deadline - 1);
    assert_eq!(drones(&sim, &symbols).len(), 1);
    sim.step(&[]).unwrap();
    assert_eq!(
        drones(&sim, &symbols).len(),
        3,
        "first two slots rebuild together"
    );
    assert_eq!(sim.frame(), first_deadline);

    // The destroyer counterpart uses a 400 frame replacement delay.
    let (mut sim, symbols) = setup();
    let solo = spawn(&mut sim, &symbols, "SoloPlatform", 0, 4, 4);
    let captor = spawn(&mut sim, &symbols, "Captor", 1, 2, 4);
    let drone = drones(&sim, &symbols);
    assert_eq!(drone.len(), 1);
    simulate_to(&mut sim, 998);
    prepare_capture(&mut sim, &symbols, HouseId(1), captor);
    assert_eq!(finish_capture(&mut sim, HouseId(1), captor, solo), 1000);
    assert!(!sim.is_alive(drone[0]));
    assert!(step_until(&mut sim, 500, |sim| sim.frame() == 1399));
    assert!(drones(&sim, &symbols).is_empty());
    sim.step(&[]).unwrap();
    assert_eq!(sim.frame(), 1400);
    assert_eq!(
        drones(&sim, &symbols).len(),
        1,
        "destroyer slot rebuilds at 1400"
    );
}

#[test]
fn lost_platform_cancels_pending_rebuilds_and_reuses_the_slot_cleanly() {
    let (mut sim, symbols) = setup();
    let platform = spawn(&mut sim, &symbols, "Platform", 0, 4, 4);
    let wing = drones(&sim, &symbols);
    assert_eq!(wing.len(), 3);
    assert!(
        step_until(&mut sim, 600, |sim| sim.frame() >= 499)
            .then_some(())
            .is_some()
    );
    sim.step(&[Command::Despawn { entity: wing[2] }]).unwrap();
    let dead_at = sim.frame();
    simulate_to(&mut sim, 600);
    sim.step(&[Command::Despawn { entity: platform }]).unwrap();
    assert!(drones(&sim, &symbols).is_empty());
    simulate_to(&mut sim, dead_at + 700);
    assert!(
        drones(&sim, &symbols).is_empty(),
        "dead carrier cancels pending replacement slots"
    );
    // Reusing the same slot starts a fresh wing rather than resurrecting old deadlines.
    let replacement = spawn(&mut sim, &symbols, "Platform", 0, 4, 4);
    sim.step(&[]).unwrap();
    assert_eq!(sim.owner(replacement), Some(HouseId(0)));
    assert_eq!(drones(&sim, &symbols).len(), 3);
}

fn simulate_to(sim: &mut Sim, frame: u64) {
    while sim.frame() < frame {
        sim.step(&[]).unwrap();
    }
}

#[test]
fn manual_production_cannot_bypass_a_service_rebuild() {
    let (mut sim, symbols) = setup();
    let host = spawn(&mut sim, &symbols, "SoloPlatform", 0, 4, 4);
    sim.step(&[]).unwrap();
    let entity = drones(&sim, &symbols)[0];
    sim.step(&[Command::Despawn { entity }]).unwrap();
    let loss = sim.frame();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: host.into(),
        ability: symbols.ability("SoloAirGroup").unwrap(),
    }])
    .unwrap();
    simulate_to(&mut sim, loss + 399);
    assert!(drones(&sim, &symbols).is_empty());
    sim.step(&[]).unwrap();
    assert_eq!(drones(&sim, &symbols).len(), 1);
}

#[path = "m10_3_d2_service/vacancies.rs"]
mod vacancies;
