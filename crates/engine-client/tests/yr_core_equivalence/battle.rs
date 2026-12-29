// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_sim::{FogCell, PresentationEvent};

#[test]
fn committed_disclosure_uses_only_the_victim_and_the_configured_attacks() {
    let inputs = inputs();
    let symbols = inputs[0].symbols.clone();
    let mut game = Match {
        sims: inputs
            .map(|input| new_match_with_fog(input, Some(engine_schema::FogMode::ShroudAndFog))),
        frame: 0,
    };
    // The two other inputs also act as twins with capture switched off.
    game.sims[0].set_presentation_enabled(true);
    let rows = [
        ("GHOST", 3, true),
        ("SNIPE", 11, false),
        ("VIRUS", 19, false),
        ("MGTK", 27, false),
    ];
    let victim = HouseId(1);
    let orders = rows
        .into_iter()
        .flat_map(|(name, y, _)| {
            [
                spawn(&symbols, PLAYER, name, 4, y),
                spawn(&symbols, victim, "E2", 10, y),
            ]
        })
        .collect::<Vec<_>>();
    game.step(&orders);
    let mut fired = [false; 4];
    for _ in 0..12 {
        let sim = &game.sims[0];
        for entry in sim.presentation_events() {
            if let PresentationEvent::WeaponFired {
                source_template,
                target: Some(_),
                ..
            } = entry
            {
                let Some(index) = rows
                    .iter()
                    .position(|(name, _, _)| symbols.template(name) == Some(*source_template))
                else {
                    continue;
                };
                fired[index] = true;
                let (name, y, disclose) = rows[index];
                let visible = |h, x| sim.fog_at(h, CellCoord { x, y }) == Some(FogCell::Visible);
                assert_eq!(visible(victim, 4), disclose, "{name} origin");
                assert_eq!(visible(victim, 1), disclose, "{name} radius three");
                assert!(!visible(victim, 0), "{name} radius four");
                assert!(!visible(HouseId(2), 4));
            }
        }
        game.step(&[]);
    }
    assert_eq!(fired, [true; 4], "all four sources must really fire");
    for (name, y, disclose) in rows {
        assert_eq!(
            game.sims[0].fog_at(victim, CellCoord { x: 4, y }),
            Some(if disclose {
                FogCell::Fog
            } else {
                FogCell::Unexplored
            }),
            "{name} memory"
        );
    }
}

