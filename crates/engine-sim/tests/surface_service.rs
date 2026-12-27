// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! The same dock can recharge equipment or repair a hull. Only the INI
//! controls product, cost, beneficiary and completion.

mod test_support;

use engine_map::{CellCoord, SurfaceId, SurfaceNode};
use engine_schema::{Symbols, compile_ini};
use engine_sim::{AbilityTarget, Command, EntityId, HouseId, ScopeTarget, Sim};
use test_support::{position, setup, spawn};

const INI: &str = r#"
[Locomotor:Travel]
Mode=Ground
SpeedPerTick=0.25
[Counter:Wallet]
Scope=House
Min=0
Max=1000
Initial=2
[Counter:Charge]
Scope=Entity
Min=0
Max=3
Initial=0
[Counter:Visits]
Scope=Entity
Min=0
Max=255
Initial=0
[Entity:Van]
Locomotor=Travel
Abilities=Dock
Vitality.MaxHP=40
Counters=Charge,Visits
[Entity:Wall]
Vitality.MaxHP=50
[Entity:Owner]
Abilities=Claim
[Ability:Claim]
TriggerMode=Active
CastSteps=Take
[CastStep:Take]
Input=Entity
Effects=Eff_TransferOwner(Target,CasterHouse)
[Entity:Station]
Footprint=Rect(3,3)
Footprint.Passable=Offset(1,1),Offset(2,1)
Service.Slots=Offset(1,1)
Service.Period=5
Service.Pulse=Refill
Service.CompleteCondition=Full
Vitality.MaxHP=100
[Condition:Full]
Op=Cond_ValueGTE(Counter(Self,Charge),3)
[Event:Refill]
Global=yes
Event=OnCustomSignal(Refill)
Condition=Cond_HasTag(Source,Station),Cond_ValueGTE(Counter(OwnerHouse,Wallet),2)
Effect=Eff_AddCounter(OwnerHouse,Wallet,-2),Eff_AddCounter(Self,Charge,1)
[Filter:Friend]
AllowRelation=Ally
RequireTags=Station
Condition=Cond_ValueLT(Counter(Self,Charge),3)
[Ability:Dock]
TriggerMode=Active
CastSteps=ApproachDock
[CastStep:ApproachDock]
Input=Entity
Context=yes
Approach=Service
TargetFilter=Friend
Effects=Eff_AddCounter(Self,Visits,1)
"#;

const BAY: CellCoord = CellCoord { x: 7, y: 7 };

fn fixture() -> (Sim, Symbols, EntityId, EntityId) {
    let (mut sim, s) = setup(INI);
    sim.step(&[
        spawn(s.template("Station").unwrap(), 1, 6, 6),
        spawn(s.template("Van").unwrap(), 0, 12, 7),
    ])
    .unwrap();
    let van = find(&sim, &s, "Van");
    let host = find(&sim, &s, "Station");
    assert!(sim.context_cast(HouseId(0), van, host).is_none());
    sim.step(&[Command::SetAlliance {
        house: HouseId(1),
        alliance: 0,
    }])
    .unwrap();
    (sim, s, van, host)
}

fn find(sim: &Sim, s: &Symbols, name: &str) -> EntityId {
    sim.entities()
        .find(|&e| sim.template(e) == s.template(name))
        .unwrap()
}

fn value(sim: &Sim, s: &Symbols, owner: ScopeTarget, key: &str) -> i64 {
    sim.counter(owner, s.counter(key).unwrap()).unwrap()
}

fn charge(sim: &Sim, s: &Symbols, v: EntityId) -> i64 {
    value(sim, s, ScopeTarget::Entity(v), "Charge")
}

fn cash(sim: &Sim, s: &Symbols, h: u32) -> i64 {
    value(sim, s, ScopeTarget::House(HouseId(h)), "Wallet")
}

fn fund(sim: &mut Sim, s: &Symbols, delta: i64) {
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(HouseId(0)),
        counter: s.counter("Wallet").unwrap(),
        delta,
    }])
    .unwrap();
}

