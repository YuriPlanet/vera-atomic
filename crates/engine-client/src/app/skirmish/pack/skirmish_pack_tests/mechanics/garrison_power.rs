// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn board(s: &engine_schema::Symbols, sim: &mut engine_sim::Sim, unit: EntityId, host: EntityId) {
    let _ = sim.step(&[request(s, unit, "Ability_EmbarkCarrier")]);
    if let Some(cast) = sim.cast_sessions(unit).first().map(|v| v.id) {
        let _ = sim.step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: PLAYER,
            caster: unit.into(),
            cast,
            target: AbilityTarget::Entity(host),
        }]);
    }
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
}

#[test]
fn skirmish_pack_yapowr_occupants_scale_output_with_health_and_release_gaps() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = skirmish_with_side(&compiled, 2, 9);
    let house = ScopeTarget::House(PLAYER);
    let supply = s.counter("Power_Supply").unwrap();
    let output = s.counter("Power_Output").unwrap();
    spawn_template(&mut sim, s, "YACNST", PLAYER, 10, 10);
    let power = place_building(&mut sim, s, "YAPOWR", PLAYER, 15, 10);
    assert_eq!(sim.counter(house, supply), Some(150));
    assert_eq!(sim.counter(ScopeTarget::Entity(power), output), Some(150));
    let mut guests = Vec::new();
    for (n, (x, y)) in [(14, 10), (14, 11), (15, 12), (16, 12)]
        .into_iter()
        .enumerate()
    {
        let guest = spawn_template(&mut sim, s, "E1", PLAYER, x, y);
        board(s, &mut sim, guest, power);
        assert_eq!(sim.container_templates(power).count(), n + 1);
        assert_eq!(sim.counter(house, supply), Some(150 + 100 * (n as i64 + 1)));
        assert_eq!(
            sim.counter(ScopeTarget::Entity(power), output),
            Some(150 + 100 * (n as i64 + 1))
        );
        guests.push(guest);
    }
    let fifth = spawn_template(&mut sim, s, "E2", PLAYER, 17, 10);
    board(s, &mut sim, fifth, power);
    assert_eq!(sim.container_templates(power).count(), 5);
    assert_eq!(sim.counter(house, supply), Some(650));
    let sixth = spawn_template(&mut sim, s, "INIT", PLAYER, 18, 10);
    board(s, &mut sim, sixth, power);
    assert_eq!(sim.container_templates(power).count(), 5);
    assert_eq!(sim.counter(house, supply), Some(650));

    // Losing occupants returns every share in the same frame they leave.
    sim.step(&[request(s, power, "Ability_ExitCarrier")])
        .unwrap();
    for _ in 0..4 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.container_templates(power).count(), 0);
    assert_eq!(sim.counter(house, supply), Some(150));
    assert_eq!(sim.counter(ScopeTarget::Entity(power), output), Some(150));
    for guest in guests {
        assert!(sim.spatial_pose(guest).is_some());
        sim.step(&[Command::Despawn { entity: guest }]).unwrap();
    }
    for (x, y) in [(14, 10), (14, 11), (15, 12), (16, 12), (17, 10)] {
        let guest = spawn_template(&mut sim, s, "E1", PLAYER, x, y);
        board(s, &mut sim, guest, power);
    }
    assert_eq!(sim.container_templates(power).count(), 5);
    assert_eq!(sim.counter(house, supply), Some(650));

    let attacker = spawn_template(&mut sim, s, "HTNK", HouseId(1), 22, 10);
    for _ in 0..1500 {
        sim.step(&[Command::Attack {
            house: HouseId(1),
            entities: vec![attacker],
            target: power,
        }])
        .unwrap();
        if sim.health(power).is_some_and(|(hp, _)| hp <= 350) {
            break;
        }
    }
    sim.step(&[Command::Despawn { entity: attacker }]).unwrap();
    for _ in 0..40 {
        sim.step(&[]).unwrap();
    }
    let (hurt, max) = sim.health(power).unwrap();
    assert!(hurt <= 350, "{hurt}/{max}");
    let expected = |hp: i64| (150 + 500) * hp / max;
    assert_eq!(sim.counter(house, supply), Some(expected(hurt)));
    assert_eq!(
        sim.counter(ScopeTarget::Entity(power), output),
        Some(expected(hurt))
    );
    sim.step(&[Command::AddCounter {
        target: house,
        counter: s.counter("Economy_Credits").unwrap(),
        delta: 10000,
    }])
    .unwrap();
    sim.step(&[request(s, power, "Structure_Repair")]).unwrap();
    let mut healed = hurt;
    for _ in 0..20 {
        sim.step(&[]).unwrap();
        healed = sim.health(power).unwrap().0;
        assert_eq!(sim.counter(house, supply), Some(expected(healed)));
        assert_eq!(
            sim.counter(ScopeTarget::Entity(power), output),
            Some(expected(healed))
        );
    }
    assert!(healed > hurt);
    sim.step(&[request(s, power, "Structure_Sell")]).unwrap();
    assert!(sim.health(power).is_none());
    assert_eq!(sim.counter(house, supply), Some(0));
}

