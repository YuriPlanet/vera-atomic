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
SpeedPerTick=0.25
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
    let issue = |house, caster: engine_sim::EntityId| Command::RequestAbility {
        house: HouseId(house),
        caster: caster.into(),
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
            caster: host.into(),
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

#[test]
fn service_and_standard_exits_share_surface_filters_before_birth() {
    for service in [false, true] {
        for mask in ["Ground", "Water"] {
            let input = RULES
                .replace(
                    "Abilities=Dispatch",
                    &format!("Abilities=Dispatch\nExitSurfaces={mask}"),
                )
                .lines()
                .filter(|l| service || !l.starts_with("Service."))
                .collect::<Vec<_>>()
                .join("\n");
            let (mut sim, s) = setup(&input);
            sim.step(&[spawn(&s, "Hub", 0, 1, 1)]).unwrap();
            let host = sim.entities().next().unwrap();
            let ability = s.ability("Dispatch").unwrap();
            let unavailable = service && mask == "Water";
            assert_eq!(
                sim.observe_production_batch_capacity(HouseId(0), host, ability),
                Ok(if unavailable { 0 } else { 4 })
            );
            sim.step(&[Command::RequestAbility {
                house: HouseId(0),
                caster: host.into(),
                ability,
            }])
            .unwrap();
            for _ in 0..12 {
                sim.step(&[]).unwrap();
            }
            assert_eq!(
                sim.entities()
                    .filter(|&e| sim.template(e) == s.template("Drone"))
                    .count(),
                usize::from(mask == "Ground")
            );
            assert_eq!(
                sim.counter(
                    ScopeTarget::House(HouseId(0)),
                    s.counter("Credits").unwrap()
                ),
                Some(if unavailable { 100 } else { 90 })
            );
            assert_eq!(
                sim.production_queue(host).len(),
                usize::from(!service && mask == "Water")
            );
        }
    }
}

#[test]
fn simultaneous_rehomes_compete_for_one_live_slot_and_release_it_on_loss() {
    let single = RULES.replace(",Offset(1,0),Offset(0,1),Offset(1,1)", "");
    for scope in ["Entity", "House"] {
        let rules = single.replace(
            "[QueueManager:Bays]",
            &format!("[QueueManager:Bays]\nScope={scope}"),
        );
        assert_rehome_competition(&rules);
    }
}

fn assert_rehome_competition(rules: &str) {
    let (mut sim, s) = setup(rules);
    sim.step(&[
        spawn(&s, "Hub", 0, 0, 0),
        spawn(&s, "Hub", 0, 1, 1),
        spawn(&s, "Hub", 0, 2, 2),
    ])
    .unwrap();
    let hubs: Vec<_> = sim.entities().collect();
    let ability = s.ability("Dispatch").unwrap();
    let order = |caster: engine_sim::EntityId| Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability,
    };
    sim.step(&[order(hubs[0]), order(hubs[1])]).unwrap();
    for _ in 0..6 {
        sim.step(&[]).unwrap();
    }
    let drones: Vec<_> = sim
        .entities()
        .filter(|&id| sim.template(id) == s.template("Drone"))
        .collect();
    assert_eq!(drones.len(), 2);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: drones.clone(),
        target: engine_map::CellCoord { x: 4, y: 4 },
        append: false,
    }])
    .unwrap();
    for _ in 0..6 {
        sim.step(&[]).unwrap();
    }
    let vacancy = |world: &engine_sim::Sim| {
        world
            .observe_production_batch_capacity(HouseId(0), hubs[2], ability)
            .unwrap()
    };
    assert_eq!(vacancy(&sim), 1);
    let remove = |entity| Command::Despawn { entity };
    sim.step(&[remove(hubs[0]), remove(hubs[1])]).unwrap();
    for _ in 0..45 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.is_alive(drones[0]));
    assert!(!sim.is_alive(drones[1]));
    assert_eq!(
        sim.spatial_pose(drones[0]).unwrap().position.cell_floor(),
        engine_map::CellCoord { x: 2, y: 2 }
    );
    assert_eq!(vacancy(&sim), 0);
    sim.step(&[remove(drones[0])]).unwrap();
    assert_eq!(vacancy(&sim), 1);
    sim.step(&[order(hubs[2])]).unwrap();
    assert_eq!(vacancy(&sim), 0);
}

