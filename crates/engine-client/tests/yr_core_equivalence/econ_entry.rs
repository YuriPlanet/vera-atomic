// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Live production, shared yard capacity, refunds, and placement on all three inputs.

use super::production::{PLAYER, arena, cash, place_blueprint, place_existing, produce};
use super::*;

#[path = "econ_entry/landmarks.rs"]
mod landmarks;

fn wide_match(input: Compilation) -> Sim {
    arena(input, 96, 5)
}

#[test]
fn two_yards_share_building_capacity_and_return_the_single_active_bill_once() {
    use engine_sim::{OperationId, ProductionDiagnosticKind};

    let paths = inputs();
    let s = paths[0].symbols.clone();
    let ability = s.ability("GAPOWR_Build").unwrap();
    let manager = paths[0].rules.abilities[ability.0 as usize]
        .queue_manager
        .unwrap();
    let mut m = Match {
        sims: paths.map(|input| arena(input, 40, 5)),
        frame: 0,
    };
    m.step(&[
        spawn(&s, PLAYER, "GACNST", 8, 8),
        spawn(&s, PLAYER, "GACNST", 24, 8),
        Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Economy_Credits").unwrap(),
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
        sims: inputs.map(|input| arena(input, 40, 5)),
        frame: 0,
    };
    assert!(m.sims[1].set_simulation_workers(4));
    assert!(m.sims[2].set_simulation_workers(8));
    m.sims[1].set_presentation_enabled(true);

    m.step(&[
        spawn(s, PLAYER, "GACNST", 8, 8),
        spawn(s, PLAYER, "NACNST", 24, 8),
        Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: s.counter("Economy_Credits").unwrap(),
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

    // Plants are pending blueprints until placed, just like the factories.
    for _ in 0..3 {
        place_blueprint(&mut m, s, "GAPOWR");
    }
    let barracks = place_blueprint(&mut m, s, "GAPILE");
    // Neither refinery nor lab present. Test the actual gates, including the spy.
    for (factory, ability) in [
        (gacnst, "GAOREP_Build"),
        (gacnst, "GASPYSAT_Build"),
        (nacnst, "NAINDP_Build"),
        (barracks, "SPY_Train"),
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

    // Place the missing prerequisites and retry through the same factories.
    place_blueprint(&mut m, s, "GAREFN");
    place_blueprint(&mut m, s, "GATECH");
    place_blueprint(&mut m, s, "NATECH");
    for _ in 0..30 {
        m.step(&[]);
    }

    for (factory, ability) in [
        (gacnst, "GAOREP_Build"),
        (gacnst, "GASPYSAT_Build"),
        (nacnst, "NAINDP_Build"),
        (barracks, "SPY_Train"),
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
    let spy = produce(&mut m, s, barracks, "SPY_Train", "SPY", 1000);
    assert_eq!(m.sims[0].is_blueprint_pending(spy), Some(false));
    let _rep = produce(&mut m, s, gacnst, "GAOREP_Build", "GAOREP", 2500);
    let sat_bp = produce(&mut m, s, gacnst, "GASPYSAT_Build", "GASPYSAT", 1500);
    assert_eq!(m.sims[0].is_blueprint_pending(sat_bp), Some(true));
    let _ind = produce(&mut m, s, nacnst, "NAINDP_Build", "NAINDP", 2500);

    // Place the produced satellite through Ability_PlaceBuilding and verify map reveal.
    let far = CellCoord { x: 36, y: 36 };
    for sim in &m.sims {
        assert_eq!(
            sim.fog_at(PLAYER, far),
            Some(engine_sim::FogCell::Unexplored)
        );
    }
    place_existing(&mut m, s, sat_bp);
    m.until(m.frame + 15);
    for sim in &m.sims {
        assert!(sim.has_tag(
            ScopeTarget::Entity(sat_bp),
            s.tag("Specialist_SatelliteFeed").unwrap()
        ));
        assert_eq!(sim.fog_at(PLAYER, far), Some(engine_sim::FogCell::Visible));
        assert_eq!(
            sim.fog_at(HouseId(1), far),
            Some(engine_sim::FogCell::Unexplored)
        );
    }
}
