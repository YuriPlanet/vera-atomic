// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#![cfg(feature = "app")]

use engine_client::session::SessionHost;
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_render_proto::{RenderFramePacket, fx::CueKind};
use engine_schema::{
    Compilation, IniLayer,
    vrules::{
        PackError, PackKind, StripMode, compile_preset_library, compile_with_preset_packs,
        export_preset_pack, export_runtime_rules, read_preset_pack, read_runtime_rules,
    },
};
use engine_sim::{Command, HouseId, HouseSetup, Position, ScopeTarget};
use std::fs;

const LIBRARY: &str = include_str!("fixtures/vrules-equivalence/library.ini");
const RULES: &str = include_str!("fixtures/vrules-equivalence/rules.ini");
const PRIVATE_SOURCE: &str = "private/source/library-d37a.ini";
const MOD_SOURCE: &str = "author/mod.ini";

fn library() -> engine_schema::vrules::PresetPack {
    compile_preset_library(&[IniLayer {
        name: PRIVATE_SOURCE,
        text: LIBRARY,
    }])
    .unwrap()
}

#[test]
fn packed_library_reports_bad_arguments_at_the_mod_line() {
    let pack = read_preset_pack(&export_preset_pack(&library()).unwrap()).unwrap();
    for argument in ["", "0", "wrong"] {
        let text = RULES.replace("PulseShot(3)", &format!("PulseShot({argument})"));
        let line = text
            .lines()
            .position(|line| line.contains("@Preset=PulseShot"))
            .unwrap()
            + 1;
        let errors = compile_with_preset_packs(
            std::slice::from_ref(&pack),
            &[IniLayer {
                name: MOD_SOURCE,
                text: &text,
            }],
        )
        .unwrap_err();
        assert!(
            errors
                .iter()
                .any(|error| error.source == MOD_SOURCE && error.line == line),
            "{argument:?}: {errors:?}"
        );
        assert!(
            errors
                .iter()
                .all(|error| !error.source.contains(PRIVATE_SOURCE))
        );
    }
}

#[test]
fn both_pack_readers_reject_corruption_wrong_type_and_version() {
    let preset = export_preset_pack(&library()).unwrap();
    let runtime = export_runtime_rules(&compile(library()), StripMode::Bindings).unwrap();
    assert!(matches!(
        read_runtime_rules(&preset),
        Err(PackError::WrongKind {
            expected: PackKind::RuntimeRules,
            actual: PackKind::PresetPack
        })
    ));
    assert!(matches!(
        read_preset_pack(&runtime),
        Err(PackError::WrongKind {
            expected: PackKind::PresetPack,
            actual: PackKind::RuntimeRules
        })
    ));
    for (index, bytes) in [preset, runtime].into_iter().enumerate() {
        let mut corrupt = bytes.clone();
        *corrupt.last_mut().unwrap() ^= 0x80;
        let mut wrong_version = bytes;
        wrong_version[8] = 1;
        if index == 0 {
            assert!(matches!(
                read_preset_pack(&corrupt),
                Err(PackError::ChecksumMismatch)
            ));
            assert!(matches!(
                read_preset_pack(&wrong_version),
                Err(PackError::UnsupportedVersion(1))
            ));
        } else {
            assert!(matches!(
                read_runtime_rules(&corrupt),
                Err(PackError::ChecksumMismatch)
            ));
            assert!(matches!(
                read_runtime_rules(&wrong_version),
                Err(PackError::UnsupportedVersion(1))
            ));
        }
    }
}

fn compile(pack: engine_schema::vrules::PresetPack) -> Compilation {
    compile_with_preset_packs(
        &[pack],
        &[IniLayer {
            name: MOD_SOURCE,
            text: RULES,
        }],
    )
    .unwrap()
}

fn disk_roundtrip(bytes: &[u8], name: &str) -> Vec<u8> {
    let path =
        std::env::temp_dir().join(format!("vera-vrules-{}-{name}.vrules", std::process::id()));
    fs::write(&path, bytes).unwrap();
    let loaded = fs::read(&path).unwrap();
    fs::remove_file(path).unwrap();
    loaded
}

fn no_bytes(bytes: &[u8], text: &str) {
    assert!(
        !bytes
            .windows(text.len())
            .any(|part| part == text.as_bytes()),
        "package leaked {text}"
    );
}

#[test]
fn preset_pack_removes_private_source_and_template_names() {
    let pack = export_preset_pack(&library()).unwrap();
    for secret in [
        PRIVATE_SOURCE,
        "private-comment-sentinel-d37a",
        "PrivateCounterTemplate_d37a",
        "PrivateEventTemplate_d37a",
        "PrivateMeter_d37a",
        "PrivateSpawn_d37a",
    ] {
        no_bytes(&pack, secret);
    }
}

