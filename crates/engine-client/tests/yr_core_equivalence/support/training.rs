// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn owned(sim: &Sim, s: &Symbols, name: &str) -> Vec<EntityId> {
    let template = s.template(name).unwrap();
    sim.entities()
        .filter(|&e| sim.owner(e) == Some(AGENT) && sim.template(e) == Some(template))
        .collect()
}

fn veteran(sim: &Sim, s: &Symbols, id: EntityId) -> bool {
    sim.has_tag(ScopeTarget::Entity(id), s.tag("Rank_Veteran").unwrap())
}

#[test]
fn an_infiltrated_school_trains_clones_and_flying_recruits_but_not_existing_forms() {
    let paths = inputs();
    let s = paths[0].symbols.clone();
    let sims = paths.map(|input| {
        let (mut sim, s) = setup(input);
        infiltrator_camp(&mut sim, &s);
        sim.step(&[
            spawn(&s, AGENT, "NACLON", 2, 2),
            spawn(&s, AGENT, "E1", 34, 26),
        ])
        .unwrap();
        let vat = owned(&sim, &s, "NACLON")[0];
        sim.step(&[issue(&s, vat, "Ability_PlaceBuilding")])
            .unwrap();
        sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: AGENT,
            caster: vat.into(),
            cast: sim.cast_sessions(vat)[0].id,
            target: AbilityTarget::Cell(CellCoord { x: 38, y: 30 }),
        }])
        .unwrap();
        assert_eq!(sim.is_blueprint_pending(vat), Some(false));
        let camp = site(&mut sim, &s, "NAHAND", 15, 10);
        let lab = site(&mut sim, &s, "GATECH", 15, 15);
        let plant = site(&mut sim, &s, "NAWEAP", 10, 15);
        infiltrate(&mut sim, &s, camp, 19, 10);
        infiltrate(&mut sim, &s, lab, 15, 19);
        infiltrate(&mut sim, &s, plant, 9, 15);
        sim
    });
    let mut m = Match { sims, frame: 0 };
    m.check();
    let first = owned(&m.sims[0], &s, "E1")[0];
    assert!(!veteran(&m.sims[0], &s, first));
    for (order, form) in [("E1_Deploy", "E1_FormDeployed"), ("E1_Undeploy", "E1")] {
        let src = if form == "E1" {
            "E1_FormDeployed"
        } else {
            "E1"
        };
        let actor = owned(&m.sims[0], &s, src)[0];
        m.step(&[issue(&s, actor, order)]);
        let switched = owned(&m.sims[0], &s, form)[0];
        assert!(!veteran(&m.sims[0], &s, switched));
        assert_eq!(unit_charge(&m.sims[0], &s, switched, "Rank_Experience"), 0);
        m.until(m.frame + 3);
    }
    m.step(&[
        spawn(&s, AGENT, "JUMPJET", 34, 30),
        spawn(&s, AGENT, "ZEP", 33, 31),
        spawn(&s, AGENT, "IVAN", 34, 32),
        spawn(&s, AGENT, "HTNK", 35, 32),
        spawn(&s, AGENT, "ORCA", 36, 32),
    ]);
    for (name, trained) in [
        ("JUMPJET", true),
        ("ZEP", true),
        ("IVAN", false),
        ("HTNK", true),
        ("ORCA", false),
    ] {
        assert_eq!(
            veteran(&m.sims[0], &s, owned(&m.sims[0], &s, name)[0]),
            trained,
            "{name}"
        );
    }
    let camp = owned(&m.sims[0], &s, "GAPILE")[0];
    let before = charge(&m.sims[0], &s, AGENT, "Economy_Credits");
    m.step(&[issue(&s, camp, "CCOMAND_Train")]);
    m.until(1310);
    let sim = &m.sims[0];
    let products = owned(sim, &s, "CCOMAND");
    assert_eq!(products.len(), 2, "{:?}", sim.production_diagnostics());
    for unit in products {
        assert!(veteran(sim, &s, unit));
        assert_eq!(unit_charge(sim, &s, unit, "Rank_Experience"), 3 * 2000);
    }
    assert_eq!(before - charge(sim, &s, AGENT, "Economy_Credits"), 2000);
}

