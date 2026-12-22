// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{RULES, pos};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Layer, ScopeTarget, Sim};
use std::sync::Arc;

#[test]
fn an_earlier_delivery_lifting_the_next_worker_discards_its_queued_delivery() {
    let rules = RULES.replace("Footprint=Rect(2,2)", "Footprint=Offset(0,0)")
        .replace("Eff_TransferCounterScaled(Self,GemCargo,OwnerHouse,Crystal,5)",
            "Eff_TransferCounterScaled(Self,GemCargo,OwnerHouse,Crystal,5),Eff_SearchArea(Self,LiftArea,LiftWorkers)")
        + "[Locomotor:Throw]\nMode=Ballistic\nSpeedPerTick=1.5625\nGravity=0.25\nLifetime=30\n\
           [SearchArea:LiftArea]\nRadius=4\nIndexTag=Worker\nMaxTargets=2\n\
           [Effect:LiftWorkers]\nOp=Eff_ApplyImpulse(Target,Self,0,0,2,0,Throw)\n";
    let compiled = compile_ini("delivery-lift.ini", &rules).unwrap();
    let terrain = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let map = Arc::new(
        StaticMap::from_cells(
            (0..6)
                .flat_map(|y| (0..8).map(move |x| (CellCoord { x, y }, terrain)))
                .collect(),
        )
        .unwrap(),
    );
    let worker = compiled.symbols.template("Worker").unwrap();
    let depot = compiled.symbols.template("Depot").unwrap();
    let cargo = compiled.symbols.counter("OreCargo").unwrap();
    let money = compiled.symbols.counter("Money").unwrap();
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
            template: worker,
            house: HouseId(0),
            position: pos(2, 3),
        },
        Command::Spawn {
            template: worker,
            house: HouseId(0),
            position: pos(4, 3),
        },
        Command::Spawn {
            template: depot,
            house: HouseId(0),
            position: pos(3, 3),
        },
    ])
    .unwrap();
    let ids: Vec<_> = sim.entities().collect();
    sim.step(
        &ids[..2]
            .iter()
            .map(|&id| Command::AddCounter {
                target: ScopeTarget::Entity(id),
                counter: cargo,
                delta: 4,
            })
            .collect::<Vec<_>>(),
    )
    .unwrap();
    for _ in 0..6 {
        if sim.spatial_pose(ids[1]).unwrap().layer == Layer::Air {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.spatial_pose(ids[1]).unwrap().layer, Layer::Air);
    assert_eq!(sim.counter(ScopeTarget::House(HouseId(0)), money), Some(40));
    assert_eq!(sim.counter(ScopeTarget::Entity(ids[1]), cargo), Some(4));
    assert_eq!(sim.gather_resource(ids[1]), None);
}
