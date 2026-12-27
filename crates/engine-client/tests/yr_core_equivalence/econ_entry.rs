// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Live production, shared yard capacity, refunds, and placement on all three inputs.

use super::*;
use std::collections::BTreeSet;

#[path = "econ_entry/landmarks.rs"]
mod landmarks;

const PLAYER: HouseId = HouseId(0);

fn wide_match(input: Compilation) -> Sim {
    let ground = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let cells = (0..96)
        .flat_map(|y| (0..96).map(move |x| (CellCoord { x, y }, ground)))
        .collect();
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
    let houses = [0, 5, 9]
        .into_iter()
        .map(|side| HouseSetup {
            side,
            alliance: side,
        })
        .collect::<Vec<_>>();
    Sim::try_start_on_map(input.rules, houses, map, &InitialScene::default(), &[]).unwrap()
}

fn cash(sim: &Sim, s: &Symbols) -> i64 {
    sim.counter(ScopeTarget::House(PLAYER), s.counter("Money").unwrap())
        .unwrap()
}

fn place_blueprint(m: &mut Match, s: &Symbols, name: &str) -> EntityId {
    place_one_blueprint(m, s, name, None)
}

fn place_one_blueprint(
    m: &mut Match,
    s: &Symbols,
    name: &str,
    existing: Option<EntityId>,
) -> EntityId {
    let place = s.ability("PlaceBuilding").unwrap();
    for ty in (10..64).step_by(2) {
        for tx in (10..64).step_by(2) {
            let id = if let Some(id) = existing {
                id
            } else {
                let before: BTreeSet<EntityId> = m.sims[0].entities().collect();
                m.step(&[spawn(s, PLAYER, name, 90, 90)]);
                m.sims[0]
                    .entities()
                    .find(|e| !before.contains(e))
                    .expect("newly spawned blueprint")
            };
            m.step(&[Command::RequestAbility {
                house: PLAYER,
                caster: id.into(),
                ability: place,
            }]);
            let cast = m.sims[0].cast_sessions(id).first().map(|v| v.id);
            let mut placed = false;
            if let Some(cast) = cast {
                m.step(&[Command::SelectAbilityTarget {
                    stage: 0,
                    attempt: 0,
                    house: PLAYER,
                    caster: id.into(),
                    cast,
                    target: AbilityTarget::Cell(CellCoord { x: tx, y: ty }),
                }]);
                placed = m.sims[0].is_blueprint_pending(id) == Some(false);
            }
            if placed {
                for sim in &m.sims {
                    assert_eq!(sim.is_blueprint_pending(id), Some(false));
                    assert_eq!(sim.position(id), m.sims[0].position(id));
                }
                return id;
            }
            if existing.is_some() {
                // Keep failed cast state clean between attempts on the same entity.
                m.step(&[Command::Despawn { entity: id }]);
                panic!("produced blueprint {name} failed placement at first candidate ({tx},{ty})");
            }
            m.step(&[Command::Despawn { entity: id }]);
            m.step(&[]);
        }
    }
    panic!("could not place {name}");
}

fn produce(
    m: &mut Match,
    s: &Symbols,
    factory: EntityId,
    ability: &str,
    product: &str,
    expected_cost: i64,
) -> EntityId {
    let before: BTreeSet<EntityId> = m.sims[0].entities().collect();
    let cash_before = cash(&m.sims[0], s);
    m.step(&[Command::RequestAbility {
        house: PLAYER,
        caster: factory.into(),
        ability: s.ability(ability).unwrap(),
    }]);
    let prod_t = s.template(product).unwrap();
    for _ in 0..6000 {
        m.step(&[]);
        if let Some(found) = m.sims[0]
            .entities()
            .find(|e| !before.contains(e) && m.sims[0].template(*e) == Some(prod_t))
        {
            for sim in &m.sims {
                assert_eq!(sim.template(found), Some(prod_t));
                assert_eq!(sim.owner(found), Some(PLAYER));
                assert_eq!(
                    cash_before - cash(sim, s),
                    expected_cost,
                    "{ability} exact cost charged"
                );
            }
            return found;
        }
    }
    panic!("{ability} timed out producing {product}");
}

