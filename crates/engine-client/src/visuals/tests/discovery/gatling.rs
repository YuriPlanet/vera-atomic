// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::app::skirmish::pack::scenario_file;
use crate::visuals::config::animations::Trigger;

fn views(pack: &engine_schema::Compilation) -> VisualConfig {
    let text = VisualConfig::read(scenario_file("visuals.ini")).unwrap();
    VisualConfig::compile("visuals.ini", &text, &pack.rules, &pack.symbols).unwrap()
}

#[test]
fn gatling_stages_select_their_own_muzzle_and_keep_a_separate_impact() {
    let pack = skirmish_pack();
    let cfg = views(&pack);
    let a = &cfg.animations;
    for (host, stages) in [
        ("YTNK", ["AGGattling", "YTNK_Primary2", "YTNK_Primary3"]),
        ("YTNK", ["AAGattling", "AAGattling2", "AAGattling3"]),
        (
            "YAGGUN",
            ["YAGGUN_Primary", "YAGGUN_Primary2", "YAGGUN_Primary3"],
        ),
        ("YAGGUN", ["AAGattCann", "AAGattCann2", "AAGattCann3"]),
        ("YAGGUN", ["AAGattlingE", "AAGattling2E", "AAGattling3E"]),
    ] {
        let entity = &pack.rules.entities[pack.symbols.template(host).unwrap().0 as usize];
        for (stage, name) in stages.into_iter().enumerate() {
            let ability = pack.symbols.ability(name).unwrap();
            assert!(entity.abilities.contains(&ability), "{host} {name}");
            let ids = &a.by_key[&(Trigger::WeaponFired, ability.0)];
            assert_eq!(ids.len(), 2, "{name}");
            let pick = |aim| {
                ids.iter()
                    .map(|&i| &a.bindings[i])
                    .find(|b| b.at_aim() == aim)
                    .unwrap()
            };
            let impact = pick(true);
            assert_eq!(impact.clips.len(), 1, "{name}");
            assert_eq!(
                a.clips[impact.clips[0]].visual.image, "piffpiff.shp",
                "{name}"
            );
            let muzzle = pick(false);
            assert_eq!(muzzle.by_facing, stage == 0, "{name}");
            let images: Vec<_> = muzzle
                .clips
                .iter()
                .map(|&id| {
                    let art = &a.clips[id].visual;
                    (art.image.as_str(), art.idle.frames)
                })
                .collect();
            let expected: &[(&str, u32)] = match stage {
                0 => &[
                    ("mgun-n.shp", 6),
                    ("mgun-ne.shp", 6),
                    ("mgun-e.shp", 6),
                    ("mgun-se.shp", 6),
                    ("mgun-s.shp", 6),
                    ("mgun-sw.shp", 6),
                    ("mgun-w.shp", 6),
                    ("mgun-nw.shp", 6),
                ],
                1 => &[("gunfire.shp", 4)],
                _ => &[("vtmuzzle.shp", 11)],
            };
            assert_eq!(images, expected, "{name}");
        }
    }
}

#[test]
fn crew_and_control_muzzles_use_the_weapon_port_and_not_the_link_port() {
    use crate::visuals::config::animations::Mode;
    let pack = skirmish_pack();
    let cfg = views(&pack);
    let a = &cfg.animations;
    for (unit, name, origin, clip, frames, ticks) in [
        ("FV", "CRM60", [110, 0, 120], "mgun-n.shp", 6, 1),
        ("FV", "CRFlakGuyGun", [110, 0, 120], "gunfire.shp", 4, 1),
        ("FV", "CRTerrorBomb", [72, 0, 160], "ring1.shp", 21, 3),
        ("YURI", "MindControl", [15, 0, 140], "yuricntl.shp", 21, 2),
        ("PTROOP", "MindControl", [15, 0, 140], "yuricntl.shp", 21, 2),
        (
            "PTROOP",
            "MindControlE",
            [15, 0, 140],
            "yuricntl.shp",
            21,
            2,
        ),
        (
            "YURIPR",
            "SuperMindControl",
            [10, 0, 330],
            "yuricntl.shp",
            21,
            2,
        ),
        (
            "MIND",
            "MultipleMindControlTank",
            [0, 0, 0],
            "yuricntl.shp",
            21,
            2,
        ),
        (
            "YAPSYT",
            "MultipleMindControlTower",
            [0, 0, 575],
            "yuricntl.shp",
            21,
            2,
        ),
    ] {
        let host = pack.symbols.template(unit).unwrap().0;
        let id = pack.symbols.ability(name).unwrap();
        assert!(pack.rules.entities[host as usize].abilities.contains(&id));
        assert!(pack.rules.abilities[id.0 as usize].search_area.is_some());
        assert_eq!(
            cfg.definition(host).unwrap().fire_flh[&id.0].flh,
            origin,
            "{unit} {name}"
        );
        let [index] = a.by_key[&(Trigger::WeaponFired, id.0)].as_slice() else {
            panic!("{name} needs exactly one firing animation");
        };
        let flash = &a.bindings[*index];
        assert!(!flash.at_aim() && !flash.follow);
        let directional = name == "CRM60";
        assert_eq!(flash.by_facing, directional);
        assert_eq!(flash.clips.len(), if directional { 8 } else { 1 });
        if directional {
            let one = pack.symbols.ability("AGGattling").unwrap().0;
            let north = a.by_key[&(Trigger::WeaponFired, one)]
                .iter()
                .map(|&i| &a.bindings[i])
                .find(|b| !b.at_aim())
                .unwrap();
            assert_eq!(flash.clips, north.clips);
        }
        let art = &a.clips[flash.clips[0]];
        assert_eq!(art.visual.image, clip, "{name}");
        assert_eq!(art.mode == Mode::Flat, clip == "ring1.shp");
        assert_eq!(art.visual.idle.frames, frames);
        assert_eq!(art.duration(), u64::from(frames) * ticks);
        for elapsed in 0..art.duration() {
            assert_eq!(art.stage(elapsed), elapsed / ticks, "{name}");
        }
    }
}

