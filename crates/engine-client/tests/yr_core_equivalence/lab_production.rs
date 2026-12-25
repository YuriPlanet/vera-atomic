// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! I34 secret lab production chain equivalence across plaintext rules.ini,
//! mounted yr-core.vrules preset pack, and standalone skirmish.vrules process.

use super::*;
use std::collections::{BTreeMap, BTreeSet};

const PLAYER: HouseId = HouseId(0);

struct Reward {
    tag: &'static str,
    ability: &'static str,
    product: &'static str,
    cross_factory: &'static str,
}

const REWARDS: [Reward; 8] = [
    Reward {
        tag: "SNIPE",
        ability: "TrainSNIPE",
        product: "SNIPE",
        cross_factory: "YABRCK",
    },
    Reward {
        tag: "TERROR",
        ability: "TrainTERROR",
        product: "TERROR",
        cross_factory: "GAPILE",
    },
    Reward {
        tag: "DESO",
        ability: "TrainDESO",
        product: "DESO",
        cross_factory: "GAPILE",
    },
    Reward {
        tag: "YURI",
        ability: "TrainYURI",
        product: "YURI",
        cross_factory: "NAHAND",
    },
    Reward {
        tag: "TNKD",
        ability: "TrainTNKD",
        product: "TNKD",
        cross_factory: "YAWEAP",
    },
    Reward {
        tag: "TTNK",
        ability: "TrainTTNK",
        product: "TTNK",
        cross_factory: "GAWEAP",
    },
    Reward {
        tag: "DTRUCK",
        ability: "TrainDTRUCK",
        product: "DTRUCK",
        cross_factory: "YAWEAP",
    },
    Reward {
        tag: "GTGCAN",
        ability: "BuildGTGCAN",
        product: "GTGCAN",
        cross_factory: "YACNST",
    },
];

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
    let houses = [0, 8, 9]
        .into_iter()
        .map(|side| HouseSetup {
            side,
            alliance: side,
        })
        .collect::<Vec<_>>();
    Sim::try_start_on_map(input.rules, houses, map, &InitialScene::default(), &[]).unwrap()
}

fn lab_tag_id(s: &Symbols, tag: &str) -> engine_schema::TagId {
    s.tag(&format!("Lab{tag}")).unwrap()
}

fn reward_count(sim: &Sim, s: &Symbols, tag: &str) -> i64 {
    let t = lab_tag_id(s, tag);
    sim.entities()
        .filter(|&e| sim.owner(e) == Some(PLAYER) && sim.has_tag(ScopeTarget::Entity(e), t))
        .count() as i64
}

fn place_blueprint(
    m: &mut Match,
    s: &Symbols,
    name: &str,
    target_x: i32,
    target_y: i32,
) -> EntityId {
    let place = s.ability("PlaceBuilding").unwrap();
    for ty in (10..48).step_by(2) {
        for tx in (10..58).step_by(2) {
            let before: BTreeSet<EntityId> = m.sims[0].entities().collect();
            m.step(&[spawn(s, PLAYER, name, 88, 88)]);
            let id = m.sims[0]
                .entities()
                .find(|e| !before.contains(e))
                .expect("newly spawned blueprint entity");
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
            m.step(&[Command::Despawn { entity: id }]);
            m.step(&[]);
        }
    }
    panic!("could not place {name} near requested ({target_x},{target_y})");
}

fn cash(sim: &Sim, s: &Symbols) -> i64 {
    sim.counter(ScopeTarget::House(PLAYER), s.counter("Money").unwrap())
        .unwrap()
}

fn fund(m: &mut Match, s: &Symbols) {
    m.step(&[Command::AddCounter {
        target: ScopeTarget::House(PLAYER),
        counter: s.counter("Money").unwrap(),
        delta: 500_000,
    }]);
}

fn produce(
    m: &mut Match,
    s: &Symbols,
    factory: EntityId,
    ability: &str,
    product: &str,
) -> EntityId {
    let before: BTreeSet<EntityId> = m.sims[0].entities().collect();
    let ab = s.ability(ability).unwrap();
    m.step(&[Command::RequestAbility {
        house: PLAYER,
        caster: factory.into(),
        ability: ab,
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
            }
            return found;
        }
    }
    panic!("{ability} failed to produce {product} on all three paths");
}

