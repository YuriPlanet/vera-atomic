// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Symbols, compile_ini};
use engine_sim::{Command, DiagnosticKind, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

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

#[test]
fn recorded_owner_restores_original_after_other_house_capture() {
    let ini = "[Tag:Victim]\n[Counter:Restore]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Entity:Subject]\nTags=Victim\nEvents=Remember,Release\n[Entity:Captor]\nEvents=Steal\n\
[Filter:VictimFilter]\nRequireTags=Victim\n[SearchArea:Nearby]\nRadius=3\nMaxTargets=1\nIndexTag=Victim\nTargetFilter=VictimFilter\n\
[Event:Remember]\nEvent=OnSpawn\nEffect=Eff_RecordOwner(Self)\n\
[Event:Release]\nEvent=OnCounterChanged(Restore)\nEffect=Eff_RestoreOwner(Self)\n\
[Event:Steal]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,Nearby,Capture)\n\
[Effect:Capture]\nOp=Eff_TransferOwner(Target,OwnerHouse)\n";
    let c = compile_ini("owner.ini", ini).unwrap();
    let symbols = c.symbols;
    let mut sim = Sim::try_new_on_map(
        c.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        map(),
    )
    .unwrap();
    sim.step(&[
        spawn(&symbols, "Subject", 0, 1),
        spawn(&symbols, "Captor", 1, 2),
    ])
    .unwrap();
    let id = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Subject"))
        .unwrap();
    assert_eq!(sim.owner(id), Some(HouseId(1)));
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(id),
        counter: symbols.counter("Restore").unwrap(),
        delta: 1,
    }])
    .unwrap();
    assert_eq!(sim.owner(id), Some(HouseId(0)));
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(id),
        counter: symbols.counter("Restore").unwrap(),
        delta: -1,
    }])
    .unwrap();
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::InvalidTopology)
    );
    assert_eq!(sim.owner(id), Some(HouseId(0)));
}

#[test]
fn conflicting_owner_actions_roll_back_other_writes() {
    let ini = "[Tag:Marker]\n[Entity:Unit]\nEvents=Start\n[Event:Start]\nEvent=OnSpawn\n\
Effect=Eff_RecordOwner(Self),Eff_TransferOwner(Self,OwnerHouse),Eff_SetTag(Self,Marker,true)\n";
    let c = compile_ini("owner-conflict.ini", ini).unwrap();
    let symbols = c.symbols;
    let mut sim = Sim::new(c.rules, 1);
    sim.step(&[spawn(&symbols, "Unit", 0, 0)]).unwrap();
    let id = sim.entities().next().unwrap();
    assert!(!sim.has_tag(ScopeTarget::Entity(id), symbols.tag("Marker").unwrap()));
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::InvalidTopology)
    );
}

#[test]
fn transform_replaces_handle_and_preserves_health_ratio_at_same_cell() {
    let ini = "[Entity:Old]\nVitality.MaxHP=100\nEvents=Start,Morph\n\
[Entity:New]\nVitality.MaxHP=200\n[Event:Start]\nEvent=OnSpawn\n\
Effect=Eff_DealDamage(Self,50),Eff_SignalAfter(Self,Morph,1)\n\
[Event:Morph]\nEvent=OnCustomSignal(Morph)\nEffect=Eff_TransformEntity(Self,New,Inherit=HealthRatio)\n";
    let c = compile_ini("transform.ini", ini).unwrap();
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
    sim.step(&[spawn(&symbols, "Old", 0, 2)]).unwrap();
    let old = sim.entities().next().unwrap();
    assert_eq!(sim.health(old).unwrap().0, 50);
    let position = sim.position(old).unwrap();
    sim.step(&[]).unwrap();
    let new = sim.entities().next().unwrap();
    assert_ne!(old, new);
    assert!(sim.owner(old).is_none());
    assert_eq!(sim.template(new), symbols.template("New"));
    assert_eq!(sim.position(new), Some(position));
    assert_eq!(sim.health(new).unwrap().0, 100);
}

