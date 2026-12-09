// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{ModifierKind, Symbols, compile_ini};
use engine_sim::{
    Command, DiagnosticKind, HouseId, HouseSetup, Position, ScopeTarget, Sim, WeaponDiagnosticKind,
};

fn spawn(symbols: &Symbols, name: &str, house: u32, x: i32) -> Command {
    Command::Spawn {
        template: symbols.template(name).unwrap(),
        house: HouseId(house),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    }
}

fn map() -> Arc<StaticMap> {
    Arc::new(
        StaticMap::from_cells(
            (0..8)
                .map(|x| {
                    (
                        CellCoord { x, y: 0 },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
                .collect(),
        )
        .unwrap(),
    )
}

const WEAPON: &str = "\
[Entity:Shooter]
Abilities=Fire
Events=Remember
[Entity:Victim]
Vitality.MaxHP=30
[SearchArea:Range]
Radius=8
[Filter:VictimOnly]
AllowRelation=Enemy
RequireTags=Victim
[Ability:Fire]
SearchArea=Range
TargetFilter=VictimOnly
TriggerMode=Auto
Cooldown=100
Effects=Eff_SpawnEntity(Bolt)
[Locomotor:Flight]
Mode=Ballistic
Trajectory=Linear
Speed=100
[Event:FlightArrived]
Event=OnReachTarget
Effect=Eff_DestroyEntity(Self)
[Event:FlightTimeout]
Event=OnMotionTimeout
Effect=Eff_DestroyEntity(Self)
[Event:Remember]
Event=OnSpawn
Effect=Eff_RecordOwner(Self)
";

fn houses(n: u32) -> Vec<HouseSetup> {
    (0..n)
        .map(|i| HouseSetup {
            side: i,
            alliance: i,
        })
        .collect()
}

#[test]
fn simultaneous_owner_restore_does_not_change_the_firing_house_in_either_slot_order() {
    let ini = WEAPON.replace(
        "Effects=Eff_SpawnEntity(Bolt)",
        "Effects=Eff_RestoreOwner(Self),Eff_SpawnEntity(Bolt)",
    ) + "\
[Entity:Bolt]
Locomotor=Flight
Events=FlightArrived,FlightTimeout
[Entity:Controller]
Events=Capture
[SearchArea:FindShooter]
Radius=4
IndexTag=Shooter
MaxTargets=1
[Event:Capture]
Event=OnSpawn
Effect=Eff_SearchArea(Self,FindShooter,ChangeHouse)
[Effect:ChangeHouse]
Op=Eff_TransferOwner(Target,OwnerHouse)";
    for target_first in [false, true] {
        let c = compile_ini("projectile-payer.ini", &ini).unwrap();
        let rules = c.symbols;
        let mut sim = Sim::try_new_on_map(c.rules, houses(3), map()).unwrap();
        let shooter = spawn(&rules, "Shooter", 0, 1);
        let target = spawn(&rules, "Victim", 2, 6);
        let mut setup = if target_first {
            vec![target, shooter]
        } else {
            vec![shooter, target]
        };
        setup.push(spawn(&rules, "Controller", 1, 2));
        sim.step(&setup).unwrap();
        let owner = |name| {
            let entity = sim
                .entities()
                .find(|&id| sim.template(id) == rules.template(name))
                .unwrap();
            sim.owner(entity)
        };
        assert_eq!(owner("Shooter"), Some(HouseId(0)));
        assert_eq!(owner("Bolt"), Some(HouseId(1)));
    }
}

#[test]
fn in_flight_projectile_cannot_transform_into_a_ground_entity() {
    let ini = WEAPON.to_owned()
        + "\
[Entity:Bolt]
Locomotor=Flight
Events=Schedule,Morph,FlightArrived,FlightTimeout
[Entity:GroundUnit]
[Event:Schedule]
Event=OnSpawn
Effect=Eff_SignalAfter(Self,Morph,1)
[Event:Morph]
Event=OnCustomSignal(Morph)
Effect=Eff_TransformEntity(Self,GroundUnit)";
    let c = compile_ini("projectile-transform.ini", &ini).unwrap();
    let rules = c.symbols;
    let mut sim = Sim::try_new_on_map(c.rules, houses(2), map()).unwrap();
    sim.step(&[
        spawn(&rules, "Shooter", 0, 1),
        spawn(&rules, "Victim", 1, 6),
    ])
    .unwrap();
    let bolt = sim
        .entities()
        .find(|&id| sim.template(id) == rules.template("Bolt"))
        .unwrap();
    for _ in 0..2 {
        sim.step(&[]).unwrap();
    }
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::InvalidTopology)
    );
    assert!(sim.is_alive(bolt));
    assert_eq!(
        sim.spatial_pose(bolt).unwrap().layer,
        engine_sim::Layer::Air
    );
    assert!(
        sim.entities()
            .all(|id| sim.template(id) != rules.template("GroundUnit"))
    );
}

#[test]
fn repeated_host_destruction_cleans_up_its_member_once() {
    let ini = "\
[Entity:Host]
Container.Capacity=1
Counters=Destroy
Events=DestroyHost
[Entity:Passenger]
Events=Board
[Counter:Destroy]
Scope=Entity
Min=0
Max=1
Initial=0
[SearchArea:HostArea]
Radius=3
MaxTargets=1
IndexTag=Host
[Event:Board]
Event=OnSpawn
Effect=Eff_SearchArea(Self,HostArea,Enter)
[Effect:Enter]
Op=Eff_EnterContainer(Self,Target)
[Event:DestroyHost]
Event=OnCounterChanged(Destroy)
Effect=Eff_DestroyEntity(Self),Eff_DestroyEntity(Self)";
    let c = compile_ini("repeated-host-destruction.ini", ini).unwrap();
    let rules = c.symbols;
    let mut sim = Sim::try_new_on_map(c.rules, houses(1), map()).unwrap();
    sim.step(&[
        spawn(&rules, "Host", 0, 1),
        spawn(&rules, "Passenger", 0, 2),
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    assert!(sim.spatial_pose(ids[1]).is_none());
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(ids[0]),
        counter: rules.counter("Destroy").unwrap(),
        delta: 1,
    }])
    .unwrap();
    assert_eq!(sim.entities().count(), 0);
    assert!(sim.diagnostics().is_empty());
}

