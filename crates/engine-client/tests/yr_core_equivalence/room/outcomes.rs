// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::HouseGroup;
use engine_sim::HouseOutcome::{Active, Defeated, Victorious};

const OTHER: HouseId = HouseId(1);
const THIRD: HouseId = HouseId(2);

fn ally(house: HouseId, alliance: u32) -> Command {
    Command::SetAlliance { house, alliance }
}

fn remove(sim: &Sim, s: &Symbols, house: HouseId, name: &str) -> Command {
    Command::Despawn {
        entity: sim
            .entities()
            .find(|&h| sim.owner(h) == Some(house) && sim.template(h) == s.template(name))
            .unwrap(),
    }
}

#[test]
fn short_game_counts_real_bases_but_not_pending_blueprints_and_uses_final_ownership() {
    for input in inputs() {
        for (long, no_bases) in [(false, false), (true, false), (false, true)] {
            let (mut sim, s) = match_roster(input.clone(), 0, 10000, &[], 2);
            sim.step(&[
                setting(&s, "Match_ShortGame", -i64::from(long)),
                setting(&s, "Crate_WithBases", -i64::from(no_bases)),
                spawn(&s, PLAYER, "GACNST", 10, 10),
                spawn(&s, PLAYER, "MTNK", 4, 4),
                spawn(&s, PLAYER, "GAPOWR", 3, 3),
                spawn(&s, OTHER, "SMCV", 40, 24),
            ])
            .unwrap();
            assert_eq!(
                sim.is_blueprint_pending(unit(&sim, &s, "GAPOWR")),
                Some(true)
            );
            // Repacking and re-deploying replace the provider at one frame barrier.
            let plan = unit(&sim, &s, "GAPOWR");
            let tank = unit(&sim, &s, "MTNK");
            let yard = unit(&sim, &s, "GACNST");
            request(&mut sim, &s, yard, "GACNST_Repack");
            let base = unit(&sim, &s, "AMCV");
            assert_eq!(sim.house_outcome(PLAYER), Some(Active));
            request(&mut sim, &s, base, "AMCV_Deploy");
            let yard = unit(&sim, &s, "GACNST");
            assert_eq!(sim.house_outcome(PLAYER), Some(Active));
            enter(&mut sim, &s, OTHER, yard, (9, 10));
            assert_eq!(sim.owner(yard), Some(OTHER));
            if long || no_bases {
                assert_eq!(sim.house_outcome(PLAYER), Some(Active));
                sim.step(&[remove(&sim, &s, PLAYER, "MTNK")]).unwrap();
            }
            assert_eq!(sim.house_outcome(PLAYER), Some(Defeated));
            assert!(!sim.is_alive(tank));
            assert!(!sim.is_alive(plan));
            assert!(sim.is_alive(yard));
            assert!(sim.diagnostics().is_empty(), "{:?}", sim.diagnostics());
            tick(&mut sim, 1);
            assert_eq!(sim.house_outcome(OTHER), Some(Victorious));
        }
    }
}