#[test]
fn rotorcraft_share_the_arrival_but_the_direct_weapon_keeps_its_own_hit() {
    let pack = skirmish_pack();
    let cfg = views(&pack);
    let a = &cfg.animations;
    for (unit, skill, z) in [
        ("HIND", "HIND_Primary", 0),
        ("SCHP", "SCHP_Primary", 50),
        ("SCHP", "SCHP_PrimaryElite", 50),
    ] {
        let source = pack.symbols.template(unit).unwrap().0;
        let id = pack.symbols.ability(skill).unwrap().0;
        assert_eq!(cfg.definition(source).unwrap().fire_flh[&id].flh, [0, 0, z]);
        let [i] = a.by_key[&(Trigger::WeaponFired, id)].as_slice() else {
            panic!("{skill} must not play the impact at the aim point");
        };
        assert!(a.bindings[*i].by_facing);
        assert_eq!(a.bindings[*i].clips.len(), 8);
    }
    let round = |name: &str| pack.symbols.template(name).unwrap().0;
    let normal = &a.by_key[&(
        Trigger::ProjectileArrived,
        round("BlackHawkCannon_Projectile"),
    )];
    let elite = &a.by_key[&(
        Trigger::ProjectileArrived,
        round("BlackHawkCannonE_Projectile"),
    )];
    assert_eq!(normal, elite);
    assert_eq!(normal.len(), 1);
    let hit = &a.bindings[normal[0]];
    assert_eq!(hit.clips.len(), 1);
    assert_eq!(a.clips[hit.clips[0]].visual.image, "piffpiff.shp");
    for name in ["SHAD_Primary", "SHAD_PrimaryElite"] {
        let id = pack.symbols.ability(name).unwrap().0;
        let fired = &a.by_key[&(Trigger::WeaponFired, id)];
        assert_eq!(fired.len(), 2);
        assert!(
            fired
                .iter()
                .any(|&i| a.bindings[i].at_aim() && a.bindings[i].clips == hit.clips)
        );
    }
}

