// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn scenario() -> (Match, Symbols) {
    static RULES: LazyLock<[Compilation; 3]> = LazyLock::new(|| {
        overlays::compile_scenario(IniLayer {
            name: "testing/air-spread.ini",
            text: include_str!("../../scenarios/skirmish-pack/testing/air-spread.ini"),
        })
    });
    let game = Match {
        frame: 1,
        sims: RULES.clone().map(|p| naval::coast_input(5, p).0),
    };
    (game, RULES[0].symbols.clone())
}

fn burst(s: &Symbols, center: EntityId) -> Command {
    Command::AddCounter {
        target: ScopeTarget::Entity(center),
        counter: s.counter("Test_Burst").unwrap(),
        delta: 1,
    }
}

#[test]
fn half_cell_splash_falls_off_above_and_below_its_center() {
    let (mut game, s) = scenario();
    game.step(&[
        spawn(&s, PLAYER, "Test_BurstCenter", 5, 5),
        spawn(&s, PLAYER, "Test_Ascending", 5, 5),
    ]);
    let center = unit(&game.sims[0], &s, "Test_BurstCenter");
    let witness = unit(&game.sims[0], &s, "Test_Ascending");
    let mut samples = Vec::new();
    for _ in 0..7 {
        let sim = &game.sims[0];
        let source = sim.spatial_pose(center).unwrap();
        let target = sim.spatial_pose(witness).unwrap();
        assert_eq!(source.position, target.position);
        let dz = target.z.to_bits() - source.z.to_bits();
        assert_eq!(dz % (1 << 30), 0);
        let hp = sim.health(witness).unwrap().0;
        game.step(&[burst(&s, center)]);
        samples.push((dz >> 30, hp - game.sims[0].health(witness).unwrap().0));
    }
    assert_eq!(
        samples,
        [
            (-3, 0),
            (-2, 12),
            (-1, 18),
            (0, 25),
            (1, 18),
            (2, 12),
            (3, 0)
        ]
    );
}

#[test]
fn half_cell_splash_excludes_held_v3_and_hits_the_released_round() {
    let (mut game, s) = scenario();
    game.step(&[spawn(&s, PLAYER, "V3", 3, 12)]);
    let launcher = unit(&game.sims[0], &s, "V3");
    game.step(&[Command::ForceAttack {
        house: PLAYER,
        entities: vec![launcher],
        target: AbilityTarget::Cell(CellCoord { x: 15, y: 12 }),
    }]);
    let round = unit(&game.sims[0], &s, "V3Launcher_Projectile");
    assert!(game.sims[0].held_direction(round).is_some());
    game.step(&[burst(&s, round)]);
    assert_eq!(game.sims[0].health(round), Some((50, 50)));
    game.until(70);
    assert!(game.sims[0].held_direction(round).is_none());
    game.step(&[burst(&s, round)]);
    assert_eq!(game.sims[0].health(round), Some((25, 50)));
}
