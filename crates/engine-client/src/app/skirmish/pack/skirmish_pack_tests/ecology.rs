// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_sim::ScopeTarget;

#[test]
fn ecology_supply_contact_is_atomic_and_rejects_a_full_account() {
    let (compiled, _) = compile_skirmish_pack();
    let symbols = &compiled.symbols;
    let money = symbols.counter("Economy_Credits").unwrap();
    let mut sim = flat_skirmish_sim(&compiled, 3);
    let wallet = ScopeTarget::House(PLAYER);
    let other = ScopeTarget::House(HouseId(1));
    let original = sim.counter(other, money).unwrap();
    for (id, name) in ["CRATE", "WCRATE"].into_iter().enumerate() {
        let x = 6 + id as i32 * 12;
        let y = 8;
        let supply = spawn_template(&mut sim, symbols, name, HouseId(2), x, y);
        let before = sim.counter(wallet, money).unwrap();
        let change = |delta| Command::AddCounter {
            target: wallet,
            counter: money,
            delta,
        };
        let max = 1_000_000;
        sim.step(&[change(max - before)]).unwrap();
        let approach = |sim: &mut engine_sim::Sim, units: Vec<EntityId>| {
            let orders: Vec<_> = units
                .iter()
                .map(|&unit| Command::Move {
                    house: PLAYER,
                    entities: vec![unit],
                    target: CellCoord { x, y },
                    append: false,
                })
                .collect();
            sim.step(&orders).unwrap();
            for _ in 0..50 {
                sim.step(&[]).unwrap();
            }
            for unit in units {
                assert_eq!(sim.position(unit).unwrap().cell_floor(), CellCoord { x, y });
            }
        };
        let first = spawn_template(&mut sim, symbols, "E1", PLAYER, x - 1, y);
        approach(&mut sim, vec![first]);
        assert!(sim.is_alive(supply));
        assert_eq!(sim.counter(wallet, money), Some(max));
        sim.step(&[change(before - max), Command::Despawn { entity: first }])
            .unwrap();
        let a = spawn_template(&mut sim, symbols, "E1", PLAYER, x - 1, y);
        let b = spawn_template(&mut sim, symbols, "E1", PLAYER, x + 1, y);
        approach(&mut sim, vec![a, b]);
        assert!(!sim.is_alive(supply), "{name}");
        assert_eq!(sim.counter(wallet, money), Some(before + 2000));
        assert_eq!(sim.counter(other, money), Some(original));
    }
}

