// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn charge(sim: &engine_sim::Sim, s: &engine_schema::Symbols, entity: EntityId) -> i64 {
    sim.counter(
        ScopeTarget::Entity(entity),
        s.counter("Counter_GattlingCharge").unwrap(),
    )
    .unwrap()
}

fn collect_hits(
    sim: &mut engine_sim::Sim,
    target: EntityId,
    frames: usize,
) -> (Vec<(usize, i64)>, i64) {
    let mut last = sim.health(target).unwrap().0;
    let mut hits = Vec::new();
    for frame in 1..=frames {
        sim.step(&[]).unwrap();
        let hp = sim.health(target).unwrap().0;
        if hp < last {
            hits.push((frame, last - hp));
            last = hp;
        }
    }
    (hits, last)
}

#[test]
fn skirmish_pack_gattling_tank_aims_fires_stages_decays_and_caps() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = skirmish_with_side(&compiled, 2, 9);
    let tank = spawn_template(&mut sim, s, "YTNK", PLAYER, 10, 10);
    let target = spawn_template(&mut sim, s, "SMCV", HouseId(1), 10, 14);
    let initial = sim.health(target).unwrap().0;

    // The target is south while the turret starts east: aim time still feeds
    // the meter before the first shot leaves the barrel.
    let before_aim = charge(&sim, s, tank);
    for _ in 0..3 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.health(target).unwrap().0, initial);
    assert_eq!(charge(&sim, s, tank), before_aim + 3);

    let (hits, hp) = collect_hits(&mut sim, target, 597);
    assert_eq!(charge(&sim, s, tank), 600, "normal meter caps at stage 3");
    assert!(hp > 0 && hp < initial, "target remains alive: {hp}");
    let in_window = |start: usize, end: usize| -> i64 {
        hits.iter()
            .filter(|&&(frame, _)| frame > start && frame <= end)
            .map(|&(_, damage)| damage)
            .max()
            .unwrap_or(0)
    };
    let stage1 = in_window(3, 200);
    let stage2 = in_window(200, 400);
    let stage3 = in_window(400, 600);
    assert!(stage1 > 0, "{hits:?}");
    assert!(stage2 > stage1, "{hits:?}");
    assert!(stage3 > stage2, "{hits:?}");
    let cooldown_gaps: Vec<usize> = hits.windows(2).map(|pair| pair[1].0 - pair[0].0).collect();
    assert!(
        cooldown_gaps.contains(&4),
        "burst keeps its short interval: {cooldown_gaps:?}"
    );

    // A stationary idle unit decays 50 per tick to zero.
    sim.step(&[Command::Despawn { entity: target }]).unwrap();
    assert_eq!(charge(&sim, s, tank), 550);
    for _ in 0..11 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(charge(&sim, s, tank), 0);
}

#[test]
fn skirmish_pack_gattling_elite_thresholds_and_promotion_clamp() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = skirmish_with_side(&compiled, 2, 9);
    let tank = spawn_template(&mut sim, s, "YTNK", PLAYER, 10, 10);
    let target = spawn_template(&mut sim, s, "SMCV", HouseId(1), 10, 14);
    let price = sim
        .counter(
            ScopeTarget::Entity(tank),
            s.counter("Economy_StandardPrice").unwrap(),
        )
        .unwrap();
    assert_eq!(price, 600);
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(tank),
        counter: s.counter("Rank_Experience").unwrap(),
        delta: price * 6,
    }])
    .unwrap();
    let elite_start = charge(&sim, s, tank);
    let (hits, _) = collect_hits(&mut sim, target, 150);
    assert_eq!(charge(&sim, s, tank), elite_start + 150);
    let top = hits.iter().map(|&(_, damage)| damage).max().unwrap_or(0);
    // At elite stage 2 (>=100) the SA warhead already applies to heavy armor.
    assert!(top >= 5, "elite enters stage 2 at 100: {hits:?}");
    collect_hits(&mut sim, target, 200);
    assert_eq!(charge(&sim, s, tank), 300, "elite meter caps at 300");
    sim.step(&[]).unwrap();
    assert_eq!(charge(&sim, s, tank), 300);
    sim.step(&[Command::Despawn { entity: target }]).unwrap();
    assert_eq!(charge(&sim, s, tank), 250);

    // Promoting a third-stage normal tank clamps immediately on the next
    // engaged tick rather than retaining the higher normal ceiling.
    let promoted = spawn_template(&mut sim, s, "YTNK", PLAYER, 18, 10);
    let victim = spawn_template(&mut sim, s, "SMCV", HouseId(1), 18, 14);
    let promoted_start = charge(&sim, s, promoted);
    collect_hits(&mut sim, victim, 500 - promoted_start as usize);
    assert_eq!(charge(&sim, s, promoted), 500);
    let price = sim
        .counter(
            ScopeTarget::Entity(promoted),
            s.counter("Economy_StandardPrice").unwrap(),
        )
        .unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::Entity(promoted),
        counter: s.counter("Rank_Experience").unwrap(),
        delta: price * 6,
    }])
    .unwrap();
    sim.step(&[]).unwrap();
    assert_eq!(charge(&sim, s, promoted), 300);
}