fn scene(compiled: Compilation, variant: bool) -> SessionHost {
    let scout = compiled
        .symbols
        .template("Scout")
        .expect("public Scout binding");
    let dummy = compiled
        .symbols
        .template("Dummy")
        .expect("public Dummy binding");
    scene_with_ids(compiled, variant, scout, dummy)
}

fn scene_with_ids(
    compiled: Compilation,
    variant: bool,
    scout: engine_schema::TemplateId,
    dummy: engine_schema::TemplateId,
) -> SessionHost {
    let map = StaticMap::from_cells(
        (0..3)
            .flat_map(|y| {
                (0..8).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
                            ramp: 0,
                            land_type: 0,
                            height: 0,
                            blocked: false,
                            edges: 15,
                        },
                    )
                })
            })
            .collect(),
    )
    .unwrap();
    let pos = |x: i64, y: i64| Position {
        x: SimFixed::from_bits((x << 32) + (1 << 31)),
        y: SimFixed::from_bits((y << 32) + (1 << 31)),
    };
    let y = i64::from(variant);
    let setup = vec![
        Command::Spawn {
            template: scout,
            house: HouseId(0),
            position: pos(1, y),
        },
        Command::Spawn {
            template: dummy,
            house: HouseId(1),
            position: pos(if variant { 4 } else { 3 }, y),
        },
    ];
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 1,
            alliance: 1,
        },
    ];
    let mut host = SessionHost::new(map, compiled, houses, setup).unwrap();
    let entity = host
        .sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(scout))
        .unwrap();
    assert!(
        host.rules().templates()[scout.0 as usize]
            .counters
            .iter()
            .any(|&counter| host.sim().counter(ScopeTarget::Entity(entity), counter) == Some(2)),
        "the private counter and OnSpawn event from the entity preset must execute"
    );
    host.enable_presentation();
    host
}

#[test]
fn ensured_shield_slot_remains_bindable_after_pack_roundtrip() {
    let mod_text = RULES.replace("Meter.Limit=8", "Meter.Limit=8\n@Preset=StandardShield(12)");
    let compile_with = |pack| {
        compile_with_preset_packs(
            &[pack],
            &[IniLayer {
                name: MOD_SOURCE,
                text: &mod_text,
            }],
        )
        .unwrap()
    };
    let plain = compile_with(library());
    let pack = export_preset_pack(&library()).unwrap();
    let binary = compile_with(read_preset_pack(&pack).unwrap());
    let runtime =
        read_runtime_rules(&export_runtime_rules(&plain, StripMode::Bindings).unwrap()).unwrap();
    for compilation in [plain, binary, runtime] {
        let visuals = engine_client::visuals::VisualConfig::compile(
            "visuals.ini",
            "[Meter:StatusBar_Blue]\nColor=Blue\n",
            &compilation.rules,
            &compilation.symbols,
        )
        .unwrap();
        assert!(visuals.meter_colors().contains(&[0.2, 0.55, 1.0]));
        let host = scene(compilation, false);
        assert!(
            host.snapshot()
                .meters
                .iter()
                .any(|meter| meter.value == 12 && meter.max == 12),
            "the ensured slot must produce the shield meter observation"
        );
    }
}

#[test]
fn original_fixture_compiles_and_fires_with_a_plaintext_library() {
    let compiled = compile(library());
    for variant in [false, true] {
        let mut host = scene(compiled.clone(), variant);
        let mut fired = false;
        for _ in 0..30 {
            host.step(&[]).unwrap();
            fired |= host
                .snapshot()
                .transient_fx
                .cues
                .iter()
                .any(|cue| matches!(cue.kind, CueKind::WeaponFired { .. }));
        }
        assert!(fired);
        assert!(
            host.snapshot()
                .entities
                .iter()
                .any(|entity| entity.health.is_some_and(|hp| hp.current < hp.maximum))
        );
    }
}