fn use_on(sim: &mut Sim, s: &Symbols, client: EntityId, host: EntityId, ability: &str) {
    let house = sim.owner(client).unwrap();
    let caster = client.into();
    let ability = s.ability(ability).unwrap();
    sim.step(&[Command::RequestAbility {
        house,
        caster,
        ability,
    }])
    .unwrap();
    let cast = sim.cast_sessions(client)[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        house,
        caster,
        cast,
        stage: 0,
        attempt: 0,
        target: AbilityTarget::Entity(host),
    }])
    .unwrap();
}

fn occupy(sim: &Sim, cell: CellCoord) -> bool {
    sim.debug_node_occupied(SurfaceNode {
        surface: SurfaceId(0),
        cell,
    })
}

fn tick(sim: &mut Sim, n: usize) {
    for _ in 0..n {
        sim.step(&[]).unwrap();
    }
}

fn dock(sim: &mut Sim, s: &Symbols, v: EntityId, host: EntityId) {
    assert_eq!(sim.context_cast(HouseId(0), v, host), s.ability("Dock"));
    use_on(sim, s, v, host, "Dock");
    for _ in 0..90 {
        if charge(sim, s, v) > 0 {
            break;
        }
        let previous = sim.position(v).unwrap();
        tick(sim, 1);
        let now = sim.position(v).unwrap();
        assert!(now.x.to_bits().abs_diff(previous.x.to_bits()) <= (1 << 30) + 1);
        assert!(now.y.to_bits().abs_diff(previous.y.to_bits()) <= (1 << 30) + 1);
    }
    assert_eq!(
        sim.position(v),
        Some(position(7, 7)),
        "{:?}",
        sim.ability_diagnostics()
    );
    assert_eq!(value(sim, s, ScopeTarget::Entity(v), "Visits"), 1);
    assert_eq!(charge(sim, s, v), 1);
    assert_eq!([cash(sim, s, 0), cash(sim, s, 1)], [0, 2]);
    assert!(occupy(sim, BAY));
}

#[test]
fn real_entry_is_exclusive_and_honours_owner_payment_and_service_interval() {
    let (mut sim, s, v, host) = fixture();
    assert!(occupy(&sim, CellCoord { x: 6, y: 7 }));
    assert!(!occupy(&sim, BAY));
    tick(&mut sim, 20);
    assert_eq!(charge(&sim, &s, v), 0);
    dock(&mut sim, &s, v, host);
    sim.step(&[spawn(s.template("Van").unwrap(), 0, 11, 7)])
        .unwrap();
    let waiting = sim
        .entities()
        .find(|&e| e != v && sim.template(e) == s.template("Van"))
        .unwrap();
    assert!(sim.context_cast(HouseId(0), waiting, host).is_none());
    tick(&mut sim, 9);
    assert_eq!(charge(&sim, &s, v), 1);
    fund(&mut sim, &s, 4);
    tick(&mut sim, 3);
    assert_eq!(charge(&sim, &s, v), 1);
    tick(&mut sim, 1);
    assert_eq!(charge(&sim, &s, v), 2);
    tick(&mut sim, 4);
    assert_eq!(charge(&sim, &s, v), 2);
    tick(&mut sim, 1);
    assert_eq!(charge(&sim, &s, v), 3);
    tick(&mut sim, 70);
    assert!(sim.position(v).unwrap().cell_floor().x >= 9);
    assert_eq!([cash(&sim, &s, 0), cash(&sim, &s, 1)], [0, 2]);
    assert!(!occupy(&sim, BAY));
    assert_eq!(
        sim.context_cast(HouseId(0), waiting, host),
        s.ability("Dock")
    );
}