#[test]
fn a_defeated_side_returns_held_map_sites_and_rearms_them_for_later_occupations() {
    let neutral = HouseId(3);
    let paths = inputs();
    let s = paths[0].symbols.clone();
    let sims = paths.map(|input| match_roster(input, 0, 10000, &[], 4).0);
    let mut m = Match { sims, frame: 0 };
    m.step(&[
        spawn(&s, PLAYER, "GACNST", 3, 3),
        spawn(&s, OTHER, "NACNST", 3, 27),
        spawn(&s, THIRD, "YACNST", 42, 27),
        spawn(&s, neutral, "Terrain_NeutralMarker", 1, 1),
        spawn(&s, neutral, "CAOILD", 12, 10),
        spawn(&s, neutral, "CAAIRP", 20, 10),
        spawn(&s, neutral, "CAPOWR", 26, 10),
        spawn(&s, neutral, "CASLAB", 32, 10),
        spawn(&s, neutral, "NAPSIS_OnMap", 42, 10),
    ]);
    let target = |name: &str| {
        m.sims[0]
            .entities()
            .find(|&id| m.sims[0].template(id) == s.template(name))
            .unwrap()
    };
    let [oil, airport, power, lab, radar] =
        ["CAOILD", "CAAIRP", "CAPOWR", "CASLAB", "NAPSIS_OnMap"].map(target);
    let rewards = [
        "Support_LabTNKD",
        "Support_LabTTNK",
        "Support_LabGTGCAN",
        "Support_LabTERROR",
        "Support_LabYURI",
        "Support_LabDTRUCK",
        "Support_LabSNIPE",
        "Support_LabDESO",
    ];
    let reward = rewards
        .iter()
        .map(|tag| s.tag(tag).unwrap())
        .find(|&tag| m.sims[0].has_tag(ScopeTarget::Entity(lab), tag))
        .unwrap();
    let power_gain = |sim: &Sim, h| {
        sim.counter(ScopeTarget::House(h), s.counter("Power_Supply").unwrap())
            .unwrap()
    };
    let grants =
        |sim: &Sim, h| sim.has_tag(ScopeTarget::House(h), s.tag("ParaDrop_Access").unwrap());
    for (house, yard) in [(PLAYER, "GACNST"), (OTHER, "NACNST")] {
        let sites = [
            (oil, 12),
            (airport, 20),
            (power, 26),
            (lab, 32),
            (radar, 42),
        ];
        for (id, x) in sites {
            for sim in &mut m.sims {
                enter(sim, &s, house, id, (x - 1, 10));
                assert_eq!(sim.owner(id), Some(house));
            }
            m.check();
        }
        assert_eq!(power_gain(&m.sims[0], house), 200);
        assert!(grants(&m.sims[0], house));
        if house == PLAYER {
            for sim in &mut m.sims {
                enter(sim, &s, THIRD, oil, (11, 10));
            }
            m.check();
        }
        m.step(&[remove(&m.sims[0], &s, house, yard)]);
        let sim = &m.sims[0];
        assert_eq!(sim.house_outcome(house), Some(Defeated));
        for (id, _) in sites {
            let expected = if id == oil && house == PLAYER {
                THIRD
            } else {
                neutral
            };
            assert_eq!(
                sim.owner(id),
                Some(expected),
                "{id:?} {:?}",
                sim.diagnostics()
            );
        }
        assert_eq!(power_gain(sim, house), 0);
        assert_eq!(power_gain(sim, neutral), 200);
        assert!(!grants(sim, neutral));
        assert!(sim.has_tag(ScopeTarget::Entity(lab), reward));
        assert!(sim.diagnostics().is_empty(), "{:?}", sim.diagnostics());
        // Losses caused inside a tag-loss dispatch settle at the following barrier.
        m.step(&[]);
        assert!(!grants(&m.sims[0], house));
    }
    assert_eq!(m.sims[0].house_outcome(THIRD), Some(Victorious));
}

#[test]
fn simultaneous_losses_have_no_winner_and_a_joint_win_is_terminal() {
    let mut reference = None;
    for input in inputs() {
        let mut stream = vec![];
        for draw in [true, false] {
            let (mut sim, s) = match_roster(input.clone(), 0, 10000, &[], 4);
            sim.step(&[
                spawn(&s, PLAYER, "AMCV", 10, 10),
                spawn(&s, OTHER, "SMCV", 20, 20),
                spawn(&s, THIRD, "PCV", 30, 30),
                spawn(&s, HouseId(3), "Terrain_NeutralMarker", 1, 1),
            ])
            .unwrap();
            stream.push(sim.state_hash());
            sim.step(&[ally(OTHER, 0)]).unwrap();
            assert_eq!(sim.active_count(HouseGroup::House), 3);
            assert_eq!(sim.active_count(HouseGroup::Alliance), 2);
            assert_eq!(sim.active_count(HouseGroup::Side), 2);
            // No merging the last opponents or joining an excluded faction.
            assert!(!sim.can_change_alliance(THIRD, 0));
            assert!(!sim.can_change_alliance(OTHER, 3));
            sim.step(&[ally(THIRD, 0)]).unwrap();
            assert_eq!(sim.houses_are_allied(THIRD, OTHER), Some(false));
            let mut commands = vec![remove(&sim, &s, THIRD, "PCV")];
            if draw {
                commands.extend([
                    remove(&sim, &s, PLAYER, "AMCV"),
                    remove(&sim, &s, OTHER, "SMCV"),
                ]);
            }
            sim.step(&commands).unwrap();
            stream.push(sim.state_hash());
            assert_eq!(sim.house_outcome(THIRD), Some(Defeated));
            tick(&mut sim, 1);
            stream.push(sim.state_hash());
            for h in [PLAYER, OTHER] {
                assert_eq!(
                    sim.house_outcome(h),
                    Some(if draw { Defeated } else { Victorious })
                );
                assert!(!sim.can_change_alliance(h, 11));
            }
            assert_eq!(sim.active_count(HouseGroup::House), 0);
            if !draw {
                sim.step(&[remove(&sim, &s, PLAYER, "AMCV")]).unwrap();
                assert_eq!(sim.house_outcome(PLAYER), Some(Victorious));
            }
        }
        if let Some(old) = reference.as_ref() {
            assert_eq!(old, &stream);
        }
        reference = Some(stream);
    }
}

