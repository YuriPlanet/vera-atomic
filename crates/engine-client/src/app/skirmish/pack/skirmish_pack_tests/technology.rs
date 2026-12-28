// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn skirmish_pack_pending_factory_cannot_take_a_paid_order() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    let mut sim = skirmish_with_side(&compiled, 2, 0);
    spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
    place_building(&mut sim, s, "GAPILE", PLAYER, 15, 10);
    let pending = spawn_template(&mut sim, s, "GAPILE", PLAYER, 12, 16);
    let money = s.counter("Economy_Credits").unwrap();
    let target = ScopeTarget::House(PLAYER);
    sim.step(&[Command::AddCounter {
        target,
        counter: money,
        delta: 5000,
    }])
    .unwrap();
    assert_eq!(sim.is_blueprint_pending(pending), Some(true));
    let ability = s.ability("E1_Train").unwrap();
    assert!(
        !sim.observe_production_admission(PLAYER, pending, ability, &mut 4096)
            .unwrap()
    );
    assert_eq!(
        sim.observe_production_batch_capacity(PLAYER, pending, ability),
        Ok(0)
    );
    let before = sim.counter(target, money);
    sim.step(&[mechanics::request(s, pending, "E1_Train")])
        .unwrap();
    assert_eq!(sim.counter(target, money), before);
}

#[test]
fn skirmish_pack_engineer_follows_country_even_on_foreign_barracks() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    for side in 0..10 {
        for barracks in ["NAHAND", "GAPILE"] {
            let mut sim = skirmish_with_side(&compiled, 2, side);
            spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
            let host = place_building(&mut sim, s, barracks, PLAYER, 15, 10);
            let money = s.counter("Economy_Credits").unwrap();
            let target = ScopeTarget::House(PLAYER);
            sim.step(&[Command::AddCounter {
                target,
                counter: money,
                delta: 5000,
            }])
            .unwrap();
            let expected = match side {
                0..=4 => "ENGINEER",
                5..=8 => "SENGINEER",
                _ => "YENGINEER",
            };
            for name in ["ENGINEER", "SENGINEER", "YENGINEER"] {
                let order = format!("{name}_Train");
                assert_eq!(
                    sim.observe_production_admission(
                        PLAYER,
                        host,
                        s.ability(&order).unwrap(),
                        &mut 4096
                    )
                    .unwrap(),
                    name == expected,
                    "{side} {barracks} {name}"
                );
                if name != expected {
                    let before = sim.counter(target, money);
                    sim.step(&[mechanics::request(s, host, &order)]).unwrap();
                    assert_eq!(sim.counter(target, money), before);
                }
            }
        }
    }
}

#[test]
fn skirmish_pack_defenses_charge_before_damage_and_recheck_power_and_target() {
    let (compiled, _) = compile_skirmish_pack();
    let s = &compiled.symbols;
    for tower in ["ATESLA", "TESLA"] {
        for interruption in ["none", "power", "manual", "target"] {
            let mut sim = skirmish_with_side(&compiled, 2, 0);
            sim.set_presentation_enabled(true);
            spawn_template(&mut sim, s, "GACNST", PLAYER, 10, 10);
            let plant = place_building(&mut sim, s, "GAPOWR", PLAYER, 10, 15);
            let shooter = place_building(&mut sim, s, tower, PLAYER, 15, 10);
            let victim = spawn_template(&mut sim, s, "SMCV", HouseId(1), 19, 10);
            let fired = |world: &engine_sim::Sim| {
                world.presentation_events().iter().any(|e|matches!(e,engine_sim::PresentationEvent::WeaponFired{source,..} if *source==shooter))
            };
            for _ in 0..6 {
                assert!(!fired(&sim));
                if !sim.cast_sessions(shooter).is_empty() {
                    break;
                }
                sim.step(&[]).unwrap();
            }
            assert_eq!(sim.cast_sessions(shooter).len(), 1, "{tower}");
            let before = sim.health(victim).unwrap();
            for elapsed in 1..=28 {
                match (elapsed, interruption) {
                    (10, "manual") => sim
                        .step(&[mechanics::request(s, shooter, "Structure_TogglePower")])
                        .unwrap(),
                    (10, "power") => sim
                        .step(&[mechanics::request(s, plant, "Structure_Sell")])
                        .unwrap(),
                    (10, "target") => sim.step(&[Command::Despawn { entity: victim }]).unwrap(),
                    _ => sim.step(&[]).unwrap(),
                };
                let expect = elapsed == 28 && interruption == "none";
                assert_eq!(fired(&sim), expect, "{tower} {interruption} {elapsed}");
                if let Some(health) = sim.health(victim) {
                    assert_eq!(health.0 < before.0, expect);
                }
            }
            assert!(sim.cast_sessions(shooter).is_empty());
        }
    }
}

