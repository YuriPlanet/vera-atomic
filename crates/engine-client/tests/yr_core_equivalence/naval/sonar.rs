// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_sim::PresentationEvent;

fn bay() -> (Match, Symbols) {
    let packs = inputs();
    let symbols = packs[0].symbols.clone();
    let mut game = Match {
        sims: packs.map(|p| coast_input(0, p).0),
        frame: 0,
    };
    game.sims[1].set_presentation_enabled(true);
    (game, symbols)
}

fn promote(game: &mut Match, s: &Symbols, actor: EntityId) {
    game.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(actor),
        counter: s.counter("CombatXP").unwrap(),
        delta: 10_000,
    }]);
    assert!(game.sims[0].has_tag(ScopeTarget::Entity(actor), s.tag("Elite").unwrap()));
}

fn fired(game: &Match, s: &Symbols, actor: EntityId, name: &str) -> bool {
    game.sims[1].presentation_events().iter().any(|event| {
        matches!(event, PresentationEvent::WeaponFired { source, ability, .. }
            if *source == actor && Some(*ability) == s.ability(name))
    })
}

fn order_wave(game: &mut Match, s: &Symbols, actor: EntityId, target: EntityId, name: &str) {
    game.step(&[Command::ForceAttack {
        house: PLAYER,
        entities: vec![actor],
        target: AbilityTarget::Entity(target),
    }]);
    for _ in 0..140 {
        if fired(game, s, actor, name) {
            assert_eq!(
                game.sims[0].sustained_target(None, actor),
                Some((s.ability(name).unwrap(), target))
            );
            return;
        }
        game.step(&[]);
    }
    panic!("no live {name} channel: {:?}", game.sims[0].diagnostics());
}

#[test]
fn sonic_front_advances_once_per_tick_and_stops_at_the_aimed_hull() {
    // Force fire keeps every other actor passive. The two transports in the
    // strip have the same armor so the readings distinguish travel from falloff.
    for (weapon, damage) in [("SonicZap", 10), ("SonicZapE", 15)] {
        let (mut game, s) = bay();
        game.step(&[
            spawn(&s, PLAYER, "DLPH", 23, 12),
            spawn(&s, PLAYER, "DLPH", 24, 12),
            spawn(&s, PLAYER, "LCRF", 25, 12),
            spawn(&s, PLAYER, "LCRF", 28, 12),
            spawn(&s, PLAYER, "LCRF", 29, 12),
            spawn(&s, PLAYER, "LCRF", 26, 13),
        ]);
        let at = |x| {
            game.sims[0]
                .entities()
                .find(|&id| game.sims[0].position(id).unwrap().cell_floor().x == x)
                .unwrap()
        };
        let [shooter, pod, middle, target, beyond, side] = [23, 24, 25, 28, 29, 26].map(at);
        if weapon == "SonicZapE" {
            promote(&mut game, &s, shooter);
        }
        order_wave(&mut game, &s, shooter, target, weapon);
        let hp = |g: &Match, id| g.sims[0].health(id).unwrap().0;
        assert_eq!(hp(&game, middle), 300);
        assert_eq!(hp(&game, target), 300);
        let first = game.frame;
        // At distance five the head moves a quarter cell per step. The first
        // tick after the launch sees step two. The second cell starts at 1.5.
        game.until(first + 4);
        assert_eq!(hp(&game, middle), 300);
        game.step(&[]);
        assert_eq!(hp(&game, middle), 300 - damage);
        game.step(&[]);
        assert_eq!(hp(&game, middle), 300 - 2 * damage);
        assert_eq!(hp(&game, target), 300);
        game.until(first + 16);
        assert_eq!(hp(&game, target), 300);
        game.step(&[]);
        assert_eq!(hp(&game, target), 300 - damage);
        game.until(first + 30);
        assert_eq!(hp(&game, target), 300 - 5 * damage);
        assert_eq!(game.sims[0].sustained_target(None, shooter), None);
        assert_eq!(hp(&game, shooter), 200);
        assert_eq!(hp(&game, pod), 200);
        assert_eq!(hp(&game, beyond), 300);
        assert_eq!(hp(&game, side), 300);
    }
}

#[test]
fn sonic_reacquisition_resets_progress_and_lost_targets_cannot_hit_a_replacement() {
    let (mut game, s) = bay();
    game.step(&[
        spawn(&s, PLAYER, "DLPH", 22, 12),
        spawn(&s, PLAYER, "SAPC", 26, 12),
        spawn(&s, PLAYER, "LCRF", 24, 12),
    ]);
    let shooter = unit(&game.sims[0], &s, "DLPH");
    let target = unit(&game.sims[0], &s, "SAPC");
    let middle = unit(&game.sims[0], &s, "LCRF");
    order_wave(&mut game, &s, shooter, target, "SonicZap");
    let first = game.frame;
    game.until(first + 10);
    let before = game.sims[0].health(middle);
    assert!(before.unwrap().0 < 300);
    game.step(&[Command::Stop {
        house: PLAYER,
        entities: vec![shooter],
    }]);
    assert_eq!(game.sims[0].sustained_target(None, shooter), None);
    game.until(first + 40);
    assert_eq!(game.sims[0].health(middle), before);
    order_wave(&mut game, &s, shooter, target, "SonicZap");
    assert!(game.frame >= first + 120);
    game.step(&[]);
    assert_eq!(game.sims[0].health(middle), before);
    game.step(&[Command::Despawn { entity: target }]);
    game.step(&[spawn(&s, PLAYER, "SAPC", 26, 12)]);
    let replacement = unit(&game.sims[0], &s, "SAPC");
    assert_ne!(target, replacement);
    game.until(game.frame + 28);
    assert_eq!(game.sims[0].sustained_target(None, shooter), None);
    assert_eq!(game.sims[0].health(replacement), Some((300, 300)));
    assert_eq!(game.sims[0].health(middle), before);
}

#[test]
fn elite_medusa_outreaches_regular_fire_and_launches_a_pair() {
    let (mut game, s) = bay();
    game.step(&[
        spawn(&s, PLAYER, "AEGIS", 22, 12),
        spawn(&s, PLAYER, "LCRF", 32, 15),
        spawn(&s, HouseId(1), "ZEP", 35, 12),
    ]);
    let ship = unit(&game.sims[0], &s, "AEGIS");
    let target = game.sims[0]
        .entities()
        .find(|&id| game.sims[0].template(id) == s.template("ZEP"))
        .unwrap();
    for _ in 0..40 {
        assert!(!fired(&game, &s, ship, "AEGISPrimary"));
        game.step(&[]);
    }
    promote(&mut game, &s, ship);
    let mut launches = Vec::new();
    for _ in 0..80 {
        assert!(!fired(&game, &s, ship, "AEGISPrimary"));
        if fired(&game, &s, ship, "AEGISPrimaryElite") {
            launches.push(game.frame);
        }
        if launches.len() >= 2 && game.sims[0].health(target).unwrap().0 < 2000 {
            break;
        }
        game.step(&[]);
    }
    assert!(launches.len() >= 2, "{launches:?}");
    assert_eq!(launches[1] - launches[0], 4);
    assert!(game.sims[0].health(target).unwrap().0 < 2000);
}
