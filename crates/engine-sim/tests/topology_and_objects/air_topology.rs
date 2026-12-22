// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::compile_ini;
use engine_sim::{Command, DiagnosticKind, HouseId, HouseSetup, Layer, Position, Sim};
use std::sync::Arc;

fn position(x: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((1_i64 << 32) + (1 << 31)),
    }
}

#[test]
fn active_flight_cannot_enter_or_host_container_or_attachment() {
    for (actor, target, layer, op) in [
        (
            "Air",
            "GroundTag",
            "Ground",
            "Eff_EnterContainer(Self,Target)",
        ),
        ("Ground", "AirTag", "Air", "Eff_EnterContainer(Self,Target)"),
        (
            "Air",
            "GroundTag",
            "Ground",
            "Eff_AttachEntity(Self,Target)",
        ),
        ("Ground", "AirTag", "Air", "Eff_AttachEntity(Self,Target)"),
    ] {
        let ini = format!(
            "\
[Tag:AirTag]\n[Tag:GroundTag]\n\
[Locomotor:Fly]\nMode=Flight\nSpeedPerTick=0.78125\nPreferredHeight=2\nLiftRate=0.5\n\
[Entity:Air]\nLocomotor=Fly\nTags=AirTag\nContainer.Capacity=1\nAttachment.Offset=Offset3(0,0,0)\n{}\
[Entity:Ground]\nTags=GroundTag\nContainer.Capacity=1\nAttachment.Offset=Offset3(0,0,0)\n{}\
[SearchArea:Carriers]\nRadius=4\nMaxTargets=1\nIndexTag={target}\nLayer={layer}\n\
[Event:Board]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,Carriers,Enter)\n\
[Effect:Enter]\nOp={op}\n",
            if actor == "Air" { "Events=Board\n" } else { "" },
            if actor == "Ground" {
                "Events=Board\n"
            } else {
                ""
            }
        );
        let compiled = compile_ini("flight-container.ini", &ini).unwrap();
        let air_type = compiled.symbols.template("Air").unwrap();
        let ground_type = compiled.symbols.template("Ground").unwrap();
        let map = Arc::new(
            StaticMap::from_cells(
                (0..3)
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
                template: ground_type,
                house: HouseId(0),
                position: position(2),
            },
            Command::Spawn {
                template: air_type,
                house: HouseId(0),
                position: position(1),
            },
        ])
        .unwrap();
        let air = sim
            .entities()
            .find(|&id| sim.template(id) == Some(air_type))
            .unwrap();
        let ground = sim
            .entities()
            .find(|&id| sim.template(id) == Some(ground_type))
            .unwrap();
        assert!(
            sim.diagnostics()
                .iter()
                .any(|d| d.kind == DiagnosticKind::InvalidTopology),
            "{actor} {op}"
        );
        assert_eq!(sim.spatial_pose(air).unwrap().layer, Layer::Air);
        assert_eq!(sim.spatial_pose(ground).unwrap().layer, Layer::Ground);
        sim.step(&[Command::Move {
            house: HouseId(0),
            entities: vec![air],
            target: CellCoord { x: 5, y: 1 },
            append: false,
        }])
        .unwrap();
        for _ in 0..3 {
            sim.step(&[]).unwrap();
        }
        assert!(sim.is_alive(air));
        assert_eq!(sim.spatial_pose(air).unwrap().layer, Layer::Air);
        assert_ne!(sim.position(air), Some(position(1)));
    }
}
