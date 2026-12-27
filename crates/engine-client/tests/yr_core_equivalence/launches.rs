// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_sim::PresentationEvent;

#[test]
fn alternate_mount_is_absolute_for_both_ranks_through_release_and_reload() {
    for (elite, name) in [(false, "RoundCMISL"), (true, "RoundCMISLElite")] {
        let packs = inputs();
        let s = packs[0].symbols.clone();
        let round = s.template(name).unwrap();
        let mut m = Match {
            sims: packs.map(|c| naval::coast_input(9, c).0),
            frame: 1,
        };
        m.sims[1].set_presentation_enabled(true);
        m.step(&[spawn(&s, PLAYER, "BSUB", 25, 12)]);
        let host = unit(&m.sims[0], &s, "BSUB");
        if elite {
            m.step(&[Command::AddCounter {
                target: ScopeTarget::Entity(host),
                counter: s.counter("CombatXP").unwrap(),
                delta: 20_000,
            }]);
        }
        let order = Command::ForceAttack {
            house: PLAYER,
            entities: vec![host],
            target: AbilityTarget::Cell(CellCoord { x: 10, y: 12 }),
        };
        m.step(&[order]);
        let salvo = m.frame;
        let leading = unit(&m.sims[0], &s, name);
        assert_eq!(m.sims[0].staged_launch_clock(leading), Some((0, 120)));
        m.step(&[]);
        let first = find(&m.sims[0], &s, name);
        assert_eq!(first.len(), 2);
        let hull = m.sims[0].position(host).unwrap();
        assert_eq!(first[0], leading);
        for age in 1..=121_u32 {
            if age > 1 {
                m.step(&[]);
            }
            let sim = &m.sims[1];
            let mut releases = 0;
            for event in sim.presentation_events() {
                if let PresentationEvent::ProjectileLaunched {
                    projectile,
                    pose,
                    source,
                    ..
                } = event
                {
                    assert_eq!(*source, host);
                    assert!(first.contains(projectile));
                    assert_eq!(Some(*pose), sim.spatial_pose(*projectile));
                    releases += 1;
                }
            }
            assert_eq!(releases, usize::from(age >= 120));
            for (i, &id) in first.iter().enumerate() {
                let age = age - i as u32;
                let pose = sim.spatial_pose(id).unwrap();
                assert_eq!(sim.staged_launch_clock(id), Some((age, 120)));
                if age > 120 {
                    assert_eq!(sim.held_direction(id), None);
                    continue;
                }
                let dx = pose.position.x.to_bits() - hull.x.to_bits();
                assert_eq!(
                    dx,
                    if i == 0 { 0 } else { -(70_i64 << 24) },
                    "heading {:?}, age {age}",
                    sim.facing(host)
                );
                assert_eq!(pose.position.y, hull.y);
                assert_eq!(
                    pose.z.to_bits(),
                    (i64::from(age.saturating_sub(20)) - 30) << 24
                );
                assert_eq!(sim.held_direction(id), Some([0, 0, 1_i64 << 32]));
            }
        }
        let released = salvo + 120;
        assert_eq!(m.sims[0].launch_exhausted(host, round), Some(true));
        for age in 122..=199 {
            m.step(&[]);
            let sim = &m.sims[0];
            if age <= 129 {
                assert_eq!(sim.staged_launch_clock(first[1]), Some((age - 1, 120)));
                assert_eq!(sim.held_direction(first[1]), None);
            }
            assert_eq!(sim.launch_exhausted(host, round), Some(true));
            assert!(find(sim, &s, name).iter().all(|id| first.contains(id)));
        }
        m.step(&[]);
        assert_eq!(m.frame, released + 80);
        // The standing force-attack order consumes each newly available slot
        // immediately, exactly eighty ticks after that specific round's release.
        for next in 1..=2 {
            if next == 2 {
                m.step(&[]);
            }
            let sim = &m.sims[0];
            let new = find(sim, &s, name)
                .into_iter()
                .filter(|id| !first.contains(id))
                .collect::<Vec<_>>();
            assert_eq!(new.len(), next);
            let newest = *new.last().unwrap();
            assert_eq!(sim.staged_launch_clock(newest), Some((0, 120)));
            let pose = sim.spatial_pose(newest).unwrap();
            let dx = pose.position.x.to_bits() - hull.x.to_bits();
            assert_eq!(dx, if next == 1 { 0 } else { -(70_i64 << 24) });
            assert_eq!(pose.position.y, hull.y);
        }
    }
}

