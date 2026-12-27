// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{Compilation, RuleSources, compile_layers};
use engine_sim::{Command, HouseId, HouseSetup, Position, Sim};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn pack() -> (PathBuf, Compilation) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&root.join("rules.ini")).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    (root, compiled)
}

#[test]
fn d2_carrier_and_destroyer_own_explicit_service_slots() {
    let (_, compiled) = pack();
    let symbols = &compiled.symbols;
    for (host, product, capacity, replace) in
        [("CARRIER", "HORNET", 3, 600), ("DEST", "ASW", 1, 400)]
    {
        let template = symbols.template(host).unwrap();
        let def = &compiled.rules.templates()[template.0 as usize];
        let product_id = symbols.template(product).unwrap();
        let mut found = None;
        for &ability_id in &def.abilities {
            let ability = &compiled.rules.abilities[ability_id.0 as usize];
            if ability.produce_entity != Some(product_id) {
                continue;
            }
            let Some(queue) = ability.queue_manager else {
                continue;
            };
            if compiled.rules.queue_managers[queue.0 as usize]
                .service
                .is_some_and(|service| service.vacancy_delay == Some(replace))
            {
                found = Some(queue);
                break;
            }
        }
        let queue = found.unwrap_or_else(|| panic!("{host} missing {product} service ability"));
        let manager = &compiled.rules.queue_managers[queue.0 as usize];
        let service = manager.service.unwrap();
        assert_eq!(manager.capacity, capacity, "{host}");
        assert_eq!(manager.exit_offsets.len(), usize::from(capacity), "{host}");
        assert_eq!(service.period, 150, "{host}");
        assert_eq!(service.dispatch, 10, "{host}");
        assert_eq!(service.release, 20, "{host}");
        assert_eq!(service.vacancy_delay, Some(replace), "{host}");
        assert!(
            service.off_map
                && service.dependent
                && service.maintain_full
                && !service.queue_vacancies
        );
        let client = &compiled.rules.templates()[product_id.0 as usize];
        assert!(client.tags.contains(&service.client_tag), "{product}");
    }
}

#[test]
fn d2_fixed_airfield_keeps_its_existing_service_policy() {
    let (_, compiled) = pack();
    let symbols = &compiled.symbols;
    let queue = symbols
        .ability("ORCA_Train")
        .and_then(|ability| compiled.rules.abilities[ability.0 as usize].queue_manager)
        .expect("fixed airfield queue");
    let manager = &compiled.rules.queue_managers[queue.0 as usize];
    let service = manager.service.expect("flight deck service");
    assert_eq!(service.period, 270);
    assert_eq!(service.dispatch, 0);
    assert_eq!(service.release, 0);
    assert_eq!(service.vacancy_delay, None);
    assert!(!service.off_map && !service.dependent && !service.maintain_full);
    assert_eq!(manager.exit_offsets.len(), 4);
    assert!(symbols.ability("CARRIER_Train").is_some());
}

#[test]
fn d2_pack_carrier_and_destroyer_spawn_hidden_wing_slots() {
    let (_, compiled) = pack();
    let map = Arc::new(
        StaticMap::from_cells(
            (0..24)
                .flat_map(|x| {
                    (0..24).map(move |y| {
                        (
                            CellCoord { x, y },
                            TerrainCell {
                                ramp: 0,
                                land_type: 3,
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
    let symbols = compiled.symbols;
    let mut sim = Sim::try_new_on_map(
        compiled.rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 0,
                alliance: 1,
            },
        ],
        map,
    )
    .unwrap();
    let center = |x: i32, y: i32| Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    };
    sim.step(&[
        Command::Spawn {
            template: symbols.template("CARRIER").unwrap(),
            house: HouseId(0),
            position: center(6, 6),
        },
        Command::Spawn {
            template: symbols.template("DEST").unwrap(),
            house: HouseId(0),
            position: center(12, 6),
        },
    ])
    .unwrap();
    let of = |sim: &Sim, name: &str| {
        let template = symbols.template(name).unwrap();
        sim.entities()
            .filter(|&id| sim.template(id) == Some(template))
            .collect::<Vec<_>>()
    };
    let hornets = of(&sim, "HORNET");
    assert_eq!(hornets.len(), 3);
    for hornet in hornets {
        assert!(sim.is_alive(hornet));
        assert_eq!(sim.spatial_pose(hornet), None);
    }
    let ospreys = of(&sim, "ASW");
    assert_eq!(ospreys.len(), 1);
    assert_eq!(sim.spatial_pose(ospreys[0]), None);
}