#[test]
fn linked_yards_require_approval_and_lost_alliances_revoke_the_preview_and_commit() {
    for input in inputs() {
        let (mut sim, s) = match_roster(input, 0, 10000, &[], 3);
        sim.step(&[
            setting(&s, "Match_AlliedPlacement", -1),
            spawn(&s, OTHER, "NACNST", 10, 10),
            spawn(&s, PLAYER, "GAPOWR", 2, 2),
            spawn(&s, PLAYER, "AMCV", 34, 18),
            spawn(&s, THIRD, "PCV", 46, 18),
        ])
        .unwrap();
        let plan = unit(&sim, &s, "GAPOWR");
        let target = CellCoord { x: 15, y: 10 };
        let valid = |s: &Sim| s.preview_blueprint_at(PLAYER, plan, target).unwrap().valid;
        assert!(!valid(&sim));
        sim.step(&[ally(OTHER, 0)]).unwrap();
        assert_eq!(sim.houses_are_allied(PLAYER, OTHER), Some(true));
        assert!(!valid(&sim));
        sim.step(&[setting(&s, "Match_AlliedPlacement", 1)])
            .unwrap();
        assert!(valid(&sim));
        request(&mut sim, &s, plan, "Ability_PlaceBuilding");
        let cast = sim.cast_sessions(plan)[0].id;
        sim.step(&[
            ally(OTHER, 1),
            Command::SelectAbilityTarget {
                stage: 0,
                attempt: 0,
                house: PLAYER,
                caster: plan.into(),
                cast,
                target: AbilityTarget::Cell(target),
            },
        ])
        .unwrap();
        assert_eq!(sim.is_blueprint_pending(plan), Some(true));
        assert!(!valid(&sim));
        sim.step(&[ally(OTHER, 0)]).unwrap();
        assert!(valid(&sim));
        // Invalidating the placement must leave the same ability awaiting a fresh target.
        assert_eq!(sim.cast_sessions(plan).len(), 1);
        let pending = &sim.cast_sessions(plan)[0];
        assert_eq!(pending.id, cast);
        assert_eq!(pending.attempt, 1);
        sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: pending.attempt,
            house: PLAYER,
            caster: plan.into(),
            cast,
            target: AbilityTarget::Cell(target),
        }])
        .unwrap();
        assert_eq!(sim.is_blueprint_pending(plan), Some(false));
        // An allied ordinary power plant can no more extend construction
        // than an unplaced one, even when BuildOffAlly is on.
        sim.step(&[spawn(&s, OTHER, "NAPOWR", 22, 20)]).unwrap();
        let n = sim
            .entities()
            .find(|&h| sim.template(h) == s.template("NAPOWR"))
            .unwrap();
        assert!(
            !sim.preview_blueprint_at(OTHER, n, CellCoord { x: 19, y: 10 })
                .unwrap()
                .valid
        );
    }
}

#[test]
fn a_placed_plant_keeps_the_house_active_until_its_last_real_site_disappears() {
    for input in inputs() {
        let (mut sim, s) = match_roster(input, 0, 10000, &[], 2);
        sim.step(&[
            spawn(&s, PLAYER, "GACNST", 10, 10),
            spawn(&s, PLAYER, "GAPOWR", 2, 2),
            spawn(&s, OTHER, "NACNST", 34, 20),
            spawn(&s, OTHER, "HTNK", 28, 20),
        ])
        .unwrap();
        let plant = unit(&sim, &s, "GAPOWR");
        place(&mut sim, &s, plant, 15, 10);
        let mut orders = vec![remove(&sim, &s, PLAYER, "GACNST")];
        for y in 30..42 {
            for x in 1..26 {
                orders.push(spawn(&s, PLAYER, "MTNK", x, y));
            }
        }
        sim.step(&orders).unwrap();
        assert_eq!(find(&sim, &s, "MTNK").len(), 300);
        assert_eq!(sim.house_outcome(PLAYER), Some(Active));
        sim.step(&[Command::Despawn { entity: plant }]).unwrap();
        assert_eq!(sim.house_outcome(PLAYER), Some(Defeated));
        assert!(find(&sim, &s, "MTNK").is_empty());
        assert!(
            sim.entities()
                .any(|id| sim.owner(id) == Some(OTHER) && sim.template(id) == s.template("HTNK"))
        );
        assert!(sim.diagnostics().is_empty(), "{:?}", sim.diagnostics());
        tick(&mut sim, 1);
        assert_eq!(sim.house_outcome(OTHER), Some(Victorious));
    }
}