#[test]
fn moving_transform_checks_footprint_and_replaces_at_center() {
    let ini = "[Counter:Morph]\nScope=Entity\nMin=0\nMax=2\nInitial=0\n\
[Locomotor:Track]\nMode=Ground\nSpeedPerTick=0.25\n\
[Entity:Old]\nLocomotor=Track\nEvents=MorphEvent\n\
[Entity:New]\nFootprint=Offset(0,0),Offset(2,0)\n[Entity:Block]\n\
[Event:MorphEvent]\nEvent=OnCounterChanged(Morph)\nEffect=Eff_TransformEntity(Self,New)\n";
    let c = compile_ini("moving-transform.ini", ini).unwrap();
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
    sim.step(&[spawn(&symbols, "Old", 0, 0), spawn(&symbols, "Block", 0, 2)])
        .unwrap();
    let old = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Old"))
        .unwrap();
    let blocker = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Block"))
        .unwrap();
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![old],
        target: CellCoord { x: 1, y: 0 },
        append: false,
    }])
    .unwrap();
    let trigger = |delta| Command::AddCounter {
        target: ScopeTarget::Entity(old),
        counter: symbols.counter("Morph").unwrap(),
        delta,
    };
    sim.step(&[trigger(1)]).unwrap();
    assert_eq!(sim.template(old), symbols.template("Old"));
    assert!(
        sim.diagnostics()
            .iter()
            .any(|d| d.kind == DiagnosticKind::InvalidTopology)
    );
    sim.step(&[Command::Despawn { entity: blocker }, trigger(1)])
        .unwrap();
    assert!(sim.template(old).is_none());
    let new = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("New"))
        .unwrap();
    assert_eq!(
        sim.position(new).unwrap().x,
        SimFixed::from_bits((1_i64 << 32) + (1 << 31))
    );
    assert_eq!(
        sim.step(&[spawn(&symbols, "Block", 0, 3)]),
        Err(engine_sim::StepError::InvalidPosition)
    );
    assert_eq!(
        sim.entities().count(),
        1,
        "destination footprint remains occupied"
    );
}

#[test]
fn transform_rejects_incompatible_material_and_rolls_back_the_whole_bucket() {
    let input = "[Counter:Morph]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Counter:Marker]\nScope=Entity\nMin=0\nMax=1\nInitial=0\n\
[Locomotor:Both]\nMode=Ground\nSpeedPerTick=0.5\nSurfaces=Ground|Water\n\
[Locomotor:Zero]\nMode=Ground\nSpeedPerTick=0.5\nSpeedByLand=Clear(0)\n\
[Entity:Old]\nLocomotor=Both\nCounters=Morph,Marker\nEvents=Change\n\
[Entity:Building]\n[Entity:NoSpeed]\nLocomotor=Zero\n\
[Entity:Wide]\nFootprint=Offset(0,0),Offset(1,0)\n\
[Event:Change]\nEvent=OnCounterChanged(Morph)\nEffect=Eff_AddCounter(Self,Marker,1),Eff_TransformEntity(Self,TARGET)\n";
    for (target, land, neighbor) in [("Building", 3, 0), ("NoSpeed", 0, 0), ("Wide", 0, 3)] {
        let compiled =
            compile_ini("transform-surface.ini", &input.replace("TARGET", target)).unwrap();
        let old = compiled.symbols.template("Old").unwrap();
        let morph = compiled.symbols.counter("Morph").unwrap();
        let marker = compiled.symbols.counter("Marker").unwrap();
        let ground = TerrainCell {
            ramp: 0,
            land_type: land,
            height: 0,
            blocked: false,
            edges: 15,
        };
        let world = Arc::new(
            StaticMap::from_cells(vec![
                (CellCoord { x: 0, y: 0 }, ground),
                (
                    CellCoord { x: 1, y: 0 },
                    TerrainCell {
                        land_type: neighbor,
                        ..ground
                    },
                ),
            ])
            .unwrap(),
        );
        let mut sim = Sim::try_new_on_map(
            compiled.rules,
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            world,
        )
        .unwrap();
        sim.step(&[Command::Spawn {
            template: old,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits(1 << 31),
                y: SimFixed::from_bits(1 << 31),
            },
        }])
        .unwrap();
        let entity = sim.entities().next().unwrap();
        sim.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(entity),
            counter: morph,
            delta: 1,
        }])
        .unwrap();
        assert_eq!(sim.template(entity), Some(old));
        assert_eq!(sim.counter(ScopeTarget::Entity(entity), marker), Some(0));
        assert!(
            sim.diagnostics()
                .iter()
                .any(|d| d.kind == DiagnosticKind::InvalidTopology)
        );
    }
}