#[test]
fn skirmish_pack_gattling_cannon_uses_power_ground_air_switch_and_outage() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = skirmish_with_side(&compiled, 2, 9);
    spawn_template(&mut sim, s, "YACNST", PLAYER, 4, 4);
    let power = place_building(&mut sim, s, "YAPOWR", PLAYER, 9, 9);
    let cannon = place_building(&mut sim, s, "YAGGUN", PLAYER, 10, 7);
    assert_eq!(sim.is_blueprint_pending(power), Some(false));
    assert_eq!(sim.is_blueprint_pending(cannon), Some(false));

    let ground = spawn_template(&mut sim, s, "SMCV", HouseId(1), 15, 7);
    let ground_start = sim.health(ground).unwrap().0;
    let cannon_start = charge(&sim, s, cannon);
    for _ in 0..40 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.health(ground).unwrap().0 < ground_start);
    assert_eq!(charge(&sim, s, cannon), cannon_start + 40);

    let air = spawn_template(&mut sim, s, "SPYP", HouseId(1), 19, 7);
    let air_after_spawn = sim.health(air).unwrap().0;
    let after_switch = charge(&sim, s, cannon);
    for _ in 0..40 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.health(air).unwrap().0 < air_after_spawn);
    assert_eq!(charge(&sim, s, cannon), after_switch + 40);

    // Removing the ground target keeps the air target and the shared meter
    // alive without a reset.
    let before_air_only = sim.health(air).unwrap().0;
    let meter_before = charge(&sim, s, cannon);
    sim.step(&[Command::Despawn { entity: ground }]).unwrap();
    assert_eq!(charge(&sim, s, cannon), meter_before + 1);
    for _ in 0..39 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.health(air).unwrap().0 < before_air_only);
    assert_eq!(charge(&sim, s, cannon), meter_before + 40);

    let before_outage = charge(&sim, s, cannon);
    sim.step(&[request(s, power, "Structure_Sell")]).unwrap();
    // The removal ledger commits after the weapon phase: at most one queued
    // shot may land, then no further fire while the plant is gone.
    sim.step(&[]).unwrap();
    let after_outage = sim.health(air).unwrap().0;
    let meter_outage = charge(&sim, s, cannon);
    assert!(
        meter_outage < before_outage,
        "outage decays the shared meter"
    );
    for _ in 0..10 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.health(air).unwrap().0,
        after_outage,
        "unpowered cannon cannot fire"
    );
    assert_eq!(charge(&sim, s, cannon), 0);
}

#[test]
fn skirmish_pack_gattling_forced_attack_charges_on_queued_shot_path() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = skirmish_with_side(&compiled, 2, 9);
    let tank = spawn_template(&mut sim, s, "YTNK", PLAYER, 10, 10);
    let target = spawn_template(&mut sim, s, "SMCV", HouseId(1), 10, 14);
    let initial = sim.health(target).unwrap().0;
    let before = charge(&sim, s, tank);
    for _ in 0..12 {
        sim.step(&[Command::Attack {
            house: PLAYER,
            entities: vec![tank],
            target,
        }])
        .unwrap();
    }
    assert_eq!(charge(&sim, s, tank), before + 12);
    assert!(
        sim.health(target).unwrap().0 < initial,
        "forced target takes damage while the meter rises"
    );
}