#[test]
fn skirmish_pack_cover_uses_current_warhead_and_recovers_without_more_hits() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&root.join("rules.ini")).unwrap();
    let mut layers = sources.layers().collect::<Vec<_>>();
    layers.push(engine_schema::IniLayer {
        name: "cover.ini",
        text: r#"
[Counter:Hit]
Scope=Entity
Min=0
Max=20
Initial=0
[Entity:CoverProbe]
Locomotor=Motion_Foot
@Preset=YRProneInfantry()
Vitality.MaxHP=200
Vitality.Armor=None
Counters=Hit
Events=TestShot
[Event:TestShot]
Event=OnCounterChanged(Hit)
Effect=Eff_DealDamage(Self,20,Warhead=SA)
"#,
    });
    let compiled = compile_layers(&layers).unwrap();
    let mut sim = flat_skirmish_sim(&compiled, 2);
    let s = &compiled.symbols;
    let id = spawn_template(&mut sim, s, "CoverProbe", PLAYER, 3, 3);
    let target = ScopeTarget::Entity(id);
    let fire = Command::AddCounter {
        target,
        counter: s.counter("Hit").unwrap(),
        delta: 1,
    };
    let tag = s.tag("Rank_Prone").unwrap();
    let fear = s.counter("Rank_Fear").unwrap();
    sim.step(std::slice::from_ref(&fire)).unwrap();
    assert_eq!(sim.health(id).unwrap().0, 180);
    assert!(sim.has_tag(target, tag));
    assert_eq!(sim.counter(target, fear), Some(100));
    sim.step(std::slice::from_ref(&fire)).unwrap();
    let hp = sim.health(id).unwrap().0;
    assert_eq!(hp, 166);
    for _ in 0..125 {
        sim.step(&[]).unwrap();
        assert_eq!(
            sim.has_tag(target, tag),
            sim.counter(target, fear).unwrap() >= 50
        );
    }
    assert_eq!(sim.counter(target, fear), Some(0));
    sim.step(&[fire]).unwrap();
    assert_eq!(sim.health(id).unwrap().0, hp - 20);
    // First-hit latch and the three post-damage health bands. The recovery
    // pulse runs once, after command effects, even for repeated hits.
    let mut fear_before = 100;
    for _ in 0..9 {
        sim.step(&[Command::AddCounter {
            target,
            counter: s.counter("Hit").unwrap(),
            delta: 1,
        }])
        .unwrap();
        let hp = sim.health(id).unwrap().0;
        let gain = match hp {
            0..=50 => 50,
            51..=100 => 25,
            _ => 12,
        };
        fear_before = (fear_before + gain).min(300) - 1;
        assert_eq!(sim.counter(target, fear), Some(fear_before), "{hp}");
    }
    let mobile = spawn_template(&mut sim, s, "CoverProbe", PLAYER, 1, 8);
    let subject = ScopeTarget::Entity(mobile);
    let hit = Command::AddCounter {
        target: subject,
        counter: s.counter("Hit").unwrap(),
        delta: 1,
    };
    sim.step(&[Command::Move {
        house: PLAYER,
        entities: vec![mobile],
        target: CellCoord { x: 19, y: 8 },
        append: false,
    }])
    .unwrap();
    sim.step(&[hit]).unwrap();
    for _ in 0..10 {
        assert!(!sim.has_tag(subject, tag));
        sim.step(&[]).unwrap();
    }
    assert_eq!(sim.counter(subject, fear), Some(90));
    sim.step(&[Command::Stop {
        house: PLAYER,
        entities: vec![mobile],
    }])
    .unwrap();
    for _ in 0..20 {
        if sim.has_tag(subject, tag) {
            break;
        }
        sim.step(&[]).unwrap();
    }
    assert!(
        sim.has_tag(subject, tag),
        "stopping before fear clears should enter cover"
    );
    for _ in 0..90 {
        sim.step(&[]).unwrap();
    }
    assert!(!sim.has_tag(subject, tag));

    let crawlers = [
        "E1",
        "E2",
        "ENGINEER",
        "SENGINEER",
        "YENGINEER",
        "GGI",
        "GHOST",
        "SNIPE",
        "TANY",
        "SHK",
        "INIT",
        "VIRUS",
    ];
    let exempt = [
        "E1_FormDeployed",
        "GGI_FormDeployed",
        "DESO",
        "JUMPJET",
        "BORIS",
        "BRUTE",
        "DOG",
        "ADOG",
        "YDOG",
        "TERROR",
        "SLAV",
        "FLAKT",
    ];
    for (i, name) in crawlers.into_iter().chain(exempt).enumerate() {
        let actor = spawn_template(&mut sim, s, name, PLAYER, 4 + i as i32, 10);
        let target = ScopeTarget::Entity(actor);
        sim.step(&[Command::AddCounter {
            target,
            counter: fear,
            delta: 50,
        }])
        .unwrap();
        assert_eq!(sim.has_tag(target, tag), crawlers.contains(&name), "{name}");
    }
}