#[test]
fn blocked_departure_never_recharges_again_and_retries_after_the_exit_clears() {
    let (mut sim, s, v, host) = fixture();
    dock(&mut sim, &s, v, host);
    sim.step(&[spawn(s.template("Wall").unwrap(), 0, 9, 7)])
        .unwrap();
    let wall = find(&sim, &s, "Wall");
    fund(&mut sim, &s, 20);
    tick(&mut sim, 60);
    assert_eq!(charge(&sim, &s, v), 3);
    assert_eq!(cash(&sim, &s, 0), 16);
    assert_eq!(sim.position(v), Some(position(7, 7)));
    sim.step(&[Command::Despawn { entity: wall }]).unwrap();
    tick(&mut sim, 60);
    assert!(!occupy(&sim, BAY));
    assert_eq!(cash(&sim, &s, 0), 16);
}

#[test]
fn changing_authority_cancels_service_without_forging_a_client_loss() {
    for which in 0..5 {
        let (mut sim, s, v, host) = fixture();
        dock(&mut sim, &s, v, host);
        match which {
            0 => {
                sim.step(&[Command::Despawn { entity: host }]).unwrap();
            }
            1 => {
                sim.step(&[Command::SetAlliance {
                    house: HouseId(1),
                    alliance: 1,
                }])
                .unwrap();
            }
            2 => {
                sim.step(&[Command::Stop {
                    house: HouseId(0),
                    entities: vec![v],
                }])
                .unwrap();
            }
            _ => {
                let h = if which == 3 { 0 } else { 1 };
                sim.step(&[spawn(s.template("Owner").unwrap(), h, 11, 11)])
                    .unwrap();
                let owner = find(&sim, &s, "Owner");
                use_on(
                    &mut sim,
                    &s,
                    owner,
                    if which == 3 { host } else { v },
                    "Claim",
                );
                assert_eq!(
                    sim.owner(if which == 3 { host } else { v }),
                    Some(HouseId(h))
                );
            }
        }
        fund(&mut sim, &s, 8);
        tick(&mut sim, 40);
        assert!(sim.is_alive(v));
        assert_eq!(charge(&sim, &s, v), 1, "case {which}");
        assert_eq!([cash(&sim, &s, 0), cash(&sim, &s, 1)], [8, 2]);
    }
}

#[test]
fn reservation_retires_on_abort_or_unreachable_bay() {
    for blocked in [false, true] {
        let (mut sim, s, v, host) = fixture();
        if blocked {
            sim.step(&[spawn(s.template("Wall").unwrap(), 0, 8, 7)])
                .unwrap();
        }
        use_on(&mut sim, &s, v, host, "Dock");
        if !blocked {
            sim.step(&[Command::Stop {
                house: HouseId(0),
                entities: vec![v],
            }])
            .unwrap();
        }
        tick(&mut sim, 90);
        assert_eq!(charge(&sim, &s, v), 0);
        assert_eq!(cash(&sim, &s, 0), 2);
        assert!(sim.cast_sessions(v).is_empty());
        if blocked {
            let blocker = find(&sim, &s, "Wall");
            sim.step(&[Command::Despawn { entity: blocker }]).unwrap();
        }
        dock(&mut sim, &s, v, host);
    }
}