#[test]
fn service_retry_releases_capacity_on_capture_and_never_revives_a_reused_client_slot() {
    let rules = RULES.replace("Service.Period=3", "Service.Period=3\nService.RetryDelay=4")
        + "[Entity:Captor]\nAbilities=Capture\n[Ability:Capture]\nTriggerMode=Active\nCastSteps=Pick\n\
        [CastStep:Pick]\nInput=Entity\nEffects=Eff_TransferOwner(Target,CasterHouse)\n";
    let (mut sim, s) = setup(&rules);
    sim.step(&[spawn(&s, "Hub", 0, 0, 0), spawn(&s, "Captor", 1, 3, 3)])
        .unwrap();
    let ids = sim.entities().collect::<Vec<_>>();
    let [host, captor] = [ids[0], ids[1]];
    let dispatch = s.ability("Dispatch").unwrap();
    let train = Command::RequestAbility {
        house: HouseId(0),
        caster: host.into(),
        ability: dispatch,
    };
    sim.step(&[train.clone(), train.clone(), train]).unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    let drones: Vec<_> = sim
        .entities()
        .filter(|&e| sim.template(e) == s.template("Drone"))
        .collect();
    assert_eq!(drones.len(), 3);
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: drones[..2].to_vec(),
        target: engine_map::CellCoord { x: 4, y: 4 },
        append: false,
    }])
    .unwrap();
    for _ in 0..6 {
        sim.step(&[]).unwrap();
    }
    let capture = |sim: &mut engine_sim::Sim, who, agent: engine_sim::EntityId| {
        sim.step(&[Command::RequestAbility {
            house: HouseId(who),
            caster: agent.into(),
            ability: s.ability("Capture").unwrap(),
        }])
        .unwrap();
        sim.step(&[Command::SelectAbilityTarget {
            house: HouseId(who),
            caster: agent.into(),
            stage: 0,
            attempt: 0,
            cast: sim.cast_sessions(agent)[0].id,
            target: engine_sim::AbilityTarget::Entity(host),
        }])
        .unwrap();
    };
    capture(&mut sim, 1, captor);
    assert_eq!(sim.owner(host), Some(HouseId(1)));
    assert_eq!(
        sim.observe_production_batch_capacity(HouseId(1), host, dispatch),
        Ok(4)
    );
    assert!(drones[..2].iter().all(|&e| sim.is_alive(e)));
    assert!(!sim.is_alive(drones[2]));
    sim.step(&[
        Command::Despawn { entity: drones[1] },
        spawn(&s, "Captor", 0, 3, 2),
    ])
    .unwrap();
    let replacement = sim
        .entities()
        .find(|&e| sim.template(e) == s.template("Captor") && sim.owner(e) == Some(HouseId(0)))
        .unwrap();
    assert_ne!(replacement, drones[1]);
    for _ in 0..18 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.observe_production_batch_capacity(HouseId(1), host, dispatch),
        Ok(4)
    );
    capture(&mut sim, 0, replacement);
    for _ in 0..45 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.observe_production_batch_capacity(HouseId(0), host, dispatch),
        Ok(3)
    );
    assert_eq!(sim.spatial_pose(drones[0]).unwrap().z.to_bits(), 1 << 32);
    assert!(sim.is_alive(replacement));
    sim.step(&[Command::Despawn { entity: host }]).unwrap();
    assert!(!sim.is_alive(drones[0]));
    assert!(sim.is_alive(replacement));
}