#[test]
fn container_notifications_bind_passenger_and_host() {
    let ini = "[Tag:HostTag]\n[Tag:Entered]\n[Tag:Exited]\n[Tag:HostSeen]\n\
[Entity:Host]\nTags=HostTag\nContainer.Capacity=2\n[Entity:Unit]\nEvents=Start,EnteredEvent,Leave,ExitedEvent\n\
[Filter:HostFilter]\nRequireTags=HostTag\n[SearchArea:Nearby]\nRadius=3\nMaxTargets=1\nIndexTag=HostTag\nTargetFilter=HostFilter\n\
[Event:Start]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,Nearby,Enter)\n\
[Effect:Enter]\nOp=Eff_EnterContainer(Self,Target)\n\
[Event:EnteredEvent]\nEvent=OnEnterContainer\nEffect=Eff_SetTag(Self,Entered,true),Eff_SetTag(Source,HostSeen,true),Eff_SignalAfter(Self,Leave,1)\n\
[Event:Leave]\nEvent=OnCustomSignal(Leave)\nEffect=Eff_ExitContainer(Self)\n\
[Event:ExitedEvent]\nEvent=OnExitContainer\nEffect=Eff_SetTag(Target,Exited,true)\n";
    let c = compile_ini("container-events.ini", ini).unwrap();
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
    sim.step(&[spawn(&symbols, "Host", 0, 2), spawn(&symbols, "Unit", 0, 1)])
        .unwrap();
    let host = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Host"))
        .unwrap();
    let unit = sim
        .entities()
        .find(|&id| sim.template(id) == symbols.template("Unit"))
        .unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(unit), symbols.tag("Entered").unwrap()));
    assert!(sim.has_tag(ScopeTarget::Entity(host), symbols.tag("HostSeen").unwrap()));
    sim.step(&[]).unwrap();
    assert!(sim.has_tag(ScopeTarget::Entity(unit), symbols.tag("Exited").unwrap()));
}

#[test]
fn attached_entity_rotates_with_the_host_and_is_independently_hittable() {
    let ini = "\
[Entity:Host]
Vitality.MaxHP=20
Locomotor=Track
[Locomotor:Track]
Mode=Ground
SpeedPerTick=1
[Entity:Turret]
Vitality.MaxHP=10
Attachment.Offset=Offset3(1,0,1)
Events=Mount
[Entity:Shooter]
Events=Shoot
[Filter:FindHost]
RequireTags=Host
[Filter:FindTurret]
RequireTags=Turret
[SearchArea:MountArea]
Radius=3
MaxTargets=1
TargetFilter=FindHost
[SearchArea:ShotArea]
Radius=8
MaxTargets=1
TargetFilter=FindTurret
[Event:Mount]
Event=OnSpawn
Effect=Eff_SearchArea(Self,MountArea,Attach)
[Effect:Attach]
Op=Eff_AttachEntity(Self,Target)
[Event:Shoot]
Event=OnSpawn
Effect=Eff_SearchArea(Self,ShotArea,Hit)
[Effect:Hit]
Op=Eff_DealDamage(Target,6)";
    let compiled = compile_ini("rotating-attachment.ini", ini).unwrap();
    let symbols = compiled.symbols;
    let terrain = Arc::new(
        StaticMap::from_cells(
            (0..8)
                .flat_map(|y| {
                    (0..8).map(move |x| {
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
    let house = HouseId(0);
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        terrain,
    )
    .unwrap();
    sim.step(&[
        spawn(&symbols, "Host", 0, 2),
        spawn(&symbols, "Turret", 0, 1),
    ])
    .unwrap();
    let entities: Vec<_> = sim.entities().collect();
    let (host, turret) = (entities[0], entities[1]);
    let original = sim.spatial_pose(turret).unwrap();
    assert_eq!(original.position.cell_floor(), CellCoord { x: 3, y: 0 });
    assert_eq!(original.z.to_bits(), 1 << 32);
    sim.step(&[Command::Move {
        house,
        entities: vec![host],
        append: false,
        target: CellCoord { x: 2, y: 2 },
    }])
    .unwrap();
    for _ in 0..6 {
        sim.step(&[]).unwrap();
    }
    let mounted = sim.spatial_pose(turret).unwrap();
    assert_eq!(mounted.position.cell_floor(), CellCoord { x: 2, y: 3 });
    assert_eq!(mounted.z.to_bits(), 1 << 32);
    sim.step(&[spawn(&symbols, "Shooter", 0, 0)]).unwrap();
    assert_eq!(sim.health(turret), Some((4, 10)));
    assert_eq!(sim.health(host), Some((20, 20)));
    sim.step(&[spawn(&symbols, "Shooter", 0, 5)]).unwrap();
    assert!(!sim.is_alive(turret));
    assert_eq!(sim.health(host), Some((20, 20)));
    assert!(sim.diagnostics().is_empty());
}
