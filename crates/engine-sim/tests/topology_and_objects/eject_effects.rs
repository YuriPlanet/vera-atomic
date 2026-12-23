// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget, Sim};
use std::sync::Arc;

fn produce(
    rally: &str,
    destination: Option<CellCoord>,
) -> (Sim, engine_sim::EntityId, engine_schema::TagId) {
    produce_with_locomotor(rally, destination, "Mode=Ground\nSpeedPerTick=1.5625")
}

fn produce_with_locomotor(
    rally: &str,
    destination: Option<CellCoord>,
    locomotor: &str,
) -> (Sim, engine_sim::EntityId, engine_schema::TagId) {
    let ini = format!(
        "[Tag:Buff]\n[Entity:Factory]\nAbilities=Build\n\
        [Locomotor:Track]\n{locomotor}\n\
        [Entity:Child]\nLocomotor=Track\n\
        [Entity:GroundBlocker]\n\
        [QueueManager:Queue]\nCapacity=1\nExitOffsets=Offset(1,0)\n{rally}\n\
        [Ability:Build]\nTriggerMode=Active\nQueueManager=Queue\nChargeTime=1\nProduceEntity=Child\n\
        EjectEffect=Eff_SetTag(Child,Buff,true),Eff_MoveTo(Child,RallyPoint)\n"
    );
    let compiled = compile_ini("eject.ini", &ini).unwrap();
    let factory = compiled.symbols.template("Factory").unwrap();
    let child = compiled.symbols.template("Child").unwrap();
    let ability = compiled.symbols.ability("Build").unwrap();
    let buff = compiled.symbols.tag("Buff").unwrap();
    let cells = (0..8)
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
        .collect();
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map,
    )
    .unwrap();
    let mut setup = vec![Command::Spawn {
        template: factory,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits((2_i64 << 32) + (1 << 31)),
            y: SimFixed::from_bits((2_i64 << 32) + (1 << 31)),
        },
    }];
    if locomotor.starts_with("Mode=Flight") {
        setup.push(Command::Spawn {
            template: compiled.symbols.template("GroundBlocker").unwrap(),
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits((3_i64 << 32) + (1 << 31)),
                y: SimFixed::from_bits((2_i64 << 32) + (1 << 31)),
            },
        });
    }
    sim.step(&setup).unwrap();
    let factory = sim.entities().next().unwrap();
    if let Some(target) = destination {
        sim.step(&[Command::SetRallyPoint {
            house: HouseId(0),
            factories: vec![factory],
            target,
        }])
        .unwrap();
        assert_eq!(sim.factory_rally_point(factory), Some(target));
        sim.step(&[Command::SetRallyPoint {
            house: HouseId(0),
            factories: vec![factory],
            target: CellCoord { x: 80, y: 80 },
        }])
        .unwrap();
        assert_eq!(sim.factory_rally_point(factory), Some(target));
        assert_eq!(
            sim.production_diagnostics()[0].kind,
            engine_sim::ProductionDiagnosticKind::InvalidRallyTarget
        );
    }
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: factory.into(),
        ability,
    }])
    .unwrap();
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    let child = sim
        .entities()
        .find(|&e| sim.template(e) == Some(child))
        .unwrap();
    (sim, child, buff)
}

#[test]
fn flight_ejection_commits_buff_and_reaches_rally_above_ground() {
    let (mut sim, child, buff) = produce_with_locomotor(
        "RallyOffset=Offset(3,0)",
        None,
        "Mode=Flight\nSpeedPerTick=0.78125\nMinSpeedPerTick=0\nPreferredHeight=2\nLiftRate=0.5",
    );
    assert!(sim.has_tag(ScopeTarget::Entity(child), buff));
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.position(child).unwrap().cell_floor(),
        CellCoord { x: 5, y: 2 }
    );
    assert_eq!(
        sim.spatial_pose(child).unwrap().layer,
        engine_sim::Layer::Air
    );
    assert!(sim.diagnostics().is_empty());
}