#[test]
fn plaintext_library_preset_pack_and_runtime_pack_match_every_frame() {
    // The first path mounts a parsed plaintext library without encoding a pack.
    let plain = compile(library());
    let binary_library = disk_roundtrip(&export_preset_pack(&library()).unwrap(), "preset");
    let binary = compile(read_preset_pack(&binary_library).unwrap());
    let runtime_bytes = disk_roundtrip(
        &export_runtime_rules(&plain, StripMode::Bindings).unwrap(),
        "runtime",
    );
    let runtime = read_runtime_rules(&runtime_bytes).unwrap();
    assert_eq!(plain.rules.fingerprint(), binary.rules.fingerprint());
    assert_eq!(plain.rules.fingerprint(), runtime.rules.fingerprint());
    assert_eq!(&plain.rules.to_bytes()[..4], &[0x56, 0x41, 0, 46]);
    assert_eq!(plain.rules.to_bytes(), binary.rules.to_bytes());
    assert_eq!(plain.rules.to_bytes(), runtime.rules.to_bytes());
    for rules in [&plain.rules, &binary.rules, &runtime.rules] {
        let path = &rules.pathfinding;
        assert_eq!(path.heuristic, engine_schema::Heuristic::Octile);
        assert_eq!(path.turn_cost, 19);
        assert_eq!(path.path_smoothing, engine_schema::PathSmoothing::Octile);
        assert_eq!(
            path.group_formation,
            engine_schema::GroupFormation::PreserveOffset
        );
        assert_eq!(path.gather_ray_steps, 9);
        assert_eq!(path.close_enough_radius, 4);
        let drive = &rules.locomotors[0];
        assert_eq!(
            drive.corner_arc,
            engine_schema::CornerArc::Cut(3_006_477_107)
        );
        assert_eq!(drive.corner_arc_radius, 1 << 30);
        assert_eq!(drive.accel_fraction, 1 << 30);
        assert_eq!(drive.brake_fraction, 1 << 29);
        assert_eq!(drive.slowdown_distance, 3 << 30);
    }

    for bytes in [&binary_library, &runtime_bytes] {
        for secret in [
            PRIVATE_SOURCE,
            "private-comment-sentinel-d37a",
            "PrivateCounterTemplate_d37a",
            "PrivateEventTemplate_d37a",
            "Scout_PrivateMeter_d37a",
            "Scout_PrivateSpawn_d37a",
        ] {
            no_bytes(bytes, secret);
        }
    }
    let stripped = export_runtime_rules(&plain, StripMode::All).unwrap();
    for symbol in plain.symbols.iter() {
        no_bytes(&stripped, &symbol.name);
    }
    let no_symbols = read_runtime_rules(&stripped).unwrap();
    assert_eq!(no_symbols.symbols.iter().count(), 0);

    for variant in [false, true] {
        let scout_template = plain.symbols.template("Scout").unwrap();
        let dummy_template = plain.symbols.template("Dummy").unwrap();
        let mut hosts = [
            scene(plain.clone(), variant),
            scene(binary.clone(), variant),
            scene(runtime.clone(), variant),
            scene_with_ids(no_symbols.clone(), variant, scout_template, dummy_template),
        ];
        let mut fired = false;
        let mut damaged = false;
        let mut moved = false;
        let initial = hosts[0].snapshot().entities[0];
        let mut previous: Option<RenderFramePacket> = None;
        for frame in 0..500 {
            for host in &mut hosts {
                if frame == 50 {
                    let scout = host
                        .sim()
                        .entities()
                        .find(|&id| host.sim().template(id) == Some(scout_template))
                        .unwrap();
                    host.step(&[Command::Move {
                        house: HouseId(0),
                        entities: vec![scout],
                        target: CellCoord { x: 0, y: 2 },
                        append: false,
                    }])
                    .unwrap();
                } else {
                    host.step(&[]).unwrap();
                }
            }
            let packets: Vec<_> = hosts.iter().map(SessionHost::snapshot).collect();
            let hashes: Vec<_> = hosts.iter().map(|host| host.sim().state_hash()).collect();
            assert_eq!(
                hashes[0], hashes[1],
                "preset state frame {frame}, scene {variant}"
            );
            assert_eq!(
                hashes[0], hashes[2],
                "runtime state frame {frame}, scene {variant}"
            );
            assert_eq!(
                hashes[0], hashes[3],
                "strip-all state frame {frame}, scene {variant}"
            );
            assert_eq!(
                packets[0], packets[1],
                "preset packet frame {frame}, scene {variant}"
            );
            assert_eq!(
                packets[0], packets[2],
                "runtime packet frame {frame}, scene {variant}"
            );
            assert_eq!(
                packets[0], packets[3],
                "strip-all packet frame {frame}, scene {variant}"
            );
            for cue in &packets[0].transient_fx.cues {
                fired |= matches!(cue.kind, CueKind::WeaponFired { .. });
                damaged |= matches!(cue.kind, CueKind::DamageApplied { .. });
            }
            moved |= packets[0]
                .entities
                .iter()
                .find(|entity| entity.handle == initial.handle)
                .is_some_and(|entity| entity.x != initial.x || entity.y != initial.y);
            if let Some(old) = &previous {
                assert!(packets[0].frame > old.frame);
            }
            previous = Some(packets[0].clone());
        }
        assert!(
            fired && damaged && moved,
            "scene must exercise weapon, damage and preset locomotion"
        );
        assert!(
            hosts[0]
                .snapshot()
                .entities
                .iter()
                .any(|entity| entity.health.is_some_and(|hp| hp.current < hp.maximum))
        );
    }
}
