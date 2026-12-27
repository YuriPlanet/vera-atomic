// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Settle the same operation in clear-text, mounted preset and stripped runtime packs.
use super::*;
use engine_sim::{ChargePhase, PresentationEvent};

const FOE: HouseId = HouseId(1);
fn actor(name: &str) -> (Match, Symbols, EntityId) {
    let paths = inputs();
    let s = paths[0].symbols.clone();
    let mut m = Match {
        sims: paths.map(new_match),
        frame: 0,
    };
    m.sims[0].set_presentation_enabled(true);
    m.step(&[spawn(&s, PLAYER, name, 10, 10)]);
    let id = unit(&m.sims[0], &s, name);
    (m, s, id)
}

#[test]
fn strike_burst_reports_the_operation_index_and_restarts_on_each_salvo() {
    let (mut m, s, vehicle) = actor("YTNK");
    m.step(&[spawn(&s, FOE, "SMCV", 13, 10)]);
    let mut observed = Vec::new();
    for _ in 0..120 {
        for cue in m.sims[0].presentation_events() {
            if let PresentationEvent::WeaponFired {
                source,
                burst_index,
                ..
            } = cue
                && *source == vehicle
            {
                observed.push(*burst_index);
            }
        }
        if observed.len() == 4 {
            break;
        }
        m.step(&[]);
    }
    assert_eq!(observed, [0, 1, 0, 1]);
}

fn start(m: &mut Match, s: &Symbols, attacker: EntityId, victim: &str) -> EntityId {
    m.step(&[spawn(s, FOE, victim, 11, 10)]);
    let id = m.sims[0]
        .entities()
        .find(|&u| m.sims[0].owner(u) == Some(FOE))
        .unwrap();
    let started = |m: &Match| {
        m.sims[0].presentation_events().iter().any(|cue| matches!(cue,
        PresentationEvent::Charge {source, ..}|PresentationEvent::WeaponFired { source, .. } if *source == attacker))
    };
    if !started(m) {
        m.step(&[Command::Attack {
            house: PLAYER,
            entities: vec![attacker],
            target: id,
        }]);
        // An infantry sub-cell may start just beyond a contact weapon's reach.
        for _ in 0..45 {
            if started(m) {
                break;
            }
            m.step(&[]);
        }
    }
    assert!(
        started(m),
        "actor {:?} never reached {:?}, victim {victim}",
        m.sims[0].position(attacker),
        m.sims[0].position(id)
    );
    id
}

fn fired(m: &Match, actor: EntityId, weapon: engine_schema::AbilityId) -> usize {
    m.sims[0].presentation_events().iter().filter(|cue| matches!(cue,
        PresentationEvent::WeaponFired {source, ability, ..} if *source == actor && *ability == weapon)).count()
}