#[test]
fn destroying_host_and_changing_child_owner_rejects_without_duplicate_refund() {
    let ini = "\
[Tag:Leaked]
[Counter:Money]
Scope=House
Min=0
Max=1100
Initial=1000
[Counter:Capture]
Scope=Entity
Min=0
Max=1
Initial=0
[Counter:Mount]
Scope=Entity
Min=0
Max=1
Initial=0
[Counter:Break]
Scope=Entity
Min=0
Max=1
Initial=0
[Entity:Host]
Events=CaptureEvent,BreakEvent
[Entity:Factory]
Attachment.Offset=Offset3(1,0,0)
Abilities=Build
Events=Remember,MountEvent
[Entity:Product]
[QueueManager:Queue]
Mode=SingleThread
Capacity=1
ExitOffsets=Offset(1,0)
[Ability:Build]
TriggerMode=Active
QueueManager=Queue
ChargeTime=100
ProduceEntity=Product
Cost=Money(100)
CostMode=Prepay
[Filter:FindHost]
RequireTags=Host
[Filter:FindFactory]
RequireTags=Factory
[SearchArea:Hosts]
Radius=4
MaxTargets=1
IndexTag=Host
TargetFilter=FindHost
[SearchArea:Factories]
Radius=4
MaxTargets=1
IndexTag=Factory
TargetFilter=FindFactory
[Event:Remember]
Event=OnSpawn
Effect=Eff_RecordOwner(Self)
[Event:MountEvent]
Event=OnCounterChanged(Mount)
Effect=Eff_SearchArea(Self,Hosts,Attach)
[Effect:Attach]
Op=Eff_AttachEntity(Self,Target)
[Event:CaptureEvent]
Event=OnCounterChanged(Capture)
Effect=Eff_SearchArea(Self,Factories,CaptureFactory)
[Effect:CaptureFactory]
Op=Eff_TransferOwner(Target,OwnerHouse)
[Event:BreakEvent]
Event=OnCounterChanged(Break)
Effect=Eff_SearchArea(Self,Factories,Conflict)
[Effect:Conflict]
Set=DestroyHost,ChangeFactory,MarkHost
[Effect:DestroyHost]
Op=Eff_DestroyEntity(Self)
[Effect:ChangeFactory]
Op=REPLACE_OWNER
[Effect:MarkHost]
Op=Eff_SetTag(Self,Leaked,true)
";
    for restore in [false, true] {
        let input = ini.replace(
            "REPLACE_OWNER",
            if restore {
                "Eff_RestoreOwner(Target)"
            } else {
                "Eff_TransferOwner(Target,OwnerHouse)"
            },
        );
        let c = compile_ini("host-owner-conflict.ini", &input).unwrap();
        let symbols = c.symbols;
        let factory_type = symbols.template("Factory").unwrap();
        let ability = c.rules.templates()[factory_type.0 as usize].abilities[0];
        let houses = vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ];
        let mut sim = Sim::try_new_on_map(c.rules, houses, map()).unwrap();
        sim.step(&[
            spawn(&symbols, "Host", 1, 2),
            spawn(&symbols, "Factory", 0, 1),
        ])
        .unwrap();
        let host = sim
            .entities()
            .find(|&id| sim.template(id) == symbols.template("Host"))
            .unwrap();
        let factory = sim
            .entities()
            .find(|&id| sim.template(id) == Some(factory_type))
            .unwrap();
        let change = |entity, name: &str| Command::AddCounter {
            target: ScopeTarget::Entity(entity),
            counter: symbols.counter(name).unwrap(),
            delta: 1,
        };
        if restore {
            sim.step(&[change(host, "Capture")]).unwrap();
            assert_eq!(sim.owner(factory), Some(HouseId(1)));
        }
        let payer = HouseId(u32::from(restore));
        sim.step(&[Command::RequestAbility {
            house: payer,
            caster: factory,
            ability,
        }])
        .unwrap();
        let money = symbols.counter("Money").unwrap();
        assert_eq!(sim.counter(ScopeTarget::House(payer), money), Some(900));
        assert_eq!(sim.production_queue(factory).len(), 1);
        sim.step(&[change(factory, "Mount")]).unwrap();
        assert_eq!(
            sim.position(factory).unwrap().cell_floor(),
            CellCoord { x: 3, y: 0 }
        );
        sim.step(&[change(host, "Break")]).unwrap();
        assert!(
            sim.diagnostics()
                .iter()
                .any(|d| d.kind == DiagnosticKind::InvalidTopology)
        );
        assert!(sim.is_alive(host));
        assert!(sim.is_alive(factory));
        assert_eq!(sim.owner(factory), Some(payer));
        assert_eq!(sim.production_queue(factory).len(), 1);
        assert_eq!(sim.counter(ScopeTarget::House(payer), money), Some(900));
        assert!(!sim.has_tag(ScopeTarget::Entity(host), symbols.tag("Leaked").unwrap()));
        sim.step(&[Command::Despawn { entity: host }]).unwrap();
        assert!(!sim.is_alive(factory));
        assert_eq!(sim.counter(ScopeTarget::House(payer), money), Some(1000));
    }
}

