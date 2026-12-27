// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#![cfg(feature = "app")]

use std::{
    fs,
    path::Path,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

fn run(args: &[&Path], words: &[&str]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_vera-headless"));
    command.args(words);
    command.args(args);
    command.output().unwrap()
}

fn ok(output: &std::process::Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn headless_exports_mounts_and_replays_runtime_rules() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root =
        std::env::temp_dir().join(format!("vera-vrules-cli-{}-{unique}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/vrules-equivalence");
    let library = fs::read_to_string(fixture.join("library.ini")).unwrap();
    let split = library.find("[Preset:SteadyDrive]").unwrap();
    let first = root.join("first.ini");
    let second = root.join("second.ini");
    let first_pack = root.join("first.vrules");
    let second_pack = root.join("second.vrules");
    let rules = root.join("rules.ini");
    let compiled = root.join("runtime.vrules");
    let stripped = root.join("stripped.vrules");
    let replay = root.join("sample.vareplay");
    let map = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack/scenario.map");
    fs::write(&first, &library[..split]).unwrap();
    fs::write(&second, &library[split..]).unwrap();
    fs::copy(fixture.join("rules.ini"), &rules).unwrap();
    fs::write(root.join("scene.ini"), "[House:0]\nSide=0\nAlliance=0\n[House:1]\nSide=1\nAlliance=1\n[Spawn:Scout]\nTemplate=Scout\nHouse=0\nCell=82,54\n[Spawn:Dummy]\nTemplate=Dummy\nHouse=1\nCell=84,52\n").unwrap();
    ok(&run(&[&first, &first_pack], &["export", "preset"]));
    ok(&run(&[&second, &second_pack], &["export", "preset"]));
    let invoke = |output: &Path, strip: bool| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_vera-headless"));
        command
            .args(["export", "rules", "--rules"])
            .arg(&rules)
            .arg("--presets")
            .arg(&first_pack)
            .arg("--presets")
            .arg(&second_pack);
        if strip {
            command.arg("--strip-all");
        }
        command.arg(output).output().unwrap()
    };
    ok(&invoke(&compiled, false));
    ok(&invoke(&stripped, true));
    let scenario =
        |op: &str, rule_path: &Path, presets: Option<(&Path, &Path)>, record: Option<&Path>| {
            let mut command = Command::new(env!("CARGO_BIN_EXE_vera-headless"));
            command
                .arg(op)
                .arg("--scenario")
                .arg(&root)
                .arg("--map")
                .arg(&map)
                .arg("--rules")
                .arg(rule_path);
            if let Some((a, b)) = presets {
                command.arg("--presets").arg(a).arg("--presets").arg(b);
            }
            if let Some(record) = record {
                command.arg(record);
            }
            if op != "verify" {
                command.arg("10");
            }
            command.output().unwrap()
        };
    let plaintext = scenario("run", &rules, Some((&first, &second)), None);
    let packed = scenario("run", &rules, Some((&first_pack, &second_pack)), None);
    let runtime = scenario("run", &compiled, None, None);
    for result in [&plaintext, &packed, &runtime] {
        ok(result);
    }
    assert_eq!(plaintext.stdout, packed.stdout);
    assert_eq!(packed.stdout, runtime.stdout);
    ok(&scenario("record", &compiled, None, Some(&replay)));
    ok(&scenario("verify", &compiled, None, Some(&replay)));
    let missing = scenario("run", &stripped, None, None);
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("binding symbols"));
    let wrong_kind = scenario("run", &first_pack, None, None);
    assert!(!wrong_kind.status.success());
    assert!(
        String::from_utf8_lossy(&wrong_kind.stderr)
            .contains("expected RuntimeRules, got PresetPack")
    );
    let incompatible = scenario("run", &compiled, Some((&first_pack, &second_pack)), None);
    assert!(!incompatible.status.success());
    assert!(String::from_utf8_lossy(&incompatible.stderr).contains("cannot be combined"));
    let preset_strip = Command::new(env!("CARGO_BIN_EXE_vera-headless"))
        .args(["export", "preset"])
        .arg(&first)
        .arg(root.join("invalid.vrules"))
        .arg("--strip-all")
        .output()
        .unwrap();
    assert!(!preset_strip.status.success());
    assert!(!root.join("invalid.vrules").exists());
    #[cfg(feature = "window")]
    {
        let invalid = root.join("invalid.vrules");
        fs::write(&invalid, b"bad").unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_vera-client"))
            .arg("--scenario")
            .arg(&root)
            .arg("--map")
            .arg(&map)
            .arg("--assets")
            .arg(&root)
            .arg("--presets")
            .arg(&first_pack)
            .arg("--presets")
            .arg(&invalid)
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(
            String::from_utf8_lossy(&result.stderr).contains("truncated .vrules"),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        fs::remove_file(invalid).unwrap();
    }
    for path in [
        &first,
        &second,
        &first_pack,
        &second_pack,
        &rules,
        &compiled,
        &stripped,
        &replay,
    ] {
        fs::remove_file(path).unwrap();
    }
    fs::remove_file(root.join("scene.ini")).unwrap();
    fs::remove_dir(root).unwrap();
}

#[test]
fn published_fixture_binds_scene_visual_audio_and_ai_from_runtime_rules() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "vera-vrules-bindings-{}-{unique}",
        std::process::id()
    ));
    fs::create_dir(&root).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/vrules-cli-demo");
    let map = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack/scenario.map");
    let packed = root.join("rules.vrules");
    let rules = fixture.join("rules.ini");
    let export = |input: &Path, output: &Path| {
        Command::new(env!("CARGO_BIN_EXE_vera-headless"))
            .args(["export", "rules", "--rules"])
            .arg(input)
            .arg(output)
            .output()
            .unwrap()
    };
    ok(&export(&rules, &packed));
    let loaded = engine_schema::vrules::read_runtime_rules(&fs::read(&packed).unwrap()).unwrap();
    for name in [
        "PublicScout",
        "PublicMoney",
        "PublicReady",
        "PublicPulse",
        "PublicFire",
    ] {
        assert!(
            loaded.symbols.iter().any(|symbol| symbol.name == name),
            "{name}"
        );
    }
    for name in ["PrivateAim", "PrivatePulse"] {
        assert!(!loaded.symbols.iter().any(|symbol| symbol.name == name));
    }
    let scenario = |rules: &Path| {
        Command::new(env!("CARGO_BIN_EXE_vera-headless"))
            .args(["run", "--scenario"])
            .arg(&fixture)
            .arg("--map")
            .arg(&map)
            .arg("--rules")
            .arg(rules)
            .arg("10")
            .output()
            .unwrap()
    };
    let plain = scenario(&rules);
    let compiled = scenario(&packed);
    ok(&plain);
    ok(&compiled);
    assert_eq!(plain.stdout, compiled.stdout);

    let unmarked = root.join("unmarked.ini");
    let unmarked_pack = root.join("unmarked.vrules");
    let crlf = fs::read_to_string(&rules)
        .unwrap()
        .replace("\r\n", "\n")
        .replace('\n', "\r\n");
    let public_condition = "[Condition:PublicReady]\r\n@PublicBinding=yes";
    assert_eq!(crlf.matches(public_condition).count(), 1);
    let text = crlf.replacen(public_condition, "[Condition:PublicReady]", 1);
    assert!(!text.contains(public_condition));
    fs::write(&unmarked, text).unwrap();
    ok(&export(&unmarked, &unmarked_pack));
    let negative =
        engine_schema::vrules::read_runtime_rules(&fs::read(&unmarked_pack).unwrap()).unwrap();
    assert!(
        !negative
            .symbols
            .iter()
            .any(|symbol| symbol.name == "PublicReady")
    );
    let invalid = scenario(&unmarked_pack);
    assert!(!invalid.status.success());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("unknown condition"));
    for file in [&packed, &unmarked, &unmarked_pack] {
        fs::remove_file(file).unwrap();
    }
    fs::remove_dir(root).unwrap();
}