#[test]
fn strike_primary_and_secondary_do_not_land_before_their_stage() {
    for (victim, weapon, stage) in [("E2", "BRUTEPrimary", 6), ("HTNK", "BRUTESecondary", 7)] {
        let (mut m, s, brute) = actor("BRUTE");
        let gun = s.ability(weapon).unwrap();
        let target = start(&mut m, &s, brute, victim);
        let before = m.sims[0].health(target).unwrap().0;
        assert!(m.sims[0].presentation_events().iter().any(|cue| matches!(cue,
            PresentationEvent::Charge {source, ability, phase: ChargePhase::Started, ..} if *source == brute && *ability == gun)),
            "{weapon} must start with a wind-up, got {:?}", m.sims[0].presentation_events());
        for age in 0..stage {
            assert_eq!(m.sims[0].charge_elapsed(brute, gun), Some(age), "{weapon}");
            assert_eq!(m.sims[0].health(target).unwrap().0, before);
            assert_eq!(m.sims[0].ability_cooldown_until(brute, gun), None);
            assert_eq!(fired(&m, brute, gun), 0);
            m.step(&[]);
        }
        assert_eq!(fired(&m, brute, gun), 1);
        assert!(m.sims[0].health(target).is_none_or(|hp| hp.0 < before));
        let cooldown = m.sims[0].ability_cooldown_until(brute, gun).unwrap();
        assert_eq!(cooldown, m.sims[0].frame() + 60);
        if victim == "E2" {
            assert_eq!(m.sims[0].health(target).unwrap().0, 25);
            while m.sims[0].is_alive(target) && m.sims[0].frame() < cooldown + stage + 32 {
                m.step(&[]);
                if m.sims[0].frame() < cooldown + stage {
                    assert_eq!(fired(&m, brute, gun), 0);
                }
            }
            assert!(!m.sims[0].is_alive(target));
            assert_eq!(fired(&m, brute, gun), 1);
            let battering = engine_schema::WarheadId(
                s.iter()
                    .find(|entry| entry.kind == RuleKind::Warhead && entry.name == "Battering")
                    .unwrap()
                    .id,
            );
            assert_eq!(m.sims[0].presentation_events().iter().filter(|cue| matches!(cue,
                PresentationEvent::EntityDestroyed { entity, warhead: Some(id), .. } if *entity == target && *id == battering)).count(), 1);
        }
        m.step(&[]);
        assert_eq!(fired(&m, brute, gun), 0);
    }
}

#[test]
fn strike_loss_of_target_and_stop_cancel_windup() {
    for case in 0..3 {
        let (mut m, s, brute) = actor("BRUTE");
        let target = start(&mut m, &s, brute, "HTNK");
        let gun = s.ability("BRUTESecondary").unwrap();
        assert!(m.sims[0].charge_elapsed(brute, gun).is_some());
        let command = match case {
            0 => Command::Stop {
                house: PLAYER,
                entities: vec![brute],
            },
            1 => Command::Despawn { entity: target },
            _ => Command::Move {
                house: FOE,
                entities: vec![target],
                target: CellCoord { x: 19, y: 10 },
                append: false,
            },
        };
        m.step(&[command]);
        for age in 1..=7 {
            assert_eq!(fired(&m, brute, gun), 0, "case={case} age={age}");
            assert_eq!(m.sims[0].ability_cooldown_until(brute, gun), None);
            m.step(&[]);
        }
    }
}

#[test]
fn strike_stage_depends_on_stance_and_rank_keeps_the_same_window() {
    for (name, weapon, stage) in [
        ("E2", "E2Primary", 6),
        ("GI", "GIPrimary", 2),
        ("GGI", "GGIPrimary", 2),
        ("GI_Deployed", "GIDeployedPrimary", 2),
        ("SNIPE", "SNIPEPrimary", 5),
        ("VIRUS", "VIRUSPrimary", 5),
    ] {
        for (prone, elite) in [(false, false), (false, true), (true, false)] {
            if prone && name.ends_with("_Deployed") {
                continue;
            }
            let (mut m, s, id) = actor(name);
            if prone || elite {
                let (key, delta) = if prone {
                    ("Fear", 100)
                } else {
                    ("CombatXP", 10000)
                };
                m.step(&[Command::AddCounter {
                    target: ScopeTarget::Entity(id),
                    counter: s.counter(key).unwrap(),
                    delta,
                }]);
            }
            let gun = s
                .ability(&format!("{weapon}{}", if elite { "Elite" } else { "" }))
                .unwrap();
            start(&mut m, &s, id, "SMCV");
            for age in 0..if prone { 0 } else { stage } {
                assert_eq!(
                    m.sims[0].charge_elapsed(id, gun),
                    Some(age),
                    "{name} elite={elite} got {:?}",
                    m.sims[0].presentation_events()
                );
                assert_eq!(fired(&m, id, gun), 0);
                m.step(&[]);
            }
            assert_eq!(
                fired(&m, id, gun),
                1,
                "{name} prone={prone} elite={elite} got {:?}",
                m.sims[0].presentation_events()
            );
        }
    }
}