#[test]
fn staged_rockets_tilt_detach_and_hit_with_their_standard_warheads() {
    let scale = 1_i64 << 24;
    for (launcher, x, objective, shot, pause, tilt, probe, max_speed, warheads) in [
        (
            "V3",
            3,
            15,
            "RoundV3Primary",
            0,
            60,
            256,
            38,
            ["V3WH", "V3EWH"],
        ),
        (
            "DRED",
            25,
            10,
            "RoundDREDPrimary",
            20,
            60,
            128,
            46,
            ["DMISLWH", "DMISLEWH"],
        ),
    ] {
        for (elite, warhead) in warheads.into_iter().enumerate() {
            let packs = inputs();
            let s = packs[0].symbols.clone();
            let name = format!("{shot}{}", if elite > 0 { "Elite" } else { "" });
            let template = s.template(&name).unwrap();
            let rules = &packs[0].rules;
            let loco = rules.templates()[template.0 as usize].locomotor.unwrap();
            let loc = &rules.locomotors[loco.0 as usize];
            assert_eq!(loc.speed_per_tick, Some(max_speed * scale));
            let stage = loc.vector_motion.as_ref().unwrap().launch.ascent.unwrap();
            assert_eq!(stage.height, 768 * scale);
            assert_eq!(stage.probe, probe * scale);
            assert_eq!(stage.wait, pause);
            assert_eq!(
                stage.descent == engine_schema::Descent::Blend,
                launcher == "V3"
            );
            let warhead_id = s
                .iter()
                .find(|v| v.kind == RuleKind::Warhead && v.name == warhead)
                .unwrap()
                .id;
            let mut m = Match {
                sims: packs.map(|c| naval::coast_input(5, c).0),
                frame: 1,
            };
            m.sims[1].set_presentation_enabled(true);
            m.step(&[spawn(&s, PLAYER, launcher, x, 12)]);
            let host = unit(&m.sims[0], &s, launcher);
            if elite > 0 {
                m.step(&[Command::AddCounter {
                    target: ScopeTarget::Entity(host),
                    counter: s.counter("CombatXP").unwrap(),
                    delta: 20_000,
                }]);
            }
            let cell = CellCoord {
                x: objective,
                y: 12,
            };
            m.step(&[
                spawn(&s, HouseId(1), "AMCV", objective, 12),
                Command::ForceAttack {
                    house: PLAYER,
                    entities: vec![host],
                    target: AbilityTarget::Cell(cell),
                },
            ]);
            let victim = m.sims[0]
                .entities()
                .find(|&e| m.sims[0].template(e) == s.template("AMCV"))
                .unwrap();
            let id = unit(&m.sims[0], &s, &name);
            let start = m.sims[0].spatial_pose(id).unwrap();
            let mut pitch = m.sims[0].held_direction(id).unwrap()[2];
            let mut max_z = 0;
            let mut released = Vec::new();
            let mut arrived = Vec::new();
            let mut damages = Vec::new();
            let release = pause + tilt;
            for age in 1..=400 {
                if age == release + 10 {
                    m.step(&[Command::Stop {
                        house: PLAYER,
                        entities: vec![host],
                    }]);
                } else {
                    m.step(&[]);
                }
                let sim = &m.sims[1];
                if age <= release {
                    assert_eq!(sim.spatial_pose(id), Some(start));
                    let nose = sim.held_direction(id).unwrap()[2];
                    if age <= pause {
                        assert_eq!(nose, pitch);
                    } else {
                        assert!(nose > pitch);
                    }
                    pitch = nose;
                } else {
                    assert_eq!(sim.held_direction(id), None);
                }
                if let Some(p) = sim.spatial_pose(id) {
                    max_z = max_z.max(p.z.to_bits());
                }
                for e in sim.presentation_events() {
                    match e {
                        PresentationEvent::ProjectileLaunched {
                            projectile,
                            template: actual,
                            ..
                        } if *actual == template => released.push((age, *projectile)),
                        PresentationEvent::ProjectileArrived {
                            projectile, pose, ..
                        } if released.iter().any(|&(_, id)| id == *projectile) => {
                            arrived.push((age, pose.position.cell_floor()))
                        }
                        PresentationEvent::DamageApplied {
                            entity,
                            previous,
                            current,
                            warhead: Some(wh),
                            ..
                        } if *entity == victim => {
                            assert_eq!(wh.0, warhead_id);
                            damages.push(previous - current);
                        }
                        _ => {}
                    }
                }
                if age > release + 11 && find(sim, &s, &name).is_empty() {
                    break;
                }
            }
            eprintln!(
                "{name} releases={released:?} arrivals={arrived:?} damage={damages:?} peak={}",
                max_z >> 24
            );
            assert_eq!(released[0], (release, id));
            if launcher == "DRED" {
                assert_eq!(released[1].0, release + 9);
            }
            assert!(max_z >= 768 * scale);
            assert_eq!(arrived.len(), released.len());
            assert!(arrived.iter().all(|(_, p)| *p == cell));
            assert_eq!(damages.len(), released.len());
            // HP deltas on 1,000 HP heavy armour. The pack snapshots one
            // VeteranCombat factor (11/10, never compounded) in both ranks.
            // Only the last naval hit is limited by the victim's remaining HP.
            let expected: &[i64] = match (launcher, elite) {
                ("V3", 0) => &[139],
                ("V3", 1) => &[307],
                ("DRED", 0) => &[239, 239],
                ("DRED", 1) => &[527, 473],
                _ => unreachable!(),
            };
            assert_eq!(damages, expected);
        }
    }
}