// Drive the real engagement selectors. In particular, the last FV destroys
// itself, so its shot must be authorized by the previous observed frame.
#[test]
fn observed_firing_events_reach_each_stage_and_the_loaded_weapon() {
    use crate::app::skirmish::pack::{request, spawn_at};
    use crate::session::SessionHost;
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_math::SimFixed;
    use engine_render_proto::{Handle, fx::CueKind};
    use engine_sim::{AbilityTarget, Command, HouseId, HouseSetup, Position};

    let team = HouseId(0);
    let ground = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let cells = (0..24)
        .flat_map(|y| (0..24).map(move |x| (CellCoord { x, y }, ground)))
        .collect();
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
    let houses = [9, 0].map(|side| HouseSetup {
        side,
        alliance: side,
    });
    let pack = skirmish_pack();
    let cfg = views(&pack);
    let tests = [
        (
            "YTNK",
            None,
            &["AGGattling", "YTNK_Primary2", "YTNK_Primary3"][..],
        ),
        ("YURI", None, &["MindControl"]),
        ("YURIPR", None, &["SuperMindControl"]),
        ("MIND", None, &["MultipleMindControlTank"]),
        ("HIND", None, &["HIND_Primary"]),
        ("SCHP", None, &["SCHP_Primary"]),
        ("FV", Some("E1"), &["CRM60"]),
        ("FV", Some("FLAKT"), &["CRFlakGuyGun"]),
        ("FV", Some("TERROR"), &["CRTerrorBomb"]),
    ];
    for (unit, crew, shots) in tests {
        let mut host =
            SessionHost::new_shared(map.clone(), pack.clone(), houses.to_vec(), vec![]).unwrap();
        host.enable_presentation();
        let shooter = spawn_at(&mut host, unit, team, CellCoord { x: 10, y: 10 });
        if let Some(name) = crew {
            let guest = spawn_at(&mut host, name, team, CellCoord { x: 9, y: 10 });
            host.step(&[request(&host, guest, "Ability_EmbarkCarrier")])
                .unwrap();
            host.step(&[Command::SelectAbilityTarget {
                house: team,
                caster: guest.into(),
                cast: host.sim().cast_sessions(guest)[0].id,
                stage: 0,
                attempt: 0,
                target: AbilityTarget::Entity(shooter),
            }])
            .unwrap();
            for _ in 0..5 {
                host.step(&[]).unwrap();
            }
            assert_eq!(host.sim().container_templates(shooter).count(), 1, "{name}");
        }
        let mut frame = host.snapshot_for(team, None);
        let center = |n: i64| SimFixed::from_bits((n << 32) + (1 << 31));
        host.step(&[Command::Spawn {
            house: HouseId(1),
            template: pack.symbols.template("SMCV").unwrap(),
            position: Position {
                x: center(10),
                y: center(if crew == Some("TERROR") { 11 } else { 14 }),
            },
        }])
        .unwrap();
        let mut actual = Vec::new();
        let mut awaiting = matches!(unit, "HIND" | "SCHP");
        let round = pack
            .symbols
            .template("BlackHawkCannon_Projectile")
            .unwrap()
            .0;
        for _ in 0..600 {
            frame = host.snapshot_for(team, Some(&frame));
            for cue in &frame.transient_fx.cues {
                if let CueKind::ProjectileArrived { template, .. } = cue.kind
                    && template == round
                {
                    assert!(awaiting, "{unit} unexpected extra impact");
                    awaiting = false;
                }
                let CueKind::WeaponFired {
                    source, ability, ..
                } = cue.kind
                else {
                    continue;
                };
                if source != Handle(shooter.to_wire()) || actual.last() == Some(&ability) {
                    continue;
                }
                let a = &cfg.animations;
                assert!(
                    a.by_key[&(Trigger::WeaponFired, ability)]
                        .iter()
                        .any(|&i| !a.bindings[i].at_aim())
                );
                actual.push(ability);
            }
            if (actual.len() == shots.len() && !awaiting) || !host.sim().is_alive(shooter) {
                break;
            }
            host.step(&[]).unwrap();
        }
        let expected: Vec<_> = shots
            .iter()
            .map(|name| pack.symbols.ability(name).unwrap().0)
            .collect();
        assert_eq!(actual, expected, "{unit} {crew:?}");
        assert!(!awaiting, "{unit} must publish its actual impact");
    }
}

#[test]
#[ignore = "requires installed retail YR assets in VERA_ASSET_ROOT"]
fn retail_weapon_muzzles_resolve_distinct_visible_frames() {
    let root = std::env::var_os("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT");
    let mut source = crate::app::retail::open_visual_sources(std::path::Path::new(&root)).unwrap();
    source.mount_pack(&scenario_file("")).unwrap();
    let pack = skirmish_pack();
    let cfg = views(&pack);
    let mut assets = VisualAssets::load(&cfg, &source, AssetLimits::default()).unwrap();
    let a = &cfg.animations;
    for name in [
        "CRM60",
        "CRFlakGuyGun",
        "CRTerrorBomb",
        "MindControl",
        "AAGattCann3",
    ] {
        let id = pack.symbols.ability(name).unwrap().0;
        let binding = a.by_key[&(Trigger::WeaponFired, id)]
            .iter()
            .map(|&i| &a.bindings[i])
            .find(|b| !b.at_aim())
            .unwrap();
        for &index in &binding.clips {
            let clip = &a.clips[index];
            let mut first = None;
            let mut changed = false;
            for stage in 0..clip.visual.idle.frames {
                let frame = assets
                    .animation_frame(&cfg, index, stage.into())
                    .unwrap()
                    .frame;
                let pixels = frame.rgba();
                if pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 0) {
                    changed |= first.get_or_insert_with(|| pixels.to_vec()).as_slice() != pixels;
                }
            }
            assert!(
                changed,
                "{name} {} must have distinct visible frames",
                clip.name
            );
        }
    }
}
