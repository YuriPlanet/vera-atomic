// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn innate_and_promoted_recovery_share_one_pulse() {
    let src = RuleSources::read(&pack().join("rules.ini")).unwrap();
    let mut layers = src.layers().collect::<Vec<_>>();
    layers.push(IniLayer {
        name: "health-check.ini",
        text: "[Entity:Probe]\nEvents=HitGroup\n[Event:HitGroup]\nEvent=OnSpawn\nEffect=Eff_SearchArea(Self,Vicinity,Wound)\n[SearchArea:Vicinity]\nRadius=7\nMaxTargets=10\n[Effect:Wound]\nOp=Eff_DealDamage(Target,25,Warhead=Impact_Breach)\n",
    });
    let (mut sim, s) = match_with(compile_layers(&layers).unwrap(), 0, 10000, &[]);
    sim.step(&[
        spawn(&s, PLAYER, "APOC", 10, 10),
        spawn(&s, PLAYER, "MTNK", 12, 10),
        spawn(&s, PLAYER, "HTNK", 14, 10),
    ])
    .unwrap();
    let innate = unit(&sim, &s, "APOC");
    let promoted = unit(&sim, &s, "MTNK");
    let control = unit(&sim, &s, "HTNK");
    let rank = |target| Command::AddCounter {
        target: ScopeTarget::Entity(target),
        counter: s.counter("Rank_Experience").unwrap(),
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
            request(&mut sim, &s, passenger, "Ability_EmbarkCarrier");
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
        request(&mut sim, &s, host, "Ability_ExitCarrier");
        tick(&mut sim, 25);
        assert_eq!(sim.container_templates(host).count(), 0);
        assert!(passengers.iter().all(|&id| sim.position(id).is_some()));
    }
}

#[test]
fn independent_sortie_waits_for_a_new_owned_airfield_then_rearms_on_all_paths() {
    for (side, airfield, model) in [(0, "AMRADR", "ORCA"), (1, "GAAIRC", "BEAG")] {
        let paths = inputs();
        let s = paths[0].symbols.clone();
        let mut m = Match {
            sims: paths.map(|c| match_with(c, side, 10000, &[]).0),
            frame: 1,
        };
        m.sims[0].set_presentation_enabled(true);
        let command = |id: EntityId, name: &str| Command::RequestAbility {
            house: PLAYER,
            caster: id.into(),
            ability: s.ability(name).unwrap(),
        };
        let build = |m: &mut Match, name: &str, x, y| {
            m.step(&[spawn(&s, PLAYER, name, x, y)]);
            let id = unit(&m.sims[0], &s, name);
            m.step(&[command(id, "Ability_PlaceBuilding")]);
            m.place(id);
            assert_eq!(
                m.sims[0].is_blueprint_pending(id),
                Some(false),
                "{name} {x},{y}: {:?}",
                m.sims[0].diagnostics()
            );
            id
        };
        m.step(&[spawn(&s, PLAYER, "GACNST", 10, 10)]);
        build(&mut m, "GAPOWR", 10, 15);
        let host = build(&mut m, airfield, 15, 10);
        let train = format!("{model}_Train");
        m.step(&[command(host, &train)]);
        m.until(m.frame + 770);
        let id = unit(&m.sims[0], &s, model);
        let charge = |m: &Match| {
            m.sims[0].counter(
                ScopeTarget::Entity(id),
                s.counter("Flight_Payload").unwrap(),
            )
        };
        let hp = m.sims[0].health(id);
        m.step(&[Command::ForceAttack {
            house: PLAYER,
            entities: vec![id],
            target: AbilityTarget::Cell(CellCoord { x: 19, y: 7 }),
        }]);
        for _ in 0..240 {
            if charge(&m) == Some(0) {
                break;
            }
            m.step(&[]);
        }
        assert_eq!(charge(&m), Some(0));
        m.step(&[Command::Despawn { entity: host }]);
        let start = m.frame;
        m.until(start + 300);
        assert_eq!(m.sims[0].health(id), hp);
        assert_eq!(charge(&m), Some(0));
        assert!(m.sims[0].spatial_pose(id).unwrap().z.to_bits() > 0);
        let replacement = build(&mut m, airfield, 10, 7);
        assert_ne!(host, replacement);
        let free = |m: &Match| {
            m.sims[0]
                .observe_production_batch_capacity(PLAYER, replacement, s.ability(&train).unwrap())
                .unwrap()
        };
        assert_eq!(m.frame - start, 303);
        assert_eq!(free(&m), 4);
        m.step(&[]);
        assert_eq!(free(&m), 3);
        for _ in 0..880 {
            if charge(&m) == Some(1) {
                break;
            }
            m.step(&[]);
        }
        let pose = m.sims[0].spatial_pose(id).unwrap();
        assert_eq!(
            pose.position.cell_floor(),
            CellCoord { x: 11, y: 7 },
            "{model} at {}",
            m.frame
        );
        assert_eq!(pose.z.to_bits(), 0);
        assert_eq!(charge(&m), Some(1));
        m.until(m.frame + 30);
        assert_eq!(
            m.sims[0].spatial_pose(id),
            Some(pose),
            "old attack retriggered"
        );
        assert_eq!(charge(&m), Some(1));
        assert_eq!(free(&m), 3);
        m.step(&[Command::Despawn {
            entity: replacement,
        }]);
        assert!(!m.sims[0].is_alive(id), "parked {model} lost with site");
    }
}
