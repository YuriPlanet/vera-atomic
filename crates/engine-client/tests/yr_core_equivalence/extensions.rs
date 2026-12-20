// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
fn cast(sim: &mut Sim, s: &Symbols, who: EntityId, skill: &str, target: EntityId) {
    request(sim, s, who, skill);
    if let Some(cast) = sim.cast_sessions(who).first().map(|c| c.id) {
        let _ = sim.step(&[Command::SelectAbilityTarget {
            house: PLAYER,
            caster: who,
            cast,
            target: AbilityTarget::Entity(target),
        }]);
    }
}
#[test]
fn driver_changes_revoke_the_old_controller_and_allow_recovery() {
    for input in profile_inputs(&["drivers"]) {
        let (mut sim, s) = match_with_houses(input, 0, 0, &[], true);
        sim.step(&[
            spawn(&s, HouseId(2), "NeutralMarker", 1, 1),
            spawn(&s, HouseId(1), "HTNK", 10, 10),
            spawn(&s, PLAYER, "ENGINEER", 11, 10),
        ])
        .unwrap();
        let hull = sim
            .entities()
            .find(|&e| sim.template(e) == s.template("HTNK"))
            .unwrap();
        let driver = unit(&sim, &s, "ENGINEER");
        cast(&mut sim, &s, driver, "RemoveDriver", hull);
        tick(&mut sim, 3);
        let empty = s.tag("Uncrewed").unwrap();
        assert!(sim.has_tag(ScopeTarget::Entity(hull), empty));
        assert_eq!(sim.owner(hull), Some(HouseId(2)));
        let hp = sim.health(driver);
        tick(&mut sim, 100);
        assert_eq!(sim.health(driver), hp);
        cast(&mut sim, &s, driver, "TakeControls", hull);
        tick(&mut sim, 3);
        assert_eq!(sim.owner(hull), Some(PLAYER));
        assert!(!sim.is_alive(driver));
        assert!(!sim.has_tag(ScopeTarget::Entity(hull), empty));
        let _ = sim.step(&[Command::Move {
            house: HouseId(1),
            entities: vec![hull],
            target: CellCoord { x: 17, y: 10 },
            append: false,
        }]);
        tick(&mut sim, 20);
        assert_eq!(sim.position(hull).unwrap().cell_floor().x, 10);
    }
}

#[test]
fn tagged_transfer_requires_one_receiver_and_two_thieves_cannot_claim_one_hull() {
    for (n, tank) in [(0, "GTNK"), (2, "LTNK")] {
        let (mut sim, s) =
            match_with_houses(profile_inputs(&["drivers"])[0].clone(), 0, 0, &[], true);
        for i in 0..n {
            sim.step(&[spawn(&s, HouseId(i + 1), "NeutralMarker", 1, 1)])
                .unwrap();
        }
        sim.step(&[
            spawn(&s, HouseId(1), tank, 10, 10),
            spawn(&s, PLAYER, "ENGINEER", 11, 10),
            spawn(&s, PLAYER, "YENGINEER", 10, 11),
        ])
        .unwrap();
        let hull = sim
            .entities()
            .find(|&e| sim.template(e) == s.template(tank))
            .unwrap();
        let a = unit(&sim, &s, "ENGINEER");
        let b = unit(&sim, &s, "YENGINEER");
        cast(&mut sim, &s, a, "RemoveDriver", hull);
        tick(&mut sim, 2);
        assert_eq!(sim.owner(hull), Some(HouseId(1)));
        assert!(!sim.has_tag(ScopeTarget::Entity(hull), s.tag("Uncrewed").unwrap()));
        for id in [a, b] {
            request(&mut sim, &s, id, "TakeControls");
        }
        let orders = [a, b].map(|caster| Command::SelectAbilityTarget {
            house: PLAYER,
            caster,
            cast: sim.cast_sessions(caster)[0].id,
            target: AbilityTarget::Entity(hull),
        });
        let _ = sim.step(&orders);
        tick(&mut sim, 3);
        assert_eq!(sim.owner(hull), Some(PLAYER));
        assert_ne!(sim.is_alive(a), sim.is_alive(b));
    }
}