#[test]
fn relay_windup_loses_power_before_commit_and_restarts_without_phantom_damage() {
    use engine_sim::ChargePhase;
    let inputs = inputs();
    let s = inputs[0].symbols.clone();
    let mut m = Match {
        sims: inputs.map(new_match),
        frame: 0,
    };
    m.sims[0].set_presentation_enabled(true);
    let enemy = HouseId(1);
    let cast = |caster: engine_sim::EntityId, name: &str| Command::RequestAbility {
        house: PLAYER,
        caster: caster.into(),
        ability: s.ability(name).unwrap(),
    };
    let add = |m: &mut Match, name: &str, x: i32, y: i32| {
        m.step(&[spawn(&s, PLAYER, name, x, y)]);
        let id = *find(&m.sims[0], &s, name).last().unwrap();
        m.step(&[cast(id, "Ability_PlaceBuilding")]);
        m.place(id);
        assert_eq!(m.sims[0].is_blueprint_pending(id), Some(false));
        id
    };
    m.step(&[spawn(&s, PLAYER, "AMCV", 11, 11)]);
    m.step(&[cast(unit(&m.sims[0], &s, "AMCV"), "AMCV_Deploy")]);
    let plant = add(&mut m, "GAPOWR", 15, 10);
    let main = add(&mut m, "ATESLA", 10, 15);
    let relay = add(&mut m, "ATESLA", 10, 16);
    let salute = engine_schema::UiSlotId(
        s.iter()
            .find(|f| f.kind == RuleKind::UiSlot && f.name == "Slot_Salute")
            .unwrap()
            .id,
    );
    let shot = s.ability("PrismShot").unwrap();
    let phase = |m: &Match, expected| {
        let events = m.sims[0].presentation_events();
        assert!(
            events.iter().any(
                |e| matches!(e, PresentationEvent::Charge {source,ability,phase,..}
            if *source==main && *ability==shot && *phase==expected)
            ),
            "at {} expected {expected:?}, got {events:?}",
            m.frame
        );
    };
    m.step(&[
        spawn(&s, enemy, "HTNK", 17, 15),
        Command::SignalUi {
            house: PLAYER,
            slot: salute,
        },
    ]);
    let target = m.sims[0]
        .entities()
        .find(|&id| m.sims[0].owner(id) == Some(enemy))
        .unwrap();
    let hp = |m: &Match| m.sims[0].health(target).unwrap().0;
    assert_eq!(m.sims[0].ui_signal(PLAYER), Some(salute));
    assert_eq!(m.sims[1].ui_signal(PLAYER), None);
    phase(&m, ChargePhase::Started);
    for t in 0..14 {
        assert_eq!(m.sims[0].contributors(main), Some(1));
        assert_eq!(m.sims[0].charge_elapsed(relay, shot), Some(t));
        m.step(&[]);
    }
    m.step(&[cast(plant, "Structure_Sell")]);
    assert_eq!(
        m.sims[0].counter(
            ScopeTarget::House(PLAYER),
            s.counter("Power_Supply").unwrap()
        ),
        Some(0)
    );
    // Selling is itself a cast. It settles after this step's validation pass.
    assert_eq!(m.sims[0].charge_elapsed(main, shot), Some(15));
    m.step(&[]);
    phase(&m, ChargePhase::Interrupted);
    assert_eq!(m.sims[0].contributors(main), Some(0));
    assert_eq!(m.sims[0].charge_elapsed(relay, shot), None);
    m.until(m.frame + 28);
    assert_eq!(hp(&m), 400);
    add(&mut m, "GAPOWR", 15, 10);
    phase(&m, ChargePhase::Started);
    m.until(m.frame + 27);
    assert_eq!(m.sims[0].charge_elapsed(main, shot), Some(27));
    assert_eq!(hp(&m), 400);
    m.step(&[]);
    phase(&m, ChargePhase::Ready);
    assert_eq!(hp(&m), 100);
    assert!(m.sims[0].presentation_events().iter().any(|e| matches!(e,
        PresentationEvent::Assisted {source,receiver,..} if *source==relay && *receiver==main)));
    m.until(m.frame + 44);
    assert_eq!(m.sims[0].charge_elapsed(relay, shot), None);
}

fn only(m: &Match, s: &Symbols, name: &str) -> EntityId {
    let t = s.template(name).unwrap();
    let mut matched = m.sims[0]
        .entities()
        .filter(|&e| m.sims[0].template(e) == Some(t));
    let first = matched
        .next()
        .unwrap_or_else(|| panic!("missing {name} at {}", m.frame));
    assert_eq!(matched.next(), None, "duplicate {name}");
    first
}

#[test]
fn mobile_axis_and_cover_follow_the_same_hits_on_every_rule_path() {
    let inputs = inputs();
    let s = inputs[0].symbols.clone();
    let mut m = Match {
        sims: inputs.map(new_match),
        frame: 0,
    };
    m.sims[0].set_presentation_enabled(true);
    m.step(&[
        spawn(&s, PLAYER, "MTNK", 20, 25),
        spawn(&s, HouseId(1), "E2", 17, 25),
    ]);
    let source = unit(&m.sims[0], &s, "MTNK");
    let victim = only(&m, &s, "E2");
    let prone = s.tag("Rank_Prone").unwrap();
    let mut facing = 0u16;
    let mut fired = Vec::new();
    let mut hits = Vec::new();
    let mut hp = m.sims[0].health(victim).unwrap().0;
    for _ in 0..115 {
        let sim = &m.sims[0];
        let actual = sim.aim_facing(source).unwrap();
        assert!((actual.wrapping_sub(facing) as i16).unsigned_abs() <= 5 << 8);
        facing = actual;
        for event in sim.presentation_events() {
            if matches!(event,PresentationEvent::WeaponFired{source: actor,..} if *actor == source)
            {
                assert!(facing.abs_diff(32768) <= 8 << 8);
                fired.push(m.frame);
            }
        }
        let next = sim.health(victim).unwrap().0;
        if hp != next {
            assert!(sim.has_tag(ScopeTarget::Entity(victim), prone));
            hits.push((m.frame, hp - next));
            hp = next;
        }
        m.step(&[]);
    }
    // West is a half turn. 24 updates of five units first enter the eight-unit
    // tolerance. The same target needs no extra turn on the next 60-tick cycle.
    assert_eq!(fired, [24, 84]);
    assert_eq!(hits.len(), 2, "{hits:?}");
    assert!(hits[0].1 > 0);
    assert_eq!(
        hits[0].1, hits[1].1,
        "cover should expire between these shots"
    );
    for (shot, (arrival, _)) in fired.into_iter().zip(hits) {
        assert!(shot < arrival);
    }
}