fn place_blueprint_probe(
    m: &mut Match,
    s: &Symbols,
    name: &str,
    x: i32,
    y: i32,
) -> Option<EntityId> {
    let place = s.ability("PlaceBuilding").unwrap();
    let before: BTreeSet<EntityId> = m.sims[0].entities().collect();
    m.step(&[spawn(s, PLAYER, name, 90, 90)]);
    let id = m.sims[0].entities().find(|e| !before.contains(e)).unwrap();
    m.step(&[Command::RequestAbility {
        house: PLAYER,
        caster: id.into(),
        ability: place,
    }]);
    if let Some(cast) = m.sims[0].cast_sessions(id).first().map(|v| v.id) {
        m.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: PLAYER,
            caster: id.into(),
            cast,
            target: AbilityTarget::Cell(CellCoord { x, y }),
        }]);
        if m.sims[0].is_blueprint_pending(id) == Some(false) {
            return Some(id);
        }
    }
    m.step(&[Command::Despawn { entity: id }]);
    None
}

#[test]
fn two_yards_share_building_capacity_and_return_the_single_active_bill_once() {
    use engine_sim::{OperationId, ProductionDiagnosticKind};

    let paths = inputs();
    let s = paths[0].symbols.clone();
    let ability = s.ability("BuildGAPOWR").unwrap();
    let manager = paths[0].rules.abilities[ability.0 as usize]
        .queue_manager
        .unwrap();
    let mut m = Match {
        sims: paths.map(wide_match),
        frame: 0,
    };
    m.step(&[
        spawn(&s, PLAYER, "GACNST", 8, 8),
        spawn(&s, PLAYER, "GACNST", 24, 8),
        Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Money").unwrap(),
            delta: 10_000,
        },
    ]);
    let yards: Vec<_> = m.sims[0]
        .entities()
        .filter(|&id| m.sims[0].template(id) == s.template("GACNST"))
        .collect();
    assert_eq!(yards.len(), 2);
    let order = |n: usize| Command::RequestAbility {
        house: PLAYER,
        caster: yards[n % 2].into(),
        ability,
    };
    let opening = cash(&m.sims[0], &s);
    m.step(&[order(0), order(1), order(2), order(3), order(4)]);
    m.until(32);
    let full = m.sims[0].house_production_queue(PLAYER, manager);
    assert_eq!(full.len(), 4);
    assert!(full.iter().all(|o| o.ability == ability));
    assert!(full[0].due_frame.is_some());
    assert!(full[1..].iter().all(|o| o.due_frame.is_none()));
    for sim in &m.sims {
        for &yard in &yards {
            assert_eq!(
                sim.observe_production_denial(PLAYER, yard, ability, &mut 16_384),
                Ok(Some(ProductionDiagnosticKind::QueueFull))
            );
        }
        assert!((1..800).contains(&(opening - cash(sim, &s))));
    }
    let cancel = |n: usize| Command::CancelOperation {
        house: PLAYER,
        operation: OperationId::HouseProduction {
            manager,
            order: full[n].id,
        },
    };
    m.step(&[cancel(3), cancel(2), cancel(1), cancel(0)]);
    m.step(&[cancel(0)]);
    for sim in &m.sims {
        assert!(sim.house_production_queue(PLAYER, manager).is_empty());
        assert_eq!(cash(sim, &s), opening);
        assert_eq!(
            sim.observe_production_batch_capacity(PLAYER, yards[1], ability),
            Ok(4)
        );
    }
}

