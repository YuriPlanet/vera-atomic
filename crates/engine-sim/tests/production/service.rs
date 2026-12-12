// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::tile_resources::{map, spawn};
use engine_sim::{Command, HouseId, ScopeTarget};
fn setup(rules: &str) -> (engine_sim::Sim, engine_schema::Symbols) {
    let rules = engine_schema::compile_ini("services.ini", rules).unwrap();
    let setup = (0..2)
        .map(|side| engine_sim::HouseSetup {
            side,
            alliance: side,
        })
        .collect();
    (
        engine_sim::Sim::try_new_on_map(rules.rules, setup, map()).unwrap(),
        rules.symbols,
    )
}
const RULES: &str = "
[Tag:Worker]
[Counter:Energy]
Scope=Entity
Min=0
Max=1
Initial=1
[Counter:Credits]
Scope=House
Min=0
Max=100
Initial=100
[QueueManager:Bays]
Capacity=4
Concurrency=4
ExitOffsets=Offset(0,0),Offset(1,0),Offset(0,1),Offset(1,1)
Service.ClientTag=Worker
Service.Offset=Offset3(0.25,-0.25,1)
Service.Facing=16384
Service.Period=3
Service.Pulse=Fill
Service.Resource=Energy
[Event:Fill]
Event=OnCustomSignal(Fill)
Effect=Eff_AddCounter(Self,Energy,1)
[Entity:Hub]
Abilities=Dispatch
[Ability:Dispatch]
TriggerMode=Active
ChargeTime=2
QueueManager=Bays
ProductPlacement=Exit
StartCondition=Cond_ValueLT(Side(OwnerHouse),1)
CostMode=Prepay
Cost=Credits(10)
ProduceEntity=Drone
[Locomotor:Hover]
Mode=Flight
Speed=16
PreferredHeight=2
LiftRate=0.25
GroundContact=HoverClamp
[Entity:Drone]
Tags=Worker
Locomotor=Hover
Counters=Energy
Events=Fill
";
#[test]
fn service_claims_include_orders_and_release_with_clients() {
    let (mut sim, s) = setup(RULES);
    sim.step(&[spawn(&s, "Hub", 0, 1, 1), spawn(&s, "Hub", 1, 4, 4)])
        .unwrap();
    let mut ids = sim.entities();
    let host = ids.next().unwrap();
    let other = ids.next().unwrap();
    drop(ids);
    let ability = s.ability("Dispatch").unwrap();
    let issue = |house, caster| Command::RequestAbility {
        house: HouseId(house),
        caster,
        ability,
    };
    sim.step(&[
        issue(1, other),
        issue(0, host),
        issue(0, host),
        issue(0, host),
        issue(0, host),
        issue(0, host),
    ])
    .unwrap();
    let capacity = |sim: &engine_sim::Sim| {
        sim.observe_production_batch_capacity(HouseId(0), host, ability)
            .unwrap()
    };
    assert_eq!(capacity(&sim), 0);
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    let drones = sim
        .entities()
        .filter(|&id| sim.template(id) == s.template("Drone"))
        .collect::<Vec<_>>();
    assert_eq!(drones.len(), 4);
    for &id in &drones {
        let p = sim.spatial_pose(id).unwrap();
        assert_eq!(p.position.x.to_bits() & 0xffff_ffff, 3 << 30);
        assert_eq!(p.position.y.to_bits() & 0xffff_ffff, 1 << 30);
        assert_eq!(sim.facing(id), Some(16384));
    }
    assert_eq!(capacity(&sim), 0);
    for (house, amount) in [(0, 60), (1, 100)] {
        assert_eq!(
            sim.counter(
                ScopeTarget::House(HouseId(house)),
                s.counter("Credits").unwrap()
            ),
            Some(amount)
        );
    }
    let drain: Vec<_> = drones
        .iter()
        .map(|&entity| Command::AddCounter {
            target: ScopeTarget::Entity(entity),
            counter: s.counter("Energy").unwrap(),
            delta: -1,
        })
        .collect();
    sim.step(&drain).unwrap();
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    for &id in &drones {
        assert_eq!(sim.spatial_pose(id).unwrap().z.to_bits(), 1 << 32);
        assert_eq!(
            sim.counter(ScopeTarget::Entity(id), s.counter("Energy").unwrap()),
            Some(1)
        );
    }
    sim.step(&[Command::Despawn { entity: drones[0] }]).unwrap();
    assert_eq!(capacity(&sim), 1);
    sim.step(&[Command::Despawn { entity: host }]).unwrap();
    for _ in 0..2 {
        sim.step(&[]).unwrap();
    }
    assert!(drones.iter().all(|&id| !sim.is_alive(id)));
}

#[test]
fn airborne_claim_rehomes_to_owned_vacancy_or_is_lost() {
    for alternative in [true, false] {
        let (mut sim, s) = setup(RULES);
        sim.step(&[spawn(&s, "Hub", 0, 0, 0)]).unwrap();
        let host = sim.entities().next().unwrap();
        sim.step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: host,
            ability: s.ability("Dispatch").unwrap(),
        }])
        .unwrap();
        for _ in 0..6 {
            sim.step(&[]).unwrap();
        }
        let drone = sim
            .entities()
            .find(|&id| sim.template(id) == s.template("Drone"))
            .unwrap();
        sim.step(&[spawn(&s, "Hub", u32::from(!alternative), 2, 2)])
            .unwrap();
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![drone],
            target: engine_map::CellCoord { x: 4, y: 4 },
            append: false,
        }])
        .unwrap();
        for _ in 0..6 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.spatial_pose(drone).unwrap().z.to_bits(), 2 << 32);
        sim.step(&[Command::Despawn { entity: host }]).unwrap();
        for _ in 0..45 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.is_alive(drone), alternative);
        if alternative {
            let pose = sim.spatial_pose(drone).unwrap();
            assert_eq!(
                pose.position.cell_floor(),
                engine_map::CellCoord { x: 2, y: 2 }
            );
            assert_eq!(pose.z.to_bits(), 1 << 32);
        }
    }
}