#[test]
fn secret_lab_grant_cross_production_and_abandon_match_on_three_paths() {
    let inputs = inputs();
    let symbols = inputs[0].symbols.clone();
    let s = &symbols;
    for spec in &REWARDS {
        assert!(s.ability(spec.ability).is_some());
        assert!(s.tag(&format!("Lab{}", spec.tag)).is_some());
    }
    let inputs_inf_q = inputs[0].rules.abilities[s.ability("TrainSNIPE").unwrap().0 as usize]
        .queue_manager
        .unwrap();
    let mut m = Match {
        sims: inputs.map(wide_match),
        frame: 0,
    };
    m.sims[1].set_presentation_enabled(true);

    // Non-blueprint yards and power stations spawn directly; cross factories place.
    m.step(&[
        spawn(s, PLAYER, "GACNST", 8, 8),
        spawn(s, PLAYER, "NACNST", 20, 8),
        spawn(s, PLAYER, "YACNST", 32, 8),
        spawn(s, PLAYER, "GAPOWR", 48, 8),
        spawn(s, PLAYER, "GAPOWR", 48, 18),
        spawn(s, PLAYER, "GAPOWR", 58, 8),
        spawn(s, PLAYER, "GAPOWR", 58, 18),
    ]);
    for _ in 0..20 {
        m.step(&[]);
    }

    let factories = ["YABRCK", "GAPILE", "NAHAND", "YAWEAP", "GAWEAP"];
    let mut factory_ids: BTreeMap<&str, EntityId> = BTreeMap::new();
    for (idx, name) in factories.iter().enumerate() {
        let fx = (14 + (idx % 3) * 14) as i32;
        let fy = (26 + (idx / 3) * 16) as i32;
        let id = place_blueprint(&mut m, s, name, fx, fy);
        factory_ids.insert(*name, id);
    }
    // YACNST non-blueprint already placed for GTGCAN.
    let yacnst = m.sims[0]
        .entities()
        .find(|&e| m.sims[0].template(e) == s.template("YACNST"))
        .unwrap();
    for _ in 0..20 {
        m.step(&[]);
    }

    // Pool draws are deterministic per lab slot; collect every reward kind.
    let mut found: BTreeSet<&str> = BTreeSet::new();
    let mut cursor = 0;
    while found.len() < 8 && cursor < 400 {
        let x = 4 + (cursor % 16) * 5;
        let y = 50 + (cursor / 16) * 5;
        m.step(&[spawn(s, PLAYER, "CASLAB", x, y)]);
        for spec in &REWARDS {
            if reward_count(&m.sims[0], s, spec.tag) > 0 {
                found.insert(spec.tag);
            }
        }
        cursor += 1;
    }
    assert_eq!(found.len(), 8, "pool must expose all 8 reward tags");
    for sim in &m.sims {
        for spec in &REWARDS {
            assert!(reward_count(sim, s, spec.tag) >= 1, "{}", spec.tag);
        }
    }

    fund(&mut m, s);
    for spec in &REWARDS {
        let factory = if spec.cross_factory == "YACNST" {
            yacnst
        } else {
            factory_ids[spec.cross_factory]
        };
        let ab = s.ability(spec.ability).unwrap();
        for sim in &m.sims {
            assert_eq!(
                sim.observe_production_admission(PLAYER, factory, ab, &mut 16_384),
                Ok(true),
                "{} cross admission on {}",
                spec.ability,
                spec.cross_factory
            );
        }
        let born = produce(&mut m, s, factory, spec.ability, spec.product);
        if spec.tag == "GTGCAN" {
            assert_eq!(m.sims[0].is_blueprint_pending(born), Some(true));
        }
    }

    // AbandonWhen on loss of all SNIPE lab sources: exact full refund of the
    // charging SNIPE order, and unrelated TNKD order unaffected afterwards.
    fund(&mut m, s);
    let before = cash(&m.sims[0], s);
    let snipe_ab = s.ability("TrainSNIPE").unwrap();
    let tnkd_ab = s.ability("TrainTNKD").unwrap();
    let yab = factory_ids["YABRCK"];
    let yaw = factory_ids["YAWEAP"];
    m.step(&[Command::RequestAbility {
        house: PLAYER,
        caster: yab.into(),
        ability: snipe_ab,
    }]);
    for _ in 0..15 {
        m.step(&[]);
    }
    assert!(
        before - cash(&m.sims[0], s) > 0,
        "active lab charge debited Money"
    );
    let snipe_tag = lab_tag_id(s, "SNIPE");
    let labs: Vec<EntityId> = m.sims[0]
        .entities()
        .filter(|&e| {
            sim_owner(&m.sims[0], e) && m.sims[0].has_tag(ScopeTarget::Entity(e), snipe_tag)
        })
        .collect();
    assert!(!labs.is_empty());
    let commands: Vec<Command> = labs
        .into_iter()
        .map(|e| Command::Despawn { entity: e })
        .collect();
    m.step(&commands);
    let inf_q = inputs_inf_q;
    for sim in &m.sims {
        assert_eq!(reward_count(sim, s, "SNIPE"), 0);
        assert_eq!(cash(sim, s), before, "SNIPE charge fully refunded once");
        assert!(
            sim.house_production_queue(PLAYER, inf_q)
                .iter()
                .all(|o| o.ability != snipe_ab),
            "abandoned SNIPE order removed"
        );
        assert_eq!(
            sim.observe_production_admission(PLAYER, yab, snipe_ab, &mut 16_384),
            Ok(false),
            "SNIPE denied without lab on American house"
        );
        assert!(reward_count(sim, s, "TNKD") >= 1);
    }

    // A different reward still holds its grant and produces on the same house.
    m.step(&[Command::RequestAbility {
        house: PLAYER,
        caster: yaw.into(),
        ability: tnkd_ab,
    }]);
    let _ = produce(&mut m, s, yaw, "TrainTNKD", "TNKD");
}

fn sim_owner(sim: &Sim, e: EntityId) -> bool {
    sim.owner(e) == Some(PLAYER)
}
