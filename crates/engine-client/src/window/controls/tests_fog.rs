// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::session::SessionHost;
use engine_map::{StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{HouseSetup, Position};

fn setup(fog: bool, hidden_amount: u32) -> (SessionHost, EntityId) {
    let original = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../engine-sim/tests/fixtures/route-ground-terrain.ini"
    ));
    let text = format!(
        "[FogOfWar]\nEnabled={}\n{}",
        if fog { "yes" } else { "no" },
        original
            .replace("[Entity:Worker]", "[Entity:Worker]\nVision.Radius=1")
            .replace("Cell(3,0,4)", &format!("Cell(3,0,{hidden_amount})"))
    );
    let compiled = compile_ini("rules.ini", &text).unwrap();
    let worker = compiled.symbols.template("Worker").unwrap();
    let map = StaticMap::from_cells(
        (0..5)
            .flat_map(|x| {
                (0..2).map(move |y| {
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
    .unwrap();
    let host = SessionHost::new(
        map,
        compiled,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![Command::Spawn {
            template: worker,
            house: LOCAL_HOUSE,
            position: Position {
                x: SimFixed::from_bits(1 << 31),
                y: SimFixed::from_bits(1 << 31),
            },
        }],
    )
    .unwrap();
    let id = host
        .sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(worker))
        .unwrap();
    (host, id)
}

#[test]
fn unseen_ore_never_consumes_the_context_click() {
    let cell = CellCoord { x: 3, y: 0 };
    for amount in [0, 4] {
        let (host, worker) = setup(true, amount);
        assert_ne!(
            host.sim().fog_at(LOCAL_HOUSE, cell),
            Some(engine_sim::FogCell::Visible)
        );
        assert!(
            gather_order(&host, vec![worker], cell).is_none(),
            "amount {amount} must leave the context click for movement"
        );
    }
    let (host, worker) = setup(true, 4);
    assert!(matches!(
        gather_order(&host, vec![worker], CellCoord { x: 1, y: 0 }),
        Some(Command::Gather { .. })
    ));
    let (host, worker) = setup(false, 4);
    assert!(matches!(
        gather_order(&host, vec![worker], cell),
        Some(Command::Gather { .. })
    ));
}