#[test]
fn skirmish_pack_yapowr_capture_moves_total_output_once_and_death_clears_it() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = skirmish_with_side(&compiled, 3, 9);
    let enemy = HouseId(1);
    let neutral = HouseId(2);
    sim.step(&[Command::Spawn {
        template: s.template("Terrain_NeutralMarker").unwrap(),
        house: neutral,
        position: cell_pos(2, 2),
    }])
    .unwrap();
    spawn_template(&mut sim, s, "YACNST", PLAYER, 10, 10);
    let power = place_building(&mut sim, s, "YAPOWR", PLAYER, 15, 10);
    for (x, y) in [(14, 10), (14, 11)] {
        let guest = spawn_template(&mut sim, s, "E1", PLAYER, x, y);
        board(s, &mut sim, guest, power);
    }
    let supply = s.counter("Power_Supply").unwrap();
    assert_eq!(sim.counter(ScopeTarget::House(PLAYER), supply), Some(350));
    let engineer = spawn_template(&mut sim, s, "ENGINEER", enemy, 14, 12);
    sim.step(&[Command::RequestAbility {
        house: enemy,
        caster: engineer.into(),
        ability: s.ability("Engineer_Capture").unwrap(),
    }])
    .unwrap();
    let cast = sim.cast_sessions(engineer)[0].id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: enemy,
        caster: engineer.into(),
        cast,
        target: AbilityTarget::Entity(power),
    }])
    .unwrap();
    assert!(sim.is_alive(engineer));
    for _ in 0..64 {
        if !sim.is_alive(engineer) {
            break;
        }
        assert_eq!(sim.owner(power), Some(PLAYER));
        assert_eq!(sim.counter(ScopeTarget::House(PLAYER), supply), Some(350));
        sim.step(&[]).unwrap();
    }
    assert!(!sim.is_alive(engineer));
    assert_eq!(sim.owner(power), Some(enemy), "{:?}", sim.diagnostics());
    let output = sim
        .counter(
            ScopeTarget::Entity(power),
            s.counter("Power_Output").unwrap(),
        )
        .unwrap();
    assert!(output >= 350, "{output}");
    assert_eq!(sim.counter(ScopeTarget::House(PLAYER), supply), Some(0));
    assert_eq!(sim.counter(ScopeTarget::House(enemy), supply), Some(output));
    sim.step(&[Command::RequestAbility {
        house: enemy,
        caster: power.into(),
        ability: s.ability("Structure_Sell").unwrap(),
    }])
    .unwrap();
    assert!(sim.health(power).is_none());
    assert_eq!(sim.counter(ScopeTarget::House(enemy), supply), Some(0));
}
