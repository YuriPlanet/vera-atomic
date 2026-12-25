// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn innate_and_promoted_recovery_share_one_pulse() {
    let src = RuleSources::read(&pack().join("rules.ini")).unwrap();
    let mut layers = src.layers().collect::<Vec<_>>();
    layers.push(IniLayer {
        name: "health-check.ini",
        text: "[Entity:Probe]\nEvents=HitGroup\n[Event:HitGroup]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,Vicinity,Wound)\n[SearchArea:Vicinity]\nRadius=7\nMaxTargets=10\n[Effect:Wound]\nOp=Eff_DealDamage(Target,25,Warhead=Breach)\n",
    });
    let (mut sim, s) = match_with(compile_layers(&layers).unwrap(), 0, 10000, &[]);
    sim.step(&[
        spawn(&s, PLAYER, "APOC", 10, 10),
        spawn(&s, PLAYER, "GTNK", 12, 10),
        spawn(&s, PLAYER, "HTNK", 14, 10),
    ])
    .unwrap();
    let innate = unit(&sim, &s, "APOC");
    let promoted = unit(&sim, &s, "GTNK");
    let control = unit(&sim, &s, "HTNK");
    let rank = |target| Command::AddCounter {
        target: ScopeTarget::Entity(target),
        counter: s.counter("CombatXP").unwrap(),
        delta: 15000,
    };
    sim.step(&[
        rank(innate),
        rank(promoted),
        spawn(&s, PLAYER, "Probe", 11, 11),
    ])
    .unwrap();
    let read = |sim: &Sim| {
        [innate, promoted, control].map(|e| {
            let (hp, max) = sim.health(e).unwrap();
            assert!(hp < max);
            hp
        })
    };
    let [a, b, c] = read(&sim);
    tick(&mut sim, 42);
    assert_eq!(read(&sim), [a + 3, b + 3, c]);
}

#[test]
fn flak_track_loads_five_rejects_the_sixth_and_releases_occupants() {
    for input in inputs() {
        let (mut sim, s) = match_with(input, 5, 10000, &[]);
        sim.step(&[spawn(&s, PLAYER, "HTK", 9, 9)]).unwrap();
        let host = unit(&sim, &s, "HTK");
        let mut passengers = Vec::new();
        for i in 1..=6 {
            sim.step(&[spawn(&s, PLAYER, "E2", 10, 9)]).unwrap();
            let passenger = find(&sim, &s, "E2")
                .into_iter()
                .find(|e| sim.position(*e).is_some())
                .unwrap();
            passengers.push(passenger);
            request(&mut sim, &s, passenger, "EmbarkCarrier");
            sim.step(&[Command::SelectAbilityTarget {
                house: PLAYER,
                caster: passenger.into(),
                cast: sim.cast_sessions(passenger)[0].id,
                attempt: 0,
                stage: 0,
                target: AbilityTarget::Entity(host),
            }])
            .unwrap();
            tick(&mut sim, 4);
            assert_eq!(sim.container_templates(host).count(), i.min(5));
        }
        assert!(sim.position(passengers[5]).is_some());
        request(&mut sim, &s, host, "ExitCarrier");
        tick(&mut sim, 25);
        assert_eq!(sim.container_templates(host).count(), 0);
        assert!(passengers.iter().all(|&id| sim.position(id).is_some()));
    }
}