#[test]
fn boarding_and_position_dependent_effects_reject_the_entire_weapon_bucket() {
    let ini = "\
[Tag:Leaked]
[Entity:Shooter]
Container.Capacity=1
Abilities=Fire
[Entity:Victim]
Container.Capacity=1
Vitality.MaxHP=10
[Entity:Bolt]
Locomotor=Arc
Events=FlightArrived,FlightTimeout
[Locomotor:Arc]
Mode=Ballistic
Trajectory=Arc
FlightTime=4
Height=1
[Event:FlightArrived]
Event=OnReachTarget
Effect=Eff_DestroyEntity(Self)
[Event:FlightTimeout]
Event=OnMotionTimeout
Effect=Eff_DestroyEntity(Self)
[SearchArea:Nearby]
Radius=5
IndexTag=Victim
[Filter:Enemies]
AllowRelation=Enemy
RequireTags=Victim
[Ability:Fire]
SearchArea=Nearby
TargetFilter=Enemies
TriggerMode=Auto
Cooldown=10
Effects=BOARD,POSITION,Eff_SetTag(Self,Leaked,true)
[TileEffect:Field]
Duration=6
Interval=2
Signal=Pulse
[Event:Pulse]
Event=OnCustomSignal(Pulse)
Global=yes
Effect=Eff_SetTag(Self,Leaked,true)
";
    for (board, position) in [
        ("Eff_EnterContainer(Target,Self)", "Eff_SpawnEntity(Bolt)"),
        ("Eff_EnterContainer(Self,Target)", "Eff_SpawnEntity(Bolt)"),
        (
            "Eff_EnterContainer(Target,Self)",
            "Eff_ApplyTileEffect(Target,Field)",
        ),
        (
            "Eff_EnterContainer(Self,Target)",
            "Eff_ApplyTileEffect(Self,Field)",
        ),
    ] {
        let input = ini.replace("BOARD", board).replace("POSITION", position);
        let c = compile_ini("boarding-position-conflict.ini", &input).unwrap();
        let symbols = c.symbols;
        let houses = vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ];
        let mut sim = Sim::try_new_on_map(c.rules, houses, map()).unwrap();
        sim.step(&[
            spawn(&symbols, "Shooter", 0, 1),
            spawn(&symbols, "Victim", 1, 2),
        ])
        .unwrap();
        let shooter = sim
            .entities()
            .find(|&id| sim.template(id) == symbols.template("Shooter"))
            .unwrap();
        let victim = sim
            .entities()
            .find(|&id| sim.template(id) == symbols.template("Victim"))
            .unwrap();
        assert!(sim.spatial_pose(shooter).is_some());
        assert!(sim.spatial_pose(victim).is_some());
        assert_eq!(sim.health(victim), Some((10, 10)));
        assert!(!sim.has_tag(ScopeTarget::Entity(shooter), symbols.tag("Leaked").unwrap()));
        assert_eq!(sim.active_tile_effects(), 0);
        assert!(
            sim.entities()
                .all(|id| sim.template(id) != symbols.template("Bolt"))
        );
        assert!(sim.weapon_diagnostics().iter().any(
            |d| d.kind == WeaponDiagnosticKind::EffectRejected(DiagnosticKind::InvalidTopology)
        ));
    }
}

