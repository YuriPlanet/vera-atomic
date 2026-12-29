// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position, Sim};

use super::{Economy, Order, Work};
use crate::session::ai::{Context, Unit};

fn pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

#[test]
fn rally_skips_non_factory_with_same_tag() {
    let rules = "\
[Tag:Selected]\n\
[Entity:Decoy]\nTags=Selected\n\
[Entity:Factory]\nTags=Selected\nAbilities=Build\n\
[Entity:Depot]\n\
[Entity:Product]\n\
[QueueManager:Queue]\nCapacity=1\nExitOffsets=Offset(1,0)\n\
[Ability:Build]\nTriggerMode=Active\nQueueManager=Queue\nChargeTime=2\nProduceEntity=Product\n";
    let compiled = compile_ini("rally.ini", rules).unwrap();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..4)
                .flat_map(|y| {
                    (0..7).map(move |x| {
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
    let names = [("Decoy", 0, 0), ("Factory", 2, 0), ("Depot", 5, 2)];
    let mut sim = Sim::try_new_on_map(
        compiled.rules.clone(),
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        map.clone(),
    )
    .unwrap();
    let spawn: Vec<_> = names
        .iter()
        .map(|&(name, x, y)| Command::Spawn {
            template: compiled.symbols.template(name).unwrap(),
            house: HouseId(0),
            position: pos(x, y),
        })
        .collect();
    sim.step(&spawn).unwrap();
    let ids: Vec<_> = sim.entities().collect();
    let units = vec![
        names
            .iter()
            .zip(&ids)
            .map(|(&(name, x, y), &id)| Unit {
                id,
                template: compiled.symbols.template(name).unwrap(),
                cell: CellCoord { x, y },
                blueprint: false,
            })
            .collect(),
    ];
    let context = Context {
        sim: &sim,
        rules: &compiled.rules,
        map: &map,
        house: HouseId(0),
        units: &units,
        frame: sim.frame() + 1,
        claimed: &[],
        contacts: &[],
        may_start: true,
        cast: None,
    };
    let order = Order::Rally {
        caster: compiled.symbols.tag("Selected").unwrap(),
        target: compiled.symbols.tag("Depot").unwrap(),
        radius: 4,
    };
    let command = Economy::default()
        .plan(&context, &order, &mut Work(20_000))
        .unwrap();
    let Command::SetRallyPoint {
        ref factories,
        target,
        ..
    } = command
    else {
        panic!("expected rally")
    };
    assert_eq!(factories, &[ids[1]]);
    sim.step(&[command]).unwrap();
    assert_eq!(sim.factory_rally_point(ids[1]), Some(target));
    assert!(sim.production_diagnostics().is_empty());
}
