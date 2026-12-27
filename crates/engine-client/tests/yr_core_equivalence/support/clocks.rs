// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::{RuleKind, UiBindingId};

#[test]
fn public_timer_follows_next_installed_source_and_hides_stale_receivers() {
    let mut baseline = None;
    for input in inputs() {
        let (mut sim, s) = match_with(input, 5, 10000, &[]);
        let binding = UiBindingId(
            s.iter()
                .find(|id| id.kind == RuleKind::UiBinding && id.name == "Nuke_Clock")
                .unwrap()
                .id,
        );
        let read = |sim: &Sim| {
            let hash = sim.state_hash();
            let rows = sim.public_timers(binding);
            assert_eq!(hash, sim.state_hash());
            assert!(
                rows.iter()
                    .enumerate()
                    .all(|(i, t)| i == PLAYER.0 as usize || t.is_none())
            );
            rows[PLAYER.0 as usize]
        };
        sim.step(&[spawn(&s, PLAYER, "SMCV", 11, 11)]).unwrap();
        let mcv = unit(&sim, &s, "SMCV");
        request(&mut sim, &s, mcv, "SMCV_Deploy");
        sim.step(&[
            spawn(&s, PLAYER, "NAMISL", 2, 2),
            spawn(&s, PLAYER, "NAMISL", 2, 3),
            Command::AddCounter {
                target: ScopeTarget::House(PLAYER),
                counter: s.counter("Power_Supply").unwrap(),
                delta: 400,
            },
        ])
        .unwrap();
        let silos = find(&sim, &s, "NAMISL");
        let (a, b) = (silos[0], silos[1]);
        assert_eq!(read(&sim), None, "pending blueprints");
        place(&mut sim, &s, a, 15, 10);
        tick(&mut sim, 120);
        place(&mut sim, &s, b, 15, 15);
        let (before, total, held) = read(&sim).unwrap();
        assert_eq!((total, held), (9000, false));
        assert!(before <= 8880);
        request(&mut sim, &s, a, "Structure_TogglePower");
        assert!(read(&sim).is_some_and(|(left, _, paused)| !paused && left > before));
        request(&mut sim, &s, a, "Structure_TogglePower");
        assert!(read(&sim).is_some_and(|(left, _, paused)| !paused && left <= before));
        request(&mut sim, &s, a, "Structure_Sell");
        assert!(read(&sim).is_some_and(|(left, _, paused)| !paused && left > before));
        request(&mut sim, &s, b, "Structure_TogglePower");
        let held = read(&sim).unwrap();
        assert!(held.2);
        tick(&mut sim, 40);
        assert_eq!(read(&sim), Some(held));
        sim.step(&[Command::Despawn { entity: b }]).unwrap();
        assert_eq!(read(&sim), None);
        sim.step(&[spawn(&s, PLAYER, "NAMISL", 2, 3)]).unwrap();
        assert_eq!(read(&sim), None, "reused slot");
        let c = unit(&sim, &s, "NAMISL");
        place(&mut sim, &s, c, 15, 10);
        assert!(read(&sim).is_some());
        sim.step(&[spawn(&s, PLAYER, "Terrain_NeutralMarker", 4, 4)])
            .unwrap();
        assert_eq!(
            read(&sim),
            None,
            "passive observers must not leave public clocks"
        );
        let hash = sim.state_hash();
        assert_eq!(*baseline.get_or_insert(hash), hash);
    }
}
