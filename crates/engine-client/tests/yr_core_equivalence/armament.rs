// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Source coordinates, progression and fire intervals use the live skirmish pack.
use super::*;
use engine_sim::PresentationEvent;

fn scenario() -> (Match, Symbols) {
    let paths = inputs();
    let s = paths[0].symbols.clone();
    let mut m = Match {
        sims: paths.map(new_match),
        frame: 0,
    };
    m.sims[0].set_presentation_enabled(true);
    (m, s)
}

fn train(s: &Symbols, id: EntityId, delta: i64) -> Command {
    Command::AddCounter {
        target: ScopeTarget::Entity(id),
        counter: s.counter("Rank_Experience").unwrap(),
        delta,
    }
}

fn experience(sim: &Sim, s: &Symbols, id: EntityId) -> i64 {
    sim.counter(
        ScopeTarget::Entity(id),
        s.counter("Rank_Experience").unwrap(),
    )
    .unwrap()
}

#[test]
fn rank_change_keeps_the_firing_deadline_and_replaces_the_whole_burst() {
    let (mut m, s) = scenario();
    m.step(&[
        spawn(&s, PLAYER, "HTNK", 10, 10),
        spawn(&s, HouseId(1), "SMCV", 14, 10),
    ]);
    let id = unit(&m.sims[0], &s, "HTNK");
    let weapon = s.ability("120mm").unwrap();
    let mut fired = Vec::new();
    let mut due = None;
    for _ in 0..105 {
        let sim = &m.sims[0];
        let mut order = None;
        for event in sim.presentation_events() {
            if let &PresentationEvent::ProjectileLaunched {
                source,
                template,
                source_pose,
                pose,
                ..
            } = event
                && source == id
            {
                let round = if fired.is_empty() {
                    "120mm_Projectile"
                } else {
                    "120mmE_Projectile"
                };
                assert_eq!(s.template(round), Some(template));
                let d = |a: SimFixed, b: SimFixed| (a.to_bits() - b.to_bits()) >> 24;
                assert_eq!(
                    [
                        d(pose.position.x, source_pose.position.x),
                        d(pose.position.y, source_pose.position.y),
                        d(pose.z, source_pose.z)
                    ],
                    [170, 0, 100]
                );
                if fired.is_empty() {
                    due = sim.ability_cooldown_until(id, weapon);
                    order = Some(train(&s, id, 5400));
                }
                fired.push(sim.frame());
            }
        }
        if fired.len() == 3 {
            break;
        }
        m.step(order.as_slice());
    }
    assert_eq!(fired.len(), 3, "{fired:?}");
    assert_eq!(due, Some(fired[1]));
    assert_eq!(fired[2] - fired[1], 4);
    assert_eq!(experience(&m.sims[0], &s, id), 5400);
}

#[test]
fn weighted_credit_uses_the_defeated_units_rank_once_in_all_three_inputs() {
    for scale in 1..=3 {
        let (mut m, s) = scenario();
        m.step(&[spawn(&s, HouseId(1), "E2", 12, 10)]);
        let id = m.sims[0]
            .entities()
            .find(|&id| m.sims[0].template(id) == s.template("E2"))
            .unwrap();
        if scale > 1 {
            m.step(&[train(&s, id, 300 * (scale - 1))]);
        }
        m.step(&[spawn(&s, PLAYER, "SNIPE", 5, 10)]);
        let actor = unit(&m.sims[0], &s, "SNIPE");
        // Ranked victims survive the first round thanks to their armor training.
        for _ in 0..360 {
            if !m.sims[0].is_alive(id) {
                break;
            }
            m.step(&[]);
        }
        assert!(
            !m.sims[0].is_alive(id),
            "rank factor {scale} HP {:?}",
            m.sims[0].health(id)
        );
        m.step(&[]);
        assert_eq!(experience(&m.sims[0], &s, actor), 100 * scale);
    }
}

#[test]
fn fixed_mount_stays_on_the_map_axes_as_the_turret_swings() {
    for (x, y) in [(18, 15), (10, 23)] {
        let (mut m, s) = scenario();
        let cast = |id: EntityId, name: &str| Command::RequestAbility {
            house: PLAYER,
            caster: id.into(),
            ability: s.ability(name).unwrap(),
        };
        m.step(&[spawn(&s, PLAYER, "AMCV", 11, 11)]);
        m.step(&[cast(unit(&m.sims[0], &s, "AMCV"), "AMCV_Deploy")]);
        for (name, x, y) in [("GAPOWR", 15, 10), ("GTGCAN", 10, 15)] {
            m.step(&[spawn(&s, PLAYER, name, x, y)]);
            let id = unit(&m.sims[0], &s, name);
            m.step(&[cast(id, "Ability_PlaceBuilding")]);
            m.place(id);
            assert_eq!(m.sims[0].is_blueprint_pending(id), Some(false));
        }
        let gun = unit(&m.sims[0], &s, "GTGCAN");
        let base = m.sims[0].position(gun).unwrap();
        m.step(&[spawn(&s, HouseId(1), "SMCV", x, y)]);
        let mut seen = false;
        for _ in 0..180 {
            let shot = m.sims[0]
                .presentation_events()
                .iter()
                .find_map(|e| match *e {
                    PresentationEvent::ProjectileLaunched {
                        source,
                        source_pose,
                        pose,
                        ..
                    } if source == gun => Some((source_pose, pose)),
                    _ => None,
                });
            if let Some((p, round)) = shot {
                // Inverse projection of the turret's (3,28) pixel attachment at the foundation corner.
                let unit = 1_i64 << 32;
                assert_eq!(
                    p.position.x.to_bits() - base.x.to_bits(),
                    59 * unit / 60 - unit / 2
                );
                assert_eq!(
                    p.position.y.to_bits() - base.y.to_bits(),
                    53 * unit / 60 - unit / 2
                );
                assert_eq!(round.z.to_bits() - p.z.to_bits(), 270 << 24);
                let dx = round.position.x.to_bits() - p.position.x.to_bits();
                let dy = round.position.y.to_bits() - p.position.y.to_bits();
                let (a, b) = if x > 10 { (dx, dy) } else { (dy, dx) };
                assert!(
                    (a - (390 << 24)).abs() < (4 << 24) && b.abs() < (50 << 24),
                    "{dx} {dy}"
                );
                seen = true;
                break;
            }
            m.step(&[]);
        }
        assert!(seen, "no shot at {x},{y}: {:?}", m.sims[0].diagnostics());
    }
}