#[test]
fn transform_cleans_modifier_written_to_another_target_in_same_bucket() {
    let ini = "\
[Entity:New]
[Entity:Old]
Events=Transform
[Entity:Victim]
[Filter:VictimFilter]
RequireTags=Victim
[SearchArea:Nearby]
Radius=4
MaxTargets=1
IndexTag=Victim
TargetFilter=VictimFilter
[Event:Transform]
Event=OnSpawn
Effect=Eff_TransformEntity(Self,New),Eff_SearchArea(Self,Nearby,ModifyVictim)
[Effect:ModifyVictim]
Op=Eff_SetModifier(Target,Self,WeaponDamage,200%)
";
    let c = compile_ini("transform-source-modifier.ini", ini).unwrap();
    let symbols = c.symbols;
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map(),
    )
    .unwrap();
    // Old occupies the lower slot, so ordinary write sorting previously
    // transformed it before applying the victim's modifier.
    sim.step(&[
        spawn(&symbols, "Old", 0, 1),
        spawn(&symbols, "Victim", 0, 2),
    ])
    .unwrap();
    let victim = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Victim"))
        .unwrap();
    let replacement = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("New"))
        .unwrap();
    assert_eq!(
        sim.modifier_factor(victim, ModifierKind::WeaponDamage),
        Some(1_i64 << 32)
    );
    sim.step(&[Command::Despawn {
        entity: replacement,
    }])
    .unwrap();
    assert_eq!(
        sim.modifier_factor(victim, ModifierKind::WeaponDamage),
        Some(1_i64 << 32)
    );
}

#[test]
#[ignore = "20,000-entity scale case runs remotely"]
fn full_world_transform_reuses_storage_and_external_id_slots() {
    let ini = "[Entity:Old]\nEvents=Transform\n[Entity:New]\n[Entity:Filler]\n\
[Event:Transform]\nEvent=OnSpawn\nEffect=Eff_TransformEntity(Self,New)\n";
    let c = compile_ini("full-world-transform.ini", ini).unwrap();
    let symbols = c.symbols;
    let terrain = Arc::new(
        StaticMap::from_cells(
            (0..100)
                .flat_map(|y| {
                    (0..200).map(move |x| {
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
    );
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        terrain,
    )
    .unwrap();
    let mut commands = Vec::with_capacity(20_000);
    for i in 0..20_000 {
        let x = i % 200;
        let y = i / 200;
        commands.push(Command::Spawn {
            template: symbols
                .template(if i == 0 { "Old" } else { "Filler" })
                .unwrap(),
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
                y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
            },
        });
    }
    sim.step(&commands).unwrap();
    assert_eq!(sim.entities().count(), 20_000);
    assert_eq!(
        sim.entities()
            .filter(|&id| sim.template(id) == symbols.template("New"))
            .count(),
        1
    );
    assert!(sim.diagnostics().is_empty());
    println!("full_world_transform={:016x}", sim.state_hash());
}