#[test]
fn ecology_emission_waits_for_the_clip_and_an_empty_neighbor() {
    let (compiled, _) = compile_skirmish_pack();
    let symbols = &compiled.symbols;
    let mut sim = flat_skirmish_sim(&compiled, 3);
    let mut neighbors = vec![];
    for x in 9..=11 {
        for y in 9..=11 {
            if (x, y) != (10, 10) {
                neighbors.push(spawn_template(
                    &mut sim,
                    symbols,
                    "TREE01",
                    HouseId(2),
                    x,
                    y,
                ));
            }
        }
    }
    let source = spawn_template(&mut sim, symbols, "TIBTRE01", HouseId(2), 10, 10);
    let active = |s: &engine_sim::Sim| {
        s.has_tag(
            ScopeTarget::Entity(source),
            symbols.tag("Terrain_EmittingOre").unwrap(),
        )
    };
    let amounts = |s: &engine_sim::Sim| {
        let mut result = vec![];
        s.visit_tile_resources(|v| result.push((v.cell, v.amount)));
        result
    };
    for round in 0..2 {
        if round == 1 {
            sim.step(&[Command::Despawn {
                entity: neighbors[0],
            }])
            .unwrap();
        }
        for _ in 0..5000 {
            if active(&sim) {
                break;
            }
            sim.step(&[]).unwrap();
        }
        assert!(active(&sim));
        for _ in 0..32 {
            sim.step(&[]).unwrap();
            assert!(active(&sim));
            assert!(amounts(&sim).is_empty());
        }
        sim.step(&[]).unwrap();
        assert!(!active(&sim));
        if round == 0 {
            assert!(amounts(&sim).is_empty());
        }
    }
    assert_eq!(amounts(&sim), vec![(CellCoord { x: 9, y: 9 }, 4)]);
    let seeded_at = sim.frame();
    let miner = spawn_template(&mut sim, symbols, "CMIN", PLAYER, 9, 9);
    let mut ore = None;
    sim.visit_tile_resources(|v| ore = Some(v.resource));
    sim.step(&[Command::Gather {
        house: PLAYER,
        entities: vec![miner],
        resource: ore.unwrap(),
        target: Some(CellCoord { x: 9, y: 9 }),
    }])
    .unwrap();
    for _ in 0..150 {
        if amounts(&sim).is_empty() {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(amounts(&sim).is_empty());
    assert_eq!(
        sim.counter(
            ScopeTarget::Entity(miner),
            symbols.counter("Counter_ChronoOre").unwrap()
        ),
        // This single deposit is guaranteed one unit on every global growth tick.
        Some(4 + (sim.frame() / 660 - seeded_at / 660) as i64)
    );
    sim.step(&[Command::Despawn { entity: miner }]).unwrap();
    for _ in 0..5000 {
        if !amounts(&sim).is_empty() {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert_eq!(amounts(&sim), vec![(CellCoord { x: 9, y: 9 }, 4)]);
}

#[test]
fn ecology_destroying_a_fixture_reopens_the_cell() {
    let (compiled, _) = compile_skirmish_pack();
    let symbols = &compiled.symbols;
    for name in ["TREE27", "SIGN01", "CAKRMW", "GAFWLL_OnMap"] {
        let mut sim = flat_skirmish_sim(&compiled, 3);
        let tank = spawn_template(&mut sim, symbols, "HTNK", PLAYER, 7, 8);
        let obstacle = spawn_template(&mut sim, symbols, name, HouseId(2), 10, 8);
        let hp = sim.health(obstacle);
        for _ in 0..100 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.health(obstacle), hp, "ordinary guard fire on {name}");
        let target = CellCoord { x: 10, y: 8 };
        for _ in 0..900 {
            if !sim.is_alive(obstacle) {
                break;
            }
            sim.step(&[Command::ForceAttack {
                house: PLAYER,
                entities: vec![tank],
                target: AbilityTarget::Cell(target),
            }])
            .unwrap();
        }
        assert!(!sim.is_alive(obstacle), "{name}");
        sim.step(&[Command::Move {
            house: PLAYER,
            entities: vec![tank],
            target,
            append: false,
        }])
        .unwrap();
        for _ in 0..150 {
            sim.step(&[]).unwrap();
        }
        assert_eq!(sim.position(tank).unwrap().cell_floor(), target, "{name}");
    }
}

#[test]
fn ecology_source_skips_water_rock_and_existing_resources() {
    use engine_map::{StaticMap, TerrainCell};
    use engine_sim::{HouseSetup, InitialScene, InitialTileResource, Sim};
    use std::sync::Arc;
    let (compiled, _) = compile_skirmish_pack();
    let symbols = &compiled.symbols;
    let gem = engine_schema::TileResourceId(
        symbols
            .iter()
            .find(|s| {
                s.kind == engine_schema::RuleKind::TileResource && s.name == "TileResource_GemField"
            })
            .unwrap()
            .id,
    );
    let cell = CellCoord { x: 1, y: 1 };
    let mut tiles = vec![];
    for y in 0..2 {
        for x in 0..2 {
            tiles.push((
                CellCoord { x, y },
                TerrainCell {
                    height: 0,
                    ramp: 0,
                    edges: 15,
                    land_type: if x == 0 && y == 1 { 3 } else { 0 },
                    blocked: x == 1 && y == 0,
                },
            ));
        }
    }
    let map = Arc::new(StaticMap::from_cells(tiles).unwrap());
    for amount in [1, 12] {
        let scene = InitialScene {
            resources: vec![InitialTileResource {
                cell,
                resource: gem,
                amount,
            }],
            ..Default::default()
        };
        let mut sim = Sim::try_start_on_map(
            compiled.rules.clone(),
            vec![HouseSetup {
                side: 0,
                alliance: 0,
            }],
            map.clone(),
            &scene,
            &[],
        )
        .unwrap();
        let id = spawn_template(&mut sim, symbols, "TIBTRE02", PLAYER, 0, 0);
        let tag = symbols.tag("Terrain_EmittingOre").unwrap();
        let mut started = false;
        for _ in 0..5000 {
            sim.step(&[]).unwrap();
            if sim.has_tag(ScopeTarget::Entity(id), tag) {
                started = true;
            } else if started {
                break;
            }
        }
        assert!(started && !sim.has_tag(ScopeTarget::Entity(id), tag));
        let mut resources = vec![];
        sim.visit_tile_resources(|r| resources.push((r.cell, r.resource, r.amount)));
        assert_eq!(resources, [(cell, gem, amount)]);
    }
}