#[test]
fn paid_product_follows_the_captured_factory_on_all_three_paths() {
    let inputs = inputs();
    let s = inputs[0].symbols.clone();
    let mut m = Match {
        sims: inputs.map(new_match),
        frame: 0,
    };
    m.sims[0].set_presentation_enabled(true);
    let rival = HouseId(1);
    let money = s.counter("Economy_Credits").unwrap();
    let cast = |house, caster: engine_sim::EntityId, name: &str| Command::RequestAbility {
        house,
        caster: caster.into(),
        ability: s.ability(name).unwrap(),
    };
    m.step(&[
        Command::AddCounter {
            target: ScopeTarget::House(PLAYER),
            counter: money,
            delta: 10000,
        },
        spawn(&s, PLAYER, "AMCV", 11, 11),
    ]);
    m.step(&[cast(PLAYER, unit(&m.sims[0], &s, "AMCV"), "AMCV_Deploy")]);
    for (name, x, y) in [("GAPOWR", 15, 10), ("GAWEAP", 10, 5)] {
        m.step(&[spawn(&s, PLAYER, name, x, y)]);
        let id = unit(&m.sims[0], &s, name);
        m.step(&[cast(PLAYER, id, "Ability_PlaceBuilding")]);
        m.place(id);
        assert_eq!(m.sims[0].is_blueprint_pending(id), Some(false));
    }
    let factory = unit(&m.sims[0], &s, "GAWEAP");
    let balances = |m: &Match| {
        [PLAYER, rival].map(|h| m.sims[0].counter(ScopeTarget::House(h), money).unwrap())
    };
    let [before, other] = balances(&m);
    m.step(&[cast(PLAYER, factory, "MTNK_Train")]);
    let finish = m.sims[0].production_queue(factory)[0].due_frame.unwrap();
    while m.sims[0].frame() < finish {
        m.step(&[]);
    }
    let product = s.template("MTNK");
    assert_eq!(m.sims[0].releasing_product(factory), None);
    m.step(&[spawn(&s, rival, "SENGINEER", 9, 6)]);
    let engineer = only(&m, &s, "SENGINEER");
    m.step(&[cast(rival, engineer, "Engineer_Capture")]);
    m.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: rival,
        caster: engineer.into(),
        cast: m.sims[0].cast_sessions(engineer)[0].id,
        target: AbilityTarget::Entity(factory),
    }]);
    assert!(m.sims[0].is_alive(engineer));
    while m.sims[0].is_alive(engineer) && m.sims[0].frame() < finish + 39 {
        assert_eq!(m.sims[0].releasing_product(factory), product);
        m.step(&[]);
    }
    assert!(!m.sims[0].is_alive(engineer));
    assert!(m.sims[0].frame() < finish + 39);
    assert_eq!(m.sims[0].owner(factory), Some(rival));
    let id = only(&m, &s, "MTNK");
    assert_eq!(m.sims[0].exit_product(factory), Some(id));
    assert_eq!(m.sims[0].owner(id), Some(rival));
    while m.sims[0].frame() < finish + 82 {
        assert_eq!(balances(&m), [before - 700, other]);
        assert_eq!(m.sims[0].releasing_product(factory), product);
        assert_eq!(only(&m, &s, "MTNK"), id);
        m.step(&[]);
    }
    assert!(!m.sims[0].exit_tethered(id));
    assert_eq!(m.sims[0].owner(id), Some(rival));
    assert_eq!(balances(&m), [before - 700, other]);
    assert!(m.sims[0].production_queue(factory).is_empty());
}
