// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn skirmish_pack_radiation_beam_uses_one_rank_profile_and_filters_forced_targets() {
    let (c, _) = compile_skirmish_pack();
    let s = &c.symbols;
    for (xp, range, loss) in [(0, 6, 125), (0, 7, 0), (3600, 8, 270), (3600, 9, 0)] {
        let mut sim = flat_skirmish_sim(&c, 2);
        let deso = spawn_template(&mut sim, s, "DESO", PLAYER, 5, 5);
        if xp > 0 {
            sim.step(&[Command::AddCounter {
                target: ScopeTarget::Entity(deso),
                counter: s.counter("Rank_Experience").unwrap(),
                delta: xp,
            }])
            .unwrap();
        }
        // Give the team vision beyond the shooter’s own sight of six.
        spawn_template(&mut sim, s, "AMCV", PLAYER, 10, 8);
        let victim = s.template("BRUTE").unwrap();
        sim.step(&[Command::Spawn {
            template: victim,
            house: HouseId(1),
            position: cell_pos(5 + range, 5),
        }])
        .unwrap();
        for _ in 0..8 {
            sim.step(&[]).unwrap();
        }
        let (now, max) = sim
            .entities()
            .find(|&id| sim.template(id) == Some(victim))
            .and_then(|id| sim.health(id))
            .unwrap_or((0, 200));
        assert_eq!(max - now, loss.min(200), "xp={xp}, distance={range}");
    }
    for name in ["DESO", "CMIN", "HARV", "ROBO", "SMIN"] {
        let mut sim = flat_skirmish_sim(&c, 2);
        let deso = spawn_template(&mut sim, s, "DESO", PLAYER, 5, 5);
        let target = spawn_template(&mut sim, s, name, PLAYER, 8, 5);
        let hp = sim.health(target);
        for aim in [
            AbilityTarget::Entity(target),
            AbilityTarget::Cell(CellCoord { x: 8, y: 5 }),
        ] {
            sim.step(&[Command::ForceAttack {
                house: PLAYER,
                entities: vec![deso],
                target: aim,
            }])
            .unwrap();
            for _ in 0..70 {
                sim.step(&[]).unwrap();
            }
            assert_eq!(sim.health(target), hp, "{name}");
        }
    }
}
