// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn session_host_committed_weapon_and_arrival_start_authored_animations() {
    use crate::app::{
        scenario::SceneFile,
        session::{RuleLayerFile, ScenarioSession},
    };
    let cells = (-3..=5)
        .flat_map(|x| {
            (-3..=5).map(move |y| {
                (
                    CellCoord { x, y },
                    TerrainCell {
                        ramp: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                        land_type: 0,
                    },
                )
            })
        })
        .collect();
    let map = StaticMap::from_cells(cells).unwrap();
    let rules = RuleLayerFile::new(
        "combat.ini".into(),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/combat.ini"
        ))
        .into(),
    );
    let scene = SceneFile::parse("scene.ini", "[House:0]\nSide=0\nAlliance=0\n[House:1]\nSide=0\nAlliance=1\n[Spawn:Target]\nTemplate=FlightTarget\nHouse=1\nCell=2,0\n").unwrap();
    let mut host = ScenarioSession::from_map_with_scene(map, Some(&rules), &scene)
        .unwrap()
        .host;
    host.enable_presentation();
    let text = "[Animation:Hit]\nImage=anim.shp\nPalette=anim.pal\nFrames=2\n[AnimationBinding:Impact]\nTrigger=ProjectileArrived\nSubject=CombatShell\nAnimList=Hit\n[AnimationBinding:Fire]\nTrigger=WeaponFired\nSubject=CombatFireShell\nAnimList=Hit\n";
    let config = VisualConfig::compile("visuals.ini", text, host.rules(), host.symbols()).unwrap();
    let mut visuals = SceneVisuals::load(config, &Source, host.map().bounds()).unwrap();
    let spawn = engine_sim::Command::Spawn {
        template: host.symbols().template("CombatShooter").unwrap(),
        house: engine_sim::HouseId(0),
        position: engine_sim::Position {
            x: engine_math::SimFixed::from_bits(1 << 31),
            y: engine_math::SimFixed::from_bits(1 << 31),
        },
    };
    let mut fired = false;
    let mut arrived = false;
    for step in 0..30 {
        host.step(if step == 0 {
            std::slice::from_ref(&spawn)
        } else {
            &[]
        })
        .unwrap();
        let frame = host.snapshot();
        let matching: Vec<_> = frame
            .transient_fx
            .cues
            .iter()
            .filter(|cue| {
                matches!(
                    cue.kind,
                    CueKind::WeaponFired { .. } | CueKind::ProjectileArrived { .. }
                )
            })
            .copied()
            .collect();
        visuals.update(&frame, &matching, &[]).unwrap();
        for cue in &matching {
            if visuals.animation_pool.replaces(cue) {
                fired |= matches!(cue.kind, CueKind::WeaponFired { .. });
                arrived |= matches!(cue.kind, CueKind::ProjectileArrived { .. });
            }
        }
        if fired && arrived {
            break;
        }
    }
    assert!(
        fired && arrived,
        "real committed weapon and arrival cues must both match fired={fired} arrived={arrived}"
    );
}

#[test]
fn staged_effects_use_per_round_time_and_reject_unstaged_subjects() {
    use crate::app::skirmish::pack::{compile_extra, scenario_file};
    let pack = compile_extra(&[]);
    let cfg = VisualConfig::compile(
        "visuals.ini",
        &VisualConfig::read(scenario_file("visuals.ini")).unwrap(),
        &pack.rules,
        &pack.symbols,
    )
    .unwrap();
    let defs = &cfg.animations;
    for (rounds, release) in [
        (
            ["V3Launcher_Projectile", "V3_PrimaryElite_Projectile"],
            60_u16,
        ),
        (
            ["DredLauncher_Projectile", "DRED_PrimaryElite_Projectile"],
            80,
        ),
        (["CMISL_Projectile", "CMISLElite_Projectile"], 120),
    ] {
        for round in rounds {
            let id = pack.symbols.template(round).unwrap().0;
            let on_release = defs.by_key.get(&(AnimationTrigger::ProjectileLaunched, id));
            if release == 120 {
                assert!(
                    on_release.is_none(),
                    "repeated plume must not receive a second release trigger"
                );
            } else {
                let launch = &defs.bindings[on_release.unwrap()[0]];
                assert_eq!(defs.clips[launch.clips[0]].name, "Anim_ArtTakeoff");
            }
            let mut mounted = Vec::new();
            let mut released = Vec::new();
            for &i in &defs.by_key[&(AnimationTrigger::FlightTrail, id)] {
                let binding = &defs.bindings[i];
                let trail = binding.trail.unwrap();
                let effect = &defs.clips[binding.clips[0]].name;
                let active = u32::from(release);
                let old = [1, 2, 3];
                let current = [2, 3, 4];
                // A frame number misaligned with both intervals must not change
                // the cadence, nor can a deferred tick emit an extra instance.
                for age in 0..=active + 10 {
                    let now = u64::from(age) + 37;
                    let clock = Some((age, release));
                    let previous = age.checked_sub(1).map(|last| (old, Some(last)));
                    assert_eq!(
                        trail.sample(now, Some((old, Some(age))), current, clock),
                        None
                    );
                    assert_eq!(trail.sample(now, previous, current, None), None);
                    if let Some((n, point)) = trail.sample(now, previous, current, clock) {
                        assert_eq!(point, if age == active { current } else { old });
                        let series = match effect.as_str() {
                            "Anim_ArtTakeoff" => &mut mounted,
                            "Anim_ArtV3Trail" => &mut released,
                            _ => panic!("unexpected staged effect {effect}"),
                        };
                        assert_eq!(n, series.len() as u64);
                        series.push(age);
                    }
                }
            }
            assert_eq!(
                mounted,
                if release == 120 {
                    vec![1, 25, 49, 73, 97]
                } else {
                    vec![]
                }
            );
            let t = u32::from(release);
            assert_eq!(released, [t, t + 3, t + 6, t + 9]);
        }
    }
    for (subject, phase) in [
        ("CMISL_Projectile", "Unsupported"),
        ("BSUB", "Mounted"),
        ("HTNK", "Released"),
    ] {
        let text = format!(
            "[Animation:Smoke]\nImage=anim.shp\nPalette=anim.pal\nFrames=1\n[AnimationBinding:Bad]\nTrigger=FlightTrail\nSubject={subject}\nPhase={phase}\nAnimList=Smoke\n"
        );
        let err = VisualConfig::compile("bad.ini", &text, &pack.rules, &pack.symbols).unwrap_err();
        assert_eq!(err.line, 8);
    }
}
