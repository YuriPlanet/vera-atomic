// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn test_site(n: usize, powered: bool, x: i32) -> (Sim, Symbols, EntityId, EntityId) {
    let (mut sim, s) = economy(10, 20000, &[]);
    sim.step(&[spawn(&s, PLAYER, "SMCV", 11, 11)]).unwrap();
    let mcv = unit(&sim, &s, "SMCV");
    request(&mut sim, &s, mcv, "SMCV_Deploy");
    let yard = unit(&sim, &s, "NACNST");
    if powered {
        build(&mut sim, &s, yard, "NAPOWR", 15, 10);
    }
    let tower = build(&mut sim, &s, yard, "TESLA", 10, 15);
    let mut orders = vec![spawn(&s, HouseId(1), "HTNK", x, 15)];
    for (x, y) in [(9, 15), (9, 16), (10, 16)].into_iter().take(n) {
        orders.push(spawn(&s, PLAYER, "SHK", x, y));
    }
    sim.set_presentation_enabled(true);
    sim.step(&orders).unwrap();
    let victim = sim
        .entities()
        .find(|&id| sim.owner(id) == Some(HouseId(1)))
        .unwrap();
    (sim, s, tower, victim)
}

#[test]
fn tower_network_validates_supply_range_and_cancels_when_a_source_leaves() {
    for (powered, n, d, damage) in [
        (true, 0, 7, 200),
        (true, 0, 8, 0),
        (true, 1, 8, 300),
        (false, 0, 7, 0),
        (false, 1, 7, 0),
        (false, 2, 7, 200),
        (false, 2, 8, 0),
        (false, 3, 8, 300),
    ] {
        let (mut sim, s, tower, victim) = test_site(n, powered, 10 + d);
        let hit = |sim: &Sim| 400 - sim.health(victim).map_or(0, |t| t.0);
        assert_eq!(sim.contributors(tower), Some(n as u32));
        let enhanced = engine_schema::ConditionId(
            s.iter()
                .find(|v| {
                    v.kind == engine_schema::RuleKind::Condition && v.name == "Defense_CoilEnhanced"
                })
                .unwrap()
                .id,
        );
        let before = sim.state_hash();
        let mut work = engine_sim::MAX_UI_BUTTON_CONDITION_WORK;
        let actual = sim
            .observe_entity_condition(PLAYER, tower, enhanced, &mut work)
            .unwrap();
        assert_eq!(actual, damage == 300);
        assert!(work < engine_sim::MAX_UI_BUTTON_CONDITION_WORK);
        assert!(
            sim.observe_entity_condition(HouseId(1), tower, enhanced, &mut work)
                .is_err()
        );
        assert!(
            sim.observe_entity_condition(PLAYER, tower, enhanced, &mut 0)
                .is_err()
        );
        assert_eq!(before, sim.state_hash());
        tick(&mut sim, 27);
        assert_eq!(hit(&sim), 0);
        tick(&mut sim, 1);
        assert_eq!(
            hit(&sim),
            damage,
            "power={powered}, n={n}, d={d}, {:?} {:?}",
            sim.weapon_diagnostics(),
            sim.presentation_events()
        );
        if n > 0 {
            assert_eq!(find(&sim, &s, "SHK").len(), n);
        }
    }
    let (mut sim, s, tower, victim) = test_site(2, false, 17);
    tick(&mut sim, 14);
    let ability = s.ability("Ability_TeslaDefenseFire").unwrap();
    assert!(sim.charge_elapsed(tower, ability).is_some());
    let source = unit(&sim, &s, "SHK");
    sim.step(&[Command::Despawn { entity: source }]).unwrap();
    assert_eq!(sim.contributors(tower), Some(1));
    assert_eq!(sim.charge_elapsed(tower, ability), None);
    tick(&mut sim, 30);
    assert_eq!(sim.health(victim).unwrap().0, 400);
}

#[test]
fn tower_network_supports_one_attack_and_releases_the_second_actor() {
    let (mut sim, s) = economy(10, 20000, &[]);
    sim.step(&[spawn(&s, PLAYER, "AMCV", 11, 11)]).unwrap();
    let mcv = unit(&sim, &s, "AMCV");
    request(&mut sim, &s, mcv, "AMCV_Deploy");
    let yard = unit(&sim, &s, "GACNST");
    build(&mut sim, &s, yard, "GAPOWR", 15, 10);
    let a = build(&mut sim, &s, yard, "ATESLA", 10, 15);
    let b = build(&mut sim, &s, yard, "ATESLA", 10, 16);
    sim.set_presentation_enabled(true);
    sim.step(&[spawn(&s, HouseId(1), "HTNK", 17, 15)]).unwrap();
    let victim = sim
        .entities()
        .find(|&id| sim.owner(id) == Some(HouseId(1)))
        .unwrap();
    assert_eq!(sim.contributors(a), Some(1));
    let ability = s.ability("PrismShot").unwrap();
    tick(&mut sim, 27);
    assert_eq!(sim.charge_elapsed(b, ability), Some(27));
    assert_eq!(sim.health(victim).unwrap().0, 400);
    tick(&mut sim, 1);
    assert_eq!(
        sim.health(victim).map(|v| v.0),
        Some(100),
        "{:?}",
        sim.presentation_events()
    );
    assert_eq!(sim.contributors(a), Some(0));
    assert_eq!(sim.presentation_events().iter().filter(|event| matches!(event,engine_sim::PresentationEvent::Assisted{source,receiver,..} if *source==b && *receiver==a)).count(),1);
    tick(&mut sim, 44);
    assert_eq!(sim.charge_elapsed(b, ability), None);
}

#[test]
fn standing_links_use_adjacent_cells_including_guard_posts_but_not_distant_subslots() {
    let (mut sim, s, tower, _) = test_site(0, true, 21);
    // Three subslots span different distances from the receiver. A square of
    // eight neighbors includes all three in a diagonal cell, none two cells away.
    let spawn_group = |x, y| [(); 3].map(|_| spawn(&s, PLAYER, "SHK", x, y));
    sim.step(&spawn_group(12, 15)).unwrap();
    assert_eq!(find(&sim, &s, "SHK").len(), 3);
    assert_eq!(sim.contributors(tower), Some(0), "non-adjacent subslot");
    sim.step(&spawn_group(9, 14)).unwrap();
    let near: Vec<_> = find(&sim, &s, "SHK")
        .into_iter()
        .filter(|&id| sim.position(id).unwrap().cell_floor().x == 9)
        .collect();
    assert_eq!(near.len(), 3);
    assert_eq!(sim.contributors(tower), Some(3));
    sim.step(&[Command::Guard {
        retaliate: true,
        house: PLAYER,
        entities: near.clone(),
        target: None,
    }])
    .unwrap();
    assert_eq!(
        sim.contributors(tower),
        Some(3),
        "a stationary guard can serve"
    );
    assert!(
        !sim.presentation_idle(near[0]),
        "a contributor is not idle for broadcast actions"
    );
    sim.step(&[Command::Move {
        house: PLAYER,
        entities: near,
        target: CellCoord { x: 3, y: 12 },
        append: false,
    }])
    .unwrap();
    assert_eq!(
        sim.contributors(tower),
        Some(0),
        "moving away releases the link"
    );
}