#[test]
fn blended_descent_and_reach_are_independent_of_release_and_climb() {
    let source = RuleSources::read(&pack().join("rules.ini")).unwrap();
    let trace = |patch: &str| {
        let mut layers = source.layers().collect::<Vec<_>>();
        layers.push(IniLayer {
            name: "descent.ini",
            text: patch,
        });
        let (mut sim, s) = naval::coast_input(5, compile_layers(&layers).unwrap());
        sim.set_presentation_enabled(true);
        sim.step(&[spawn(&s, PLAYER, "V3", 3, 12)]).unwrap();
        let host = unit(&sim, &s, "V3");
        let target = CellCoord { x: 15, y: 12 };
        sim.step(&[Command::ForceAttack {
            house: PLAYER,
            entities: vec![host],
            target: AbilityTarget::Cell(target),
        }])
        .unwrap();
        let id = unit(&sim, &s, "RoundV3Primary");
        let mut heights = Vec::new();
        for _ in 0..350 {
            sim.step(&[]).unwrap();
            for event in sim.presentation_events() {
                if let PresentationEvent::ProjectileArrived {
                    projectile, pose, ..
                } = event
                    && *projectile == id
                {
                    assert_eq!(pose.position.cell_floor(), target);
                    return heights;
                }
            }
            heights.push(sim.spatial_pose(id).unwrap().z.to_bits());
        }
        panic!("no terminal event for {patch}");
    };
    let blended = trace("[Locomotor:MotionV3Primary]\nBlendDescent=yes\n");
    let point = trace("[Locomotor:MotionV3Primary]\nDescentProbe=0\n");
    let direct = trace("[Locomotor:MotionV3Primary]\nBlendDescent=no\n");
    assert!(point.starts_with(&blended));
    assert!(blended.len() < point.len());
    let crest = blended.iter().position(|&z| z >= 3 << 32).unwrap();
    assert_eq!(blended[..=crest], direct[..=crest]);
    assert!(blended.iter().max() > direct.iter().max());
}