#[test]
fn flight_invalid_rally_rolls_back_other_ejection_writes() {
    let (sim, child, buff) = produce_with_locomotor(
        "RallyOffset=Offset(64,0)",
        None,
        "Mode=Flight\nSpeedPerTick=0.78125\nMinSpeedPerTick=0\nPreferredHeight=2\nLiftRate=0.5",
    );
    assert!(!sim.has_tag(ScopeTarget::Entity(child), buff));
    assert_eq!(
        sim.position(child).unwrap().cell_floor(),
        CellCoord { x: 3, y: 2 }
    );
}

#[test]
fn ejection_combines_buff_and_rally_move() {
    let (mut sim, child, buff) = produce("RallyOffset=Offset(3,0)", None);
    assert!(sim.has_tag(ScopeTarget::Entity(child), buff));
    for _ in 0..12 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.position(child).unwrap().cell_floor(),
        CellCoord { x: 5, y: 2 }
    );
}

#[test]
fn missing_rally_is_a_no_op_but_other_effects_run() {
    let (sim, child, buff) = produce("", None);
    assert!(sim.has_tag(ScopeTarget::Entity(child), buff));
    assert_eq!(
        sim.position(child).unwrap().cell_floor(),
        CellCoord { x: 3, y: 2 }
    );
}

#[test]
fn invalid_rally_rolls_back_other_ejection_writes() {
    let (sim, child, buff) = produce("RallyOffset=Offset(64,0)", None);
    assert!(!sim.has_tag(ScopeTarget::Entity(child), buff));
    assert_eq!(
        sim.position(child).unwrap().cell_floor(),
        CellCoord { x: 3, y: 2 }
    );
}

#[test]
fn explicit_rally_replaces_authored_offset_for_both_queue_scopes() {
    for scope in ["Entity", "House"] {
        let goal = CellCoord { x: 6, y: 5 };
        let (mut sim, child, buff) = produce(
            &format!("Scope={scope}\nRallyOffset=Offset(3,0)"),
            Some(goal),
        );
        assert!(sim.has_tag(ScopeTarget::Entity(child), buff));
        for _ in 0..18 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.position(child).unwrap().cell_floor(), goal);

        let factory = sim.entities().find(|&entity| entity != child).unwrap();
        let template = sim.template(factory).unwrap();
        let position = sim.position(factory).unwrap();
        sim.step(&[
            Command::Despawn { entity: factory },
            Command::Spawn {
                template,
                house: HouseId(0),
                position,
            },
        ])
        .unwrap();
        let new_factory = sim.entities().find(|&entity| entity != child).unwrap();
        assert_ne!(new_factory, factory);
        assert_eq!(sim.factory_rally_point(new_factory), None);
    }
}

#[test]
fn a_same_bucket_footprint_is_visible_to_rally_preflight() {
    let rules = "\
        [Tag:Buff]\n[Entity:Factory]\nAbilities=Build\nBlueprint=yes\nFootprint=Offset(0,0),Offset(-64,-64)\n\
        [Locomotor:Track]\nMode=Ground\nSpeedPerTick=1\n[Entity:Child]\nLocomotor=Track\n\
        [QueueManager:Queue]\nExitOffsets=Offset(64,64)\nRallyOffset=Offset(-64,-64)\n\
        [Ability:Build]\nTriggerMode=Active\nQueueManager=Queue\nChargeTime=1\nProduceEntity=Child\n\
        EjectEffect=Eff_PlaceBlueprint(Source),Eff_SetTag(Child,Buff,true),Eff_MoveTo(Child,RallyPoint)\n";
    let compiled = compile_ini("reserved-rally.ini", rules).unwrap();
    let factory_template = compiled.symbols.template("Factory").unwrap();
    let ability = compiled.symbols.ability("Build").unwrap();
    let buff = compiled.symbols.tag("Buff").unwrap();
    let cells = [(-256, -256), (-64, -64), (0, 0), (64, 64), (255, 255)]
        .into_iter()
        .map(|(x, y)| {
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
        .collect();
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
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
        template: factory_template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }])
    .unwrap();
    let factory = sim.entities().next().unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: factory.into(),
        ability,
    }])
    .unwrap();
    sim.step(&[]).unwrap();
    let child = sim.entities().find(|&id| id != factory).unwrap();
    assert_eq!(sim.is_blueprint_pending(factory), Some(true));
    assert!(!sim.has_tag(ScopeTarget::Entity(child), buff));
    assert_eq!(sim.movement_work().orders_accepted, 0);
}
