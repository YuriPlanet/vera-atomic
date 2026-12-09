// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

#[test]
fn factory_produces_teleport_child_only_after_exit_is_free() {
    let ini = "[Locomotor:Warp]\nMode=Teleport\n\
[Entity:Factory]\nAbilities=Build\n[Entity:Child]\nLocomotor=Warp\n[Entity:Blocker]\n\
[QueueManager:Q]\nMode=SingleThread\nCapacity=1\nExitOffsets=Offset(1,0)\n\
[Ability:Build]\nTriggerMode=Active\nQueueManager=Q\nChargeTime=1\nProduceEntity=Child\n";
    let compiled = compile_ini("teleport-production.ini", ini).unwrap();
    let factory_type = compiled.symbols.template("Factory").unwrap();
    let child_type = compiled.symbols.template("Child").unwrap();
    let blocker_type = compiled.symbols.template("Blocker").unwrap();
    let ability = compiled.symbols.ability("Build").unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(
        StaticMap::from_cells((0..4).map(|x| (CellCoord { x, y: 0 }, terrain)).collect()).unwrap(),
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
    let spawn = |template, x| Command::Spawn {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
            y: SimFixed::from_bits(1 << 31),
        },
    };
    sim.step(&[spawn(factory_type, 0), spawn(blocker_type, 1)])
        .unwrap();
    let factory = sim
        .entities()
        .find(|&e| sim.template(e) == Some(factory_type))
        .unwrap();
    let blocker = sim
        .entities()
        .find(|&e| sim.template(e) == Some(blocker_type))
        .unwrap();
    sim.step(&[Command::RequestAbility {
        house: HouseId(0),
        caster: factory,
        ability,
    }])
    .unwrap();
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.entities().any(|e| sim.template(e) == Some(child_type)));
    sim.step(&[Command::Despawn { entity: blocker }]).unwrap();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    let child = sim
        .entities()
        .find(|&e| sim.template(e) == Some(child_type))
        .expect("child at the freed exit");
    assert_eq!(
        sim.position(child).unwrap().cell_floor(),
        CellCoord { x: 1, y: 0 }
    );
}