#[test]
fn economy_and_spy_entries_produce_from_real_queues_and_activate_satellite() {
    let inputs = inputs();
    let symbols = inputs[0].symbols.clone();
    let s = &symbols;
    let mut m = Match {
        sims: inputs.map(wide_match),
        frame: 0,
    };
    assert!(m.sims[1].set_simulation_workers(4));
    assert!(m.sims[2].set_simulation_workers(8));
    m.sims[1].set_presentation_enabled(true);

    m.step(&[
        spawn(s, PLAYER, "GACNST", 8, 8),
        spawn(s, PLAYER, "NACNST", 24, 8),
        spawn(s, PLAYER, "GAPOWR", 40, 8),
        spawn(s, PLAYER, "GAPOWR", 40, 18),
        spawn(s, PLAYER, "GAPOWR", 52, 8),
        spawn(s, PLAYER, "GAPOWR", 52, 18),
        Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("PowerSupply").unwrap(),
            delta: 2000,
        },
        Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Money").unwrap(),
            delta: 500_000,
        },
    ]);
    for _ in 0..20 {
        m.step(&[]);
    }

    let gacnst = m.sims[0]
        .entities()
        .find(|&e| m.sims[0].template(e) == s.template("GACNST"))
        .unwrap();
    let nacnst = m.sims[0]
        .entities()
        .find(|&e| m.sims[0].template(e) == s.template("NACNST"))
        .unwrap();

    // Phase 1: no labs, refinery or barracks -> all four entries reject with zero charge.
    for (factory, ability) in [
        (gacnst, "BuildGAOREP"),
        (gacnst, "BuildGASPYSAT"),
        (nacnst, "BuildNAINDP"),
    ] {
        let before = cash(&m.sims[0], s);
        m.step(&[Command::RequestAbility {
            house: PLAYER,
            caster: factory.into(),
            ability: s.ability(ability).unwrap(),
        }]);
        for sim in &m.sims {
            assert_eq!(cash(sim, s), before, "{ability} rejected without charge");
            assert!(
                sim.production_queue(factory).is_empty(),
                "{ability} queue empty"
            );
        }
    }

    // Phase 2: build real prerequisites (barracks, refinery, both battle labs).
    place_blueprint(&mut m, s, "GAPILE");
    place_blueprint(&mut m, s, "GAREFN");
    place_blueprint(&mut m, s, "GATECH");
    place_blueprint(&mut m, s, "NATECH");
    for _ in 0..30 {
        m.step(&[]);
    }

    let barracks = m.sims[0]
        .entities()
        .find(|&e| {
            m.sims[0].template(e) == s.template("GAPILE") && m.sims[0].owner(e) == Some(PLAYER)
        })
        .unwrap();
    for (factory, ability) in [
        (gacnst, "BuildGAOREP"),
        (gacnst, "BuildGASPYSAT"),
        (nacnst, "BuildNAINDP"),
        (barracks, "TrainSPY"),
    ] {
        let ab = s.ability(ability).unwrap();
        for sim in &m.sims {
            assert_eq!(
                sim.observe_production_admission(PLAYER, factory, ab, &mut 16_384),
                Ok(true),
                "{ability} admitted after real prerequisites"
            );
        }
    }

    // Real infantry production first, then each building queue serially.
    let spy = produce(&mut m, s, barracks, "TrainSPY", "SPY", 1000);
    assert_eq!(m.sims[0].is_blueprint_pending(spy), Some(false));
    let _rep = produce(&mut m, s, gacnst, "BuildGAOREP", "GAOREP", 2500);
    let sat_bp = produce(&mut m, s, gacnst, "BuildGASPYSAT", "GASPYSAT", 1500);
    assert_eq!(m.sims[0].is_blueprint_pending(sat_bp), Some(true));
    let _ind = produce(&mut m, s, nacnst, "BuildNAINDP", "NAINDP", 2500);

    // Place the produced satellite through PlaceBuilding and verify map reveal.
    let far = CellCoord { x: 70, y: 70 };
    assert_eq!(
        m.sims[0].fog_at(PLAYER, far),
        Some(engine_sim::FogCell::Unexplored)
    );
    let place = s.ability("PlaceBuilding").unwrap();
    let mut target_cell = None;
    'outer: for py in (4..84).step_by(2) {
        for px in (4..84).step_by(2) {
            let probe = place_blueprint_probe(&mut m, s, "GASPYSAT", px, py);
            if let Some(id) = probe {
                target_cell = Some((px, py));
                m.step(&[Command::Despawn { entity: id }]);
                for _ in 0..4 {
                    m.step(&[]);
                }
                break 'outer;
            }
        }
    }
    let (x, y) = target_cell.expect("probe found satellite placement cell");
    m.step(&[Command::RequestAbility {
        house: PLAYER,
        caster: sat_bp.into(),
        ability: place,
    }]);
    let cast = m.sims[0]
        .cast_sessions(sat_bp)
        .first()
        .map(|v| v.id)
        .expect("cast session");
    m.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: PLAYER,
        caster: sat_bp.into(),
        cast,
        target: AbilityTarget::Cell(CellCoord { x, y }),
    }]);
    for sim in &m.sims {
        assert_eq!(sim.is_blueprint_pending(sat_bp), Some(false));
    }
    for _ in 0..130 {
        m.step(&[]);
    }
    for sim in &m.sims {
        assert_ne!(
            sim.fog_at(PLAYER, far),
            Some(engine_sim::FogCell::Unexplored)
        );
    }
}