#[test]
fn scale_export_has_only_the_profile_bindings_and_rejects_strip_all() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root =
        std::env::temp_dir().join(format!("vera-scale-pack-{}-{unique}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let output = root.join("scale.vrules");
    let result = Command::new(env!("CARGO_BIN_EXE_vera-headless"))
        .args(["export", "scale", "m54-mixed-1-off"])
        .arg(&output)
        .output()
        .unwrap();
    ok(&result);
    let loaded = engine_schema::vrules::read_runtime_rules(&fs::read(&output).unwrap()).unwrap();
    for name in [
        "Factory",
        "Caster",
        "Instant",
        "Charged",
        "GroundMover",
        "AirMover",
        "Reserve",
        "Product",
        "Build",
        "Research",
        "Pulse",
        "InstantFire",
        "ChargedFire",
        "ResearchDone",
        "CastDone",
        "Produced",
        "Funds",
    ] {
        assert!(
            loaded.symbols.iter().any(|symbol| symbol.name == name),
            "{name}"
        );
    }
    assert_eq!(loaded.symbols.iter().count(), 17);
    let stripped = root.join("stripped.vrules");
    let result = Command::new(env!("CARGO_BIN_EXE_vera-headless"))
        .args(["export", "scale", "m54-mixed-1-off"])
        .arg(&stripped)
        .arg("--strip-all")
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("does not support --strip-all"));
    assert!(!stripped.exists());
    fs::remove_file(output).unwrap();
    fs::remove_dir(root).unwrap();
}