#[test]
fn a_full_work_queue_does_not_consume_unreserved_pads() {
    let rules = RULES
        .replace("Capacity=4", "Capacity=1")
        .replace("Concurrency=4", "Concurrency=1")
        .replace("ChargeTime=2", "ChargeTime=8");
    let (mut sim, s) = setup(&rules);
    sim.step(&[spawn(&s, "Hub", 0, 0, 0), spawn(&s, "Hub", 0, 2, 2)])
        .unwrap();
    let hosts = sim.entities().collect::<Vec<_>>();
    let order = |i: usize| Command::RequestAbility {
        house: HouseId(0),
        caster: hosts[i].into(),
        ability: s.ability("Dispatch").unwrap(),
    };
    sim.step(&[order(0)]).unwrap();
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    let drone = sim
        .entities()
        .find(|&e| sim.template(e) == s.template("Drone"))
        .unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![drone],
        target: engine_map::CellCoord { x: 4, y: 4 },
        append: false,
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    sim.step(&[order(1), Command::Despawn { entity: hosts[0] }])
        .unwrap();
    assert_eq!(sim.production_queue(hosts[1]).len(), 1);
    // The returning client takes the first pad before the outstanding
    // order finishes. Waiting for a free workstation would reverse them.
    for _ in 0..45 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.is_alive(drone));
    assert_eq!(
        sim.spatial_pose(drone).unwrap().position.cell_floor(),
        engine_map::CellCoord { x: 2, y: 2 }
    );
}

#[test]
fn service_retry_respects_full_sites_and_real_queued_reservations() {
    let rules = RULES
        .replace("Service.Period=3", "Service.Period=3\nService.RetryDelay=4")
        .replace(",Offset(1,0),Offset(0,1),Offset(1,1)", "")
        .replace("Capacity=4", "Scope=House\nCapacity=4")
        .replace("ChargeTime=2", "ChargeTime=8");
    let (mut sim, s) = setup(&rules);
    sim.step(&[spawn(&s, "Hub", 0, 0, 0), spawn(&s, "Hub", 0, 2, 2)])
        .unwrap();
    let hosts = sim.entities().collect::<Vec<_>>();
    let ability = s.ability("Dispatch").unwrap();
    let train = |i: usize| Command::RequestAbility {
        house: HouseId(0),
        caster: hosts[i].into(),
        ability,
    };
    sim.step(&[train(0)]).unwrap();
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    let drone = sim
        .entities()
        .find(|&e| sim.template(e) == s.template("Drone"))
        .unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![drone],
        target: engine_map::CellCoord { x: 4, y: 4 },
        append: false,
    }])
    .unwrap();
    for _ in 0..5 {
        sim.step(&[]).unwrap();
    }
    sim.step(&[train(1)]).unwrap();
    sim.step(&[
        Command::Despawn { entity: hosts[0] },
        Command::AddCounter {
            target: ScopeTarget::Entity(drone),
            counter: s.counter("Energy").unwrap(),
            delta: -1,
        },
    ])
    .unwrap();
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.is_alive(drone));
    let second = sim
        .entities()
        .find(|&e| sim.template(e) == s.template("Drone") && e != drone)
        .unwrap();
    let energy = |sim: &engine_sim::Sim| {
        sim.counter(ScopeTarget::Entity(drone), s.counter("Energy").unwrap())
    };
    assert_eq!(
        energy(&sim),
        Some(0),
        "unassigned clients must not receive service"
    );
    let free = |sim: &engine_sim::Sim| {
        sim.observe_production_batch_capacity(HouseId(0), hosts[1], ability)
    };
    sim.step(&[Command::Despawn { entity: second }]).unwrap();
    for _ in 0..2 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(free(&sim), Ok(1), "slot not yet requested");
    sim.step(&[]).unwrap();
    assert_eq!(free(&sim), Ok(0), "slot retained on retry tick");
    for _ in 0..46 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.spatial_pose(drone).unwrap().position.cell_floor(),
        engine_map::CellCoord { x: 2, y: 2 }
    );
    assert_eq!(energy(&sim), Some(1));
    assert_eq!(
        sim.counter(
            ScopeTarget::House(HouseId(0)),
            s.counter("Credits").unwrap()
        ),
        Some(80)
    );
}
