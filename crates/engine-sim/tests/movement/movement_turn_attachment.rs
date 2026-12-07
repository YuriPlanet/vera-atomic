// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, Sim};
use std::sync::Arc;

fn position(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

#[test]
fn unrepresentable_attachment_turn_keeps_pose_and_facing() {
    let ini = "[Locomotor:Move]\nMode=Ground\nSpeed=0.5\nTurnRate=8192\n\
[Entity:Host]\nComponents=Transform,CommandQueue\nLocomotor=Move\n\
[Entity:Child]\nComponents=Transform,EcaHost\nAttachment.Offset=Offset3(0,-1,0)\nEvents=Attach\n\
[SearchArea:FindHost]\nRadius=2\nMaxTargets=1\nIndexTag=Host\n\
[Event:Attach]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,FindHost,Mount)\n\
[Effect:Mount]\nOp=Eff_AttachEntity(Self,Target)\n";
    let compiled = compile_ini("turn-overflow.ini", ini).unwrap();
    let host_template = compiled.symbols.template("Host").unwrap();
    let child_template = compiled.symbols.template("Child").unwrap();
    let x = i32::MAX;
    let terrain = TerrainCell {
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (-1..=1)
                .flat_map(|y| [x - 1, x].map(move |x| (CellCoord { x, y }, terrain)))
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
    sim.step(&[
        Command::Spawn {
            template: host_template,
            house: HouseId(0),
            position: position(x, 0),
        },
        Command::Spawn {
            template: child_template,
            house: HouseId(0),
            position: position(x - 1, -1),
        },
    ])
    .unwrap();
    let entities: Vec<_> = sim.entities().collect();
    let (host, child) = (entities[0], entities[1]);
    assert_eq!(sim.position(child), Some(position(x, -1)));
    sim.step(&[Command::Move {
        house: HouseId(0),
        entities: vec![host],
        target: CellCoord { x, y: 1 },
        append: false,
    }])
    .unwrap();
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.facing(host), Some(0));
    assert_eq!(sim.position(host), Some(position(x, 0)));
    assert_eq!(sim.position(child), Some(position(x, -1)));
}