#[test]
fn parallel_slots_use_unique_cells_and_spend_a_shared_wallet_once() {
    let input = INI
        .replace("Offset(1,1),Offset(2,1)", "Offset(1,0),Offset(1,2)")
        .replace(
            "Service.Slots=Offset(1,1)",
            "Service.Slots=Offset(1,0),Offset(1,2)",
        );
    let (mut sim, s) = setup(&input);
    let van = s.template("Van").unwrap();
    sim.step(&[
        spawn(s.template("Station").unwrap(), 0, 6, 6),
        spawn(van, 0, 7, 3),
        spawn(van, 0, 7, 11),
    ])
    .unwrap();
    let station = find(&sim, &s, "Station");
    let guests: Vec<_> = sim
        .entities()
        .filter(|&entity| sim.template(entity) == Some(van))
        .collect();
    let request = |entity: EntityId| Command::RequestAbility {
        house: HouseId(0),
        caster: entity.into(),
        ability: s.ability("Dock").unwrap(),
    };
    sim.step(&[request(guests[0]), request(guests[1])]).unwrap();
    let casts: Vec<_> = guests
        .iter()
        .map(|&entity| Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(0),
            caster: entity.into(),
            cast: sim.cast_sessions(entity)[0].id,
            target: AbilityTarget::Entity(station),
        })
        .collect();
    sim.step(&casts).unwrap();
    tick(&mut sim, 85);
    let mut cells: Vec<_> = guests
        .iter()
        .map(|&id| sim.position(id).unwrap().cell_floor().y)
        .collect();
    cells.sort_unstable();
    assert_eq!(cells, [6, 8]);
    assert_eq!(cash(&sim, &s, 0), 0);
    assert_eq!(
        guests.iter().map(|&id| charge(&sim, &s, id)).sum::<i64>(),
        1
    );
    fund(&mut sim, &s, 10);
    tick(&mut sim, 90);
    for id in guests {
        assert_eq!(charge(&sim, &s, id), 3);
        assert_eq!(value(&sim, &s, ScopeTarget::Entity(id), "Visits"), 1);
    }
    assert_eq!(cash(&sim, &s, 0), 0);
}

#[test]
fn a_walkable_bay_remains_reserved_for_building_placement_until_the_host_is_gone() {
    let (mut sim, s) = setup(&format!(
        "{INI}\n[Entity:Plan]\nBlueprint=yes\nFootprint=Rect(1,1)\n"
    ));
    sim.step(&[
        spawn(s.template("Station").unwrap(), 0, 6, 6),
        spawn(s.template("Plan").unwrap(), 0, 12, 7),
    ])
    .unwrap();
    let plan = find(&sim, &s, "Plan");
    let site = find(&sim, &s, "Station");
    let ok = |sim: &Sim| {
        sim.preview_blueprint_at(HouseId(0), plan, BAY)
            .unwrap()
            .valid
    };
    assert!(!occupy(&sim, BAY));
    assert!(!ok(&sim));
    sim.step(&[Command::Despawn { entity: site }]).unwrap();
    assert!(ok(&sim));
}

#[test]
fn service_requires_a_map() {
    let compiled = compile_ini("service", INI).unwrap();
    let error = Sim::try_new(compiled.rules, 2).err().unwrap();
    assert!(
        format!("{error:?}").contains("surface Service requires a map"),
        "{error:?}"
    );
}

#[test]
fn invalid_passage_service_and_admission_declarations_are_rejected() {
    for (from, to) in [
        ("Service.Slots=Offset(1,1)", "Service.Slots=Offset(0,1)"),
        (
            "Service.Slots=Offset(1,1)",
            "Service.Slots=Offset(1,1),Offset(1,1)",
        ),
        (
            "Footprint.Passable=Offset(1,1),Offset(2,1)",
            "Footprint.Passable=Offset(1,1),Offset(2,1),Offset(3,1)",
        ),
        (
            "Footprint.Passable=Offset(1,1),Offset(2,1)",
            "Footprint.Passable=Offset(1,1),Offset(1,1)",
        ),
        ("Service.Period=5", "Service.Period=0"),
        ("Service.Pulse=Refill", "Service.Pulse=Dock"),
        (
            "Service.CompleteCondition=Full",
            "Service.CompleteCondition=Unknown",
        ),
        ("Service.Slots=Offset(1,1)", ""),
        ("Input=Entity\nContext=yes", "Input=Cell"),
        ("Global=yes", "Global=no"),
        ("Event=OnCustomSignal(Refill)", "Event=OnSpawn"),
        ("CastSteps=ApproachDock", "CastSteps=ApproachDock,Take"),
    ] {
        let invalid = INI.replace(from, to);
        assert_ne!(invalid, INI);
        assert!(compile_ini("negative", &invalid).is_err(), "{to}");
    }
}
