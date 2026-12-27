// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! I34 secret lab production chain equivalence across plaintext rules.ini,
//! mounted yr-core.vrules preset pack, and standalone skirmish.vrules process.

use super::production::{PLAYER, arena, cash, place_blueprint, produce};
use super::*;
use std::collections::BTreeMap;

struct Reward {
    ability: &'static str,
    product: &'static str,
    cross_factory: &'static str,
    cost: i64,
}

const REWARDS: [Reward; 8] = [
    Reward {
        cost: 600,
        ability: "SNIPE_Train",
        product: "SNIPE",
        cross_factory: "YABRCK",
    },
    Reward {
        cost: 200,
        ability: "TERROR_Train",
        product: "TERROR",
        cross_factory: "GAPILE",
    },
    Reward {
        cost: 600,
        ability: "DESO_Train",
        product: "DESO",
        cross_factory: "GAPILE",
    },
    Reward {
        cost: 800,
        ability: "YURI_Train",
        product: "YURI",
        cross_factory: "NAHAND",
    },
    Reward {
        cost: 900,
        ability: "TNKD_Train",
        product: "TNKD",
        cross_factory: "YAWEAP",
    },
    Reward {
        cost: 1200,
        ability: "TTNK_Train",
        product: "TTNK",
        cross_factory: "GAWEAP",
    },
    Reward {
        cost: 1500,
        ability: "DTRUCK_Train",
        product: "DTRUCK",
        cross_factory: "YAWEAP",
    },
    Reward {
        cost: 2000,
        ability: "GTGCAN_Build",
        product: "GTGCAN",
        cross_factory: "YACNST",
    },
];

fn lab_tag_id(s: &Symbols, tag: &str) -> engine_schema::TagId {
    s.tag(&format!("Support_Lab{tag}")).unwrap()
}

fn reward_count(sim: &Sim, s: &Symbols, tag: &str) -> i64 {
    let t = lab_tag_id(s, tag);
    sim.entities()
        .filter(|&e| sim.owner(e) == Some(PLAYER) && sim.has_tag(ScopeTarget::Entity(e), t))
        .count() as i64
}

fn fund(m: &mut Match, s: &Symbols) {
    m.step(&[Command::AddCounter {
        target: ScopeTarget::House(PLAYER),
        counter: s.counter("Economy_Credits").unwrap(),
        delta: 500_000,
    }]);
}

#[test]
fn secret_lab_grant_cross_production_and_abandon_match_on_three_paths() {
    let inputs = inputs();
    let symbols = inputs[0].symbols.clone();
    let s = &symbols;
    let inf_q = inputs[0].rules.abilities[s.ability("SNIPE_Train").unwrap().0 as usize]
        .queue_manager
        .unwrap();
    let mut m = Match {
        sims: inputs.map(|input| arena(input, 40, 8)),
        frame: 0,
    };
    m.sims[1].set_presentation_enabled(true);

    // Yards spawn directly. Plants and production buildings must be placed to operate.
    m.step(&[
        spawn(s, PLAYER, "GACNST", 8, 8),
        spawn(s, PLAYER, "NACNST", 20, 8),
        spawn(s, PLAYER, "YACNST", 32, 8),
    ]);
    for _ in 0..3 {
        place_blueprint(&mut m, s, "GAPOWR");
    }
    let mut factory_ids: BTreeMap<_, _> = ["YABRCK", "GAPILE", "NAHAND", "YAWEAP", "GAWEAP"]
        .map(|name| (name, place_blueprint(&mut m, s, name)))
        .into();
    let yacnst = m.sims[0]
        .entities()
        .find(|&e| m.sims[0].template(e) == s.template("YACNST"))
        .unwrap();
    factory_ids.insert("YACNST", yacnst);
    m.until(m.frame + 20);
    for sim in &m.sims {
        assert_eq!(
            sim.counter(
                ScopeTarget::House(PLAYER),
                s.counter("Power_Supply").unwrap()
            ),
            Some(600)
        );
    }

    // Pool draws are deterministic per lab slot; collect every reward kind.
    // Keep draws inside the map, away from the yards and factory exits.
    let cells = (16..38)
        .step_by(4)
        .flat_map(|y| (1..38).step_by(4).map(move |x| (x, y)));
    for (x, y) in cells {
        m.step(&[spawn(s, PLAYER, "CASLAB", x, y)]);
        if REWARDS
            .iter()
            .all(|spec| reward_count(&m.sims[0], s, spec.product) > 0)
        {
            break;
        }
    }
    for sim in &m.sims {
        for spec in &REWARDS {
            assert!(reward_count(sim, s, spec.product) >= 1, "{}", spec.product);
        }
    }

    fund(&mut m, s);
    for spec in &REWARDS {
        let factory = factory_ids[spec.cross_factory];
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
        let born = produce(&mut m, s, factory, spec.ability, spec.product, spec.cost);
        if spec.product == "GTGCAN" {
            assert_eq!(m.sims[0].is_blueprint_pending(born), Some(true));
        }
    }

    // AbandonWhen on loss of all SNIPE lab sources: exact full refund of the
    // charging SNIPE order, and unrelated TNKD order unaffected afterwards.
    fund(&mut m, s);
    let before = cash(&m.sims[0], s);
    let snipe_ab = s.ability("SNIPE_Train").unwrap();
    let yab = factory_ids["YABRCK"];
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
        "active lab charge debited Economy_Credits"
    );
    let snipe_tag = lab_tag_id(s, "SNIPE");
    let labs: Vec<EntityId> = m.sims[0]
        .entities()
        .filter(|&e| {
            m.sims[0].owner(e) == Some(PLAYER)
                && m.sims[0].has_tag(ScopeTarget::Entity(e), snipe_tag)
        })
        .collect();
    assert!(!labs.is_empty());
    let commands: Vec<Command> = labs
        .into_iter()
        .map(|e| Command::Despawn { entity: e })
        .collect();
    m.step(&commands);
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

    // Issue exactly one new order. A duplicate would leave a second charge pending.
    let factory = factory_ids["YAWEAP"];
    produce(&mut m, s, factory, "TNKD_Train", "TNKD", 900);
    for sim in &m.sims {
        assert!(sim.production_queue(factory).is_empty());
    }
}