#[test]
fn stolen_factory_training_distinguishes_naval_units_from_land_and_flying_vehicles() {
    let (mut m, s) = super::super::super::repairs::coast(&[("GACNST", PLAYER, 10, 10, None)]);
    for sim in &mut m.sims {
        sim.step(&[Command::SetAlliance {
            house: AGENT,
            alliance: 1,
        }])
        .unwrap();
        let factory = site(sim, &s, "GAWEAP", 14, 10);
        infiltrate(sim, &s, factory, 15, 15);
    }
    m.check();
    m.step(&[
        spawn(&s, AGENT, "HTNK", 4, 25),
        spawn(&s, AGENT, "ZEP", 5, 26),
        spawn(&s, AGENT, "HYD", 29, 18),
        spawn(&s, AGENT, "DEST", 32, 18),
    ]);
    for (name, trained) in [
        ("HTNK", true),
        ("ZEP", true),
        ("HYD", false),
        ("DEST", false),
    ] {
        let unit = owned(&m.sims[0], &s, name)[0];
        assert_eq!(veteran(&m.sims[0], &s, unit), trained, "{name}");
        assert_eq!(
            unit_charge(&m.sims[0], &s, unit, "Rank_Experience") > 0,
            trained,
            "{name}"
        );
    }
}

fn industry(m: &mut Match, s: &Symbols) -> EntityId {
    for sim in &mut m.sims {
        site(sim, s, "NAINDP", 10, 15);
    }
    m.check();
    unit(&m.sims[0], s, "NAINDP")
}

#[test]
fn cross_factory_research_keeps_the_locked_price_until_the_last_grant_is_revoked() {
    let paths = inputs();
    let s = paths[0].symbols.clone();
    let sims = paths.map(|input| {
        let (mut sim, s) = setup(input);
        site(&mut sim, &s, "NAWEAP", 15, 10);
        sim
    });
    let mut m = Match { sims, frame: 0 };
    m.check();
    let factory = unit(&m.sims[0], &s, "NAWEAP");
    let train = |name: &str| Command::RequestAbility {
        house: PLAYER,
        caster: factory.into(),
        ability: s.ability(name).unwrap(),
    };
    let before = funds(&m.sims[0], &s);
    let tag = s.tag("Support_LabTNKD").unwrap();
    let mut grants = Vec::new();
    for i in 0..70 {
        m.step(&[spawn(
            &s,
            PLAYER,
            "CASLAB",
            4 + (i % 14) * 4,
            24 + (i / 14) * 4,
        )]);
        grants = find(&m.sims[0], &s, "CASLAB")
            .into_iter()
            .filter(|&lab| m.sims[0].has_tag(ScopeTarget::Entity(lab), tag))
            .collect();
        if grants.len() == 2 {
            break;
        }
    }
    assert_eq!(grants.len(), 2);
    // The first order starts at full price. Only its waiting successor sees the new plant.
    m.step(&[train("HTNK_Train"), train("TNKD_Train")]);
    assert_eq!(m.sims[0].production_queue(factory).len(), 2);
    m.until(m.frame + 30);
    let plant = industry(&mut m, &s);
    for _ in 0..800 {
        m.step(&[]);
        if !find(&m.sims[0], &s, "HTNK").is_empty() {
            break;
        }
    }
    assert_eq!(find(&m.sims[0], &s, "HTNK").len(), 1);
    m.until(m.frame + 30);
    assert!(before - funds(&m.sims[0], &s) > 900);
    m.step(&[
        Command::Despawn { entity: grants[0] },
        Command::Despawn { entity: plant },
    ]);
    assert_eq!(m.sims[0].production_queue(factory).len(), 1);
    m.until(m.frame + 660);
    assert_eq!(find(&m.sims[0], &s, "TNKD").len(), 1);
    assert_eq!(before - funds(&m.sims[0], &s), 900 + 675);

    // Revoking the final source removes both the partially paid and the waiting order.
    let plant = industry(&mut m, &s);
    let balance = funds(&m.sims[0], &s);
    m.step(&[train("TNKD_Train"), train("TNKD_Train")]);
    m.until(m.frame + 100);
    assert_eq!(m.sims[0].production_queue(factory).len(), 2);
    assert!((1..675).contains(&(balance - funds(&m.sims[0], &s))));
    m.step(&[
        Command::Despawn { entity: grants[1] },
        Command::Despawn { entity: plant },
    ]);
    assert!(m.sims[0].production_queue(factory).is_empty());
    assert_eq!(funds(&m.sims[0], &s), balance);
    m.step(&[train("TNKD_Train")]);
    m.until(m.frame + 40);
    assert!(m.sims[0].production_queue(factory).is_empty());
    assert_eq!(funds(&m.sims[0], &s), balance);
    assert_eq!(find(&m.sims[0], &s, "TNKD").len(), 1);
}
