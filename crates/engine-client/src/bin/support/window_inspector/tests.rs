// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_client::{
    geometry::{self, CacheStats, StaticGeometry},
    terrain::TerrainIndex,
};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{IniLayer, compile_layers};
use engine_sim::{Command, HouseId, HouseSetup, Position};
use std::{collections::BTreeSet, io::Write};

#[test]
fn inspector_resolves_live_values_and_a_real_shield_order() {
    let compiled = compile_layers(&[
        IniLayer {
            name: "combat.ini",
            text: include_str!("../../../../tests/fixtures/combat.ini"),
        },
        IniLayer {
            name: "inspector.ini",
            text: "[Entity:Defender]\nStatuses=Slow\n[Status:Slow]\nModifiers=MoveSpeed(75%)\n",
        },
    ])
    .unwrap();
    let defender = compiled.symbols.template("Defender").unwrap();
    let shield = compiled.symbols.counter("Shield").unwrap().0;
    let map = StaticMap::from_cells(
        (-4..=4)
            .flat_map(|x| {
                (-4..=4).map(move |y| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            blocked: false,
                            height: 0,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let mut host = SessionHost::new(
        map,
        compiled,
        vec![HouseSetup {
            alliance: 0,
            side: 0,
        }],
        Vec::new(),
    )
    .unwrap();
    host.set_inspection_enabled(true);
    host.step(&[Command::Spawn {
        template: defender,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits(1 << 31),
            y: SimFixed::from_bits(1 << 31),
        },
    }])
    .unwrap();
    let entity = Handle(host.sim().entities().next().unwrap().to_wire());
    let view = host.inspect_entity(entity).unwrap();
    assert_eq!(view.template, defender.0);
    assert!(view.counters.contains(&(shield, 0)));
    assert_eq!(
        label(host.symbols(), RuleKind::Status, view.statuses[0]),
        "[Status:Slow] inspector.ini:3"
    );
    let mut inspector = Inspector::default();
    inspector.observe(&host);
    let order = inspector
        .history
        .iter()
        .find(|record| {
            matches!(
                record.event,
                Event::DamageStage {
                    order: 0,
                    before: 350,
                    after: 50,
                    absorbed: 300
                }
            )
        })
        .unwrap();
    assert_eq!(order.subject, Some(TraceSubject::Entity(entity)));
    assert!(
        inspector
            .history
            .iter()
            .any(|record| record.bucket == order.bucket
                && describe(host.symbols(), record).contains("[Event:ShieldAbsorb] combat.ini:63"))
    );

    let camera = Camera {
        center: [-360.0, 0.0],
        zoom: 1.0,
        size: [1160.0, 620.0],
    };
    let terrain = StaticGeometry::new(host.terrain(), &CacheStats::default());
    let index = TerrainIndex::new(host.terrain());
    let mut geometry = geometry::build(
        &camera,
        &index,
        &terrain,
        (&host.snapshot(), &[]),
        &BTreeSet::from([entity]),
        None,
        &[],
    );
    let before = geometry.vertices.len();
    inspector.append(&mut geometry, &camera, &host, Some(entity));
    assert!(geometry.vertices.len() > before);
    if let Some(path) = std::env::var_os("VERA_INSPECTOR_CAPTURE") {
        let pixels = pollster::block_on(engine_client::gpu::render_offscreen(
            &camera, &terrain, &geometry,
        ))
        .unwrap();
        let mut file = std::io::BufWriter::new(std::fs::File::create_new(path).unwrap());
        write!(file, "P6\n1160 620\n255\n").unwrap();
        for rgba in pixels.as_chunks::<4>().0 {
            file.write_all(&rgba[..3]).unwrap();
        }
        file.flush().unwrap();
    }
}
