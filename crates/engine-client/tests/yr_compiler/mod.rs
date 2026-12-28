// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_client::app::cncnet::read_pack_rules;
use engine_schema::UiButtonId;
use engine_sim::UiButtonContext;

fn work(name: &str) -> Exports {
    let root = std::env::temp_dir().join(format!("yr-{name}-{}", process::id()));
    fs::create_dir_all(root.join("src")).unwrap();
    Exports(root)
}

fn cli(input: &Path, out: &Path) -> process::Command {
    let mut cmd = process::Command::new(env!("CARGO_BIN_EXE_vera-yr"));
    cmd.args(["build", "--input"])
        .arg(input)
        .arg("--output")
        .arg(out);
    cmd
}
fn expect(cmd: &mut process::Command, ok: bool) -> String {
    let out = cmd.output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr).to_string();
    assert_eq!(out.status.success(), ok, "{cmd:?}: {err}");
    err
}
fn build_pair(root: &Path, src: &Path) -> [Compilation; 2] {
    let result = ["ini", "vrules"].map(|fmt| {
        let path = root.join(fmt);
        expect(cli(src, &path).args(["--strict", "--format", fmt]), true);
        assert_eq!(path.join("rules.ini").exists(), fmt == "ini");
        assert_eq!(path.join("runtime.vrules").exists(), fmt == "vrules");
        read_pack_rules(&path).unwrap()
    });
    assert!(
        export_runtime_rules(&result[0], StripMode::Bindings).unwrap()
            == fs::read(root.join("vrules/runtime.vrules")).unwrap()
    );
    result
}

#[test]
fn empty_differences_preserve_every_binding_and_match_frame_by_frame() {
    let out = work("empty");
    let [ini, runtime] = build_pair(&out.0, &out.0.join("src"));
    let original = read_pack_rules(&pack()).unwrap();
    assert!(
        export_runtime_rules(&original, StripMode::Bindings).unwrap()
            == export_runtime_rules(&ini, StripMode::Bindings).unwrap()
    );
    exercise([original, ini, runtime])
}

#[test]
fn train_both_sides_deploy_capture_sell_and_compare_formats() {
    let out = work("play");
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/vera-yr");
    let [ini, runtime] = build_pair(&out.0, &src);
    let sy = ini.symbols.clone();
    use engine_client::presentation::audio::{AudioConfig, AudioEvent};
    use engine_client::sidebar::{Sidebar, SidebarConfig};
    for (name, compiled) in [("ini", &ini), ("vrules", &runtime)] {
        let symbols = &compiled.symbols;
        let sidebar = Sidebar::new(
            SidebarConfig::compile(
                "sidebar.ini",
                &engine_client::ini::read_bundle(
                    &out.0.join(name).join("sidebar.ini"),
                    1024 * 1024,
                )
                .unwrap(),
                &compiled.rules,
                symbols,
            )
            .unwrap(),
        );
        for (id, group, action) in [
            ("MYTNK", "Panel_Vehicles", "MYTNK_Train"),
            ("RECRUIT", "Panel_Infantry", "RECRUIT_Train"),
            ("TECH", "Panel_Infantry", "TECH_Train"),
            ("GUARD", "Panel_Infantry", "GUARD_Train"),
        ] {
            let button = UiButtonId(
                symbols
                    .iter()
                    .find(|v| v.kind == RuleKind::UiButton && v.name == action)
                    .unwrap()
                    .id,
            );
            let panel = sidebar.panel_id(group).unwrap();
            assert_eq!(
                sidebar.canvas_button_ability(panel, button),
                symbols.ability(action)
            );
            assert_eq!(
                sidebar.canvas_button_output(panel, button),
                Some(symbols.template(id).unwrap().0)
            );
        }
    }
    let generated = fs::read_to_string(out.0.join("ini/rules.ini")).unwrap();
    let deployed = generated
        .split_once("[Entity:GUARD_FormDeployed]")
        .unwrap()
        .1
        .split('[')
        .next()
        .unwrap();
    assert!(
        deployed
            .lines()
            .filter_map(|line| line.strip_prefix("Events="))
            .any(|events| events.split(',').any(|event| event.trim() == "GUARD_Price"))
    );
    let audio = AudioConfig::compile(
        "audio.ini",
        &engine_client::ini::read_bundle(&out.0.join("ini/audio.ini"), 1024 * 1024).unwrap(),
        &sy,
    )
    .unwrap();
    for (id, event, expected) in [
        ("RECRUIT", AudioEvent::Select, Some("igisea")),
        ("RECRUIT", AudioEvent::Move, Some("igimoa")),
        ("GUARD_FormDeployed", AudioEvent::Select, None),
        ("TECH", AudioEvent::Select, None),
        ("MYTNK", AudioEvent::Move, None),
    ] {
        let cue = audio
            .trigger_ui(
                event,
                Some(sy.template(id).unwrap().0),
                0,
                0,
                engine_render_proto::fx::Point { x: 0, y: 0, z: 0 },
            )
            .unwrap();
        if let Some(asset) = expected {
            assert_eq!(audio.sound(cue.sound).unwrap().asset, asset)
        }
    }
    let mut m = Match {
        sims: [ini, runtime].map(new_match),
        frame: 0,
    };
    let a = HouseId(0);
    let b = HouseId(1);
    let find = |m: &Match<2>, name: &str, h: HouseId| {
        let sim = &m.sims[0];
        sim.entities()
            .find(|&e| {
                sim.template(e) == Some(sy.template(name).unwrap()) && sim.owner(e) == Some(h)
            })
            .unwrap_or_else(|| panic!("missing {name} at {}", m.frame))
    };
    let cast = |house, caster: engine_sim::EntityId, name: &str| Command::RequestAbility {
        house,
        caster: caster.into(),
        ability: sy.ability(name).unwrap(),
    };
    let balance = |m: &Match<2>, h, key: &str| {
        m.sims[0]
            .counter(ScopeTarget::House(h), sy.counter(key).unwrap())
            .unwrap()
    };
    let visible = |m: &Match<2>, house, context, key: &str| {
        let button = sy
            .iter()
            .find(|v| v.kind == RuleKind::UiButton && v.name == key)
            .unwrap();
        m.sims[0]
            .observe_ui_button(house, context, UiButtonId(button.id), &mut 1024)
            .unwrap()
            .visible
    };
    m.step(&[a, b].map(|h| Command::AddCounter {
        target: ScopeTarget::House(h),
        counter: sy.counter("Economy_Credits").unwrap(),
        delta: 10000,
    }));
    m.step(&[
        spawn(&sy, a, "GACNST", 0, 4),
        spawn(&sy, b, "NACNST", 27, 4),
    ]);
    for (h, name, x, y) in [
        (a, "GAPOWR", 5, 3),
        (a, "GAPILE", 4, 9),
        (a, "GAWEAP", 9, 11),
        (b, "NAPOWR", 24, 3),
        (b, "NAHAND", 24, 9),
        (b, "NAWEAP", 22, 13),
    ] {
        m.step(&[spawn(&sy, h, name, x, y)]);
        let id = find(&m, name, h);
        m.step(&[cast(h, id, "Ability_PlaceBuilding")]);
        m.place(id);
    }
    assert_eq!(balance(&m, a, "Power_Supply"), 300);
    assert_eq!(balance(&m, a, "Power_Demand"), 35);
    for h in [a, b] {
        for (name, expected) in [
            ("MYTNK_Train", h == b),
            ("RECRUIT_Train", true),
            ("TECH_Train", true),
            ("GUARD_Train", h == a),
        ] {
            assert_eq!(
                visible(&m, h, UiButtonContext::House, name),
                expected,
                "{name}"
            );
        }
    }
    let barracks = find(&m, "GAPILE", a);
    m.step(&[
        cast(a, find(&m, "GAWEAP", a), "MYTNK_Train"),
        cast(b, find(&m, "NAWEAP", b), "MYTNK_Train"),
        cast(a, barracks, "GUARD_Train"),
        cast(b, find(&m, "NAHAND", b), "RECRUIT_Train"),
    ]);
    m.until(180);
    let guard = find(&m, "GUARD", a);
    find(&m, "RECRUIT", b);
    assert_eq!(balance(&m, a, "Economy_Credits"), 9800);
    assert!(visible(
        &m,
        a,
        UiButtonContext::Entity(guard),
        "GUARD_Deploy"
    ));
    m.step(&[
        cast(a, guard, "GUARD_Deploy"),
        cast(a, barracks, "TECH_Train"),
    ]);
    m.step(&[cast(a, find(&m, "GUARD_FormDeployed", a), "GUARD_Undeploy")]);
    find(&m, "GUARD", a);
    m.until(360);
    let engineer = find(&m, "TECH", a);
    for name in ["Engineer_Capture", "Engineer_Repair"] {
        assert!(visible(&m, a, UiButtonContext::Entity(engineer), name))
    }
    let cell = m.sims[0].position(engineer).unwrap().cell_floor();
    let neutral = HouseId(2);
    m.step(&[
        spawn(&sy, neutral, "CAOILD", cell.x + 1, cell.y),
        cast(a, engineer, "Engineer_Capture"),
    ]);
    let oil = find(&m, "CAOILD", neutral);
    m.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: a,
        caster: engineer.into(),
        cast: m.sims[0].cast_sessions(engineer)[0].id,
        target: AbilityTarget::Entity(oil),
    }]);
    assert!(m.sims[0].is_alive(engineer));
    for _ in 0..64 {
        if !m.sims[0].is_alive(engineer) {
            break;
        }
        m.step(&[]);
    }
    assert!(!m.sims[0].is_alive(engineer));
    assert_eq!(m.sims[0].owner(oil), Some(a));
    let money = balance(&m, a, "Economy_Credits");
    m.step(&[cast(a, find(&m, "GAPOWR", a), "Structure_Sell")]);
    assert_eq!(balance(&m, a, "Economy_Credits"), money + 500);
    assert_eq!(balance(&m, a, "Power_Supply"), 0);
    m.until(750);
    m.until(1200);
    let clone = find(&m, "MYTNK", b);
    assert_eq!(
        m.sims[0].counter(
            ScopeTarget::Entity(clone),
            sy.counter("Economy_StandardPrice").unwrap()
        ),
        Some(1200)
    );
    assert_eq!(balance(&m, b, "Economy_Credits"), 8700);
    let production = fs::read_to_string(out.0.join("ini/rules/production.ini")).unwrap();
    assert!(production.contains("BuildStructure.Cost=1000\nBuildStructure.Frames=594"));
    assert!(production.contains("TrainUnit.Cost=850\nTrainUnit.Frames=756"));
}

#[test]
fn diagnostics_strict_patches_and_safe_replacement() {
    let out = work("report");
    let src = out.0.join("src");
    let dest = out.0.join("pack");
    let input = src.join("rulesmd.ini");
    fs::write(&input,"\u{feff}[mtNk]\nsTrength=43\nStrength=450 ; note\nUnhandled=yes\n[InfantryTypes]\n+=Ghost\n[Ghost]\nImage=Unknown\n[AMCV]\nSpeed=6\nROT=9").unwrap();
    fs::create_dir(src.join("atomic")).unwrap();
    fs::write(
        src.join("atomic/rules.ini"),
        "[Entity:MTNK]\nVitality.MaxHP=520",
    )
    .unwrap();
    fs::create_dir(src.join("assets")).unwrap();
    fs::write(src.join("assets/custom.wav"), b"test").unwrap();
    expect(&mut cli(&src, &dest), true);
    let snapshot = fs::read(dest.join("report.json")).unwrap();
    let report: serde_json::Value = serde_json::from_slice(&snapshot).unwrap();
    assert!(report["warnings"].as_u64().unwrap() >= 2);
    for status in ["warning", "override", "overridden"] {
        assert!(
            report["entries"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["status"] == status)
        );
    }
    let rules = fs::read_to_string(dest.join("rules/combat.ini")).unwrap();
    assert!(rules.contains("Vitality.MaxHP=520"));
    let yards = fs::read_to_string(dest.join("rules/yards.ini")).unwrap();
    assert!(yards.contains("Locomotor=AMCV_Movement"));
    assert!(yards.contains("Locomotor=Motion_Track"));
    assert_eq!(fs::read(dest.join("assets/custom.wav")).unwrap(), b"test");
    expect(cli(&src, &dest).arg("--strict"), false);
    expect(&mut cli(&src, &src.join("out")), false);
    fs::write(&input, [0xff, 0xfe, 0x41, 0x00]).unwrap();
    assert!(expect(&mut cli(&src, &dest), false).contains("UTF-8"));
    for bad in [
        "[MTNK]\nCost=-2",
        "[E1]\nVoiceMove=Missing",
        "[VehicleTypes]\n+=A\n+=a\n[A]\nImage=GTNK",
        "[MTNK]\nArmor=Missing",
    ] {
        fs::write(&input, bad).unwrap();
        expect(&mut cli(&src, &dest), false);
        assert_eq!(fs::read(dest.join("report.json")).unwrap(), snapshot);
    }
    fs::write(&input, "[MTNK]\nCost=400").unwrap();
    fs::write(src.join("atomic/rules.ini"), "[Entity:MTNK]\nUnknown=bad").unwrap();
    expect(&mut cli(&src, &dest), false);
    fs::remove_file(src.join("atomic/rules.ini")).unwrap();
    expect(cli(&src, &dest).args(["--format", "vrules"]), true);
    assert!(!dest.join("rules.ini").exists());
    fs::write(dest.join("notes"), "user").unwrap();
    expect(&mut cli(&src, &dest), false);
    assert_eq!(fs::read_to_string(dest.join("notes")).unwrap(), "user");
}

#[test]
fn ambiguous_base_does_not_pick_first_or_modify_sources() {
    let out = work("ambiguous");
    let src = out.0.join("src");
    let base = out.0.join("base");
    let dest = out.0.join("pack");
    expect(&mut cli(&src, &base), true);
    let art = base.join("visuals/units/vehicles.ini");
    let contents = fs::read_to_string(&art)
        .unwrap()
        .replace("Image=htnk.vxl", "Image=gtnk.vxl");
    fs::write(&art, &contents).unwrap();
    let entry = fs::read(base.join("rules.ini")).unwrap();
    let diff = "[VehicleTypes]\n+=X\n[X]\nImage=GTNK\n[MTNK]\nCost=900";
    fs::write(src.join("rulesmd.ini"), diff).unwrap();
    let mut check = process::Command::new(env!("CARGO_BIN_EXE_vera-yr"));
    check
        .args(["check", "--input"])
        .arg(&src)
        .arg("--base")
        .arg(&base);
    assert!(expect(&mut check, true).contains("ambiguous"));
    assert!(!dest.exists());
    expect(cli(&src, &dest).arg("--base").arg(&base), true);
    assert!(
        read_pack_rules(&dest)
            .unwrap()
            .symbols
            .template("X")
            .is_none()
    );
    assert_eq!(fs::read(base.join("rules.ini")).unwrap(), entry);
    assert_eq!(fs::read_to_string(&art).unwrap(), contents);
    assert_eq!(fs::read_to_string(src.join("rulesmd.ini")).unwrap(), diff);
}
#[test]
#[ignore = "requires local original game assets"]
fn retail_generated_packs_start_on_the_alamo() {
    use engine_assets::ArchiveSource;
    use engine_client::app::{cncnet, retail};
    let out = work("map");
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/vera-yr");
    let input = out.0.join("src");
    for file in ["rulesmd.ini", "artmd.ini", "soundmd.ini"] {
        fs::copy(src.join(file), input.join(file)).unwrap();
    }
    fs::create_dir(input.join("assets")).unwrap();
    fs::write(input.join("assets/Local.bin"), b"pack file").unwrap();
    let source = retail::open_visual_sources(&root).unwrap();
    let mix = source
        .read("multimd.mix", 1024 * 1024 * 1024)
        .unwrap()
        .unwrap();
    let map = engine_assets::mix_archive::MixArchive::from_shared(mix)
        .unwrap()
        .read("xmp29u2.map", 16 * 1024 * 1024)
        .unwrap()
        .unwrap();
    for (side, format) in [(0, "ini"), (8, "vrules")] {
        let pack = out.0.join(format);
        expect(
            cli(&input, &pack)
                .args(["--format", format, "--strict", "--assets"])
                .arg(&root),
            true,
        );
        let config = cncnet::parse(
            &format!("[Settings]\nSide={side}\nBases=Yes\nUnitCount=0\n"),
            "",
        )
        .unwrap();
        let (_, mut session, art) =
            cncnet::load_session_with_art_from_inputs(&root, config, &map, Some(&pack)).unwrap();
        for _ in 0..90 {
            session.step(None).unwrap()
        }
        assert!(session.progress().live > 0);
        assert_eq!(
            &*art.source().read("local.bin", 128).unwrap().unwrap(),
            b"pack file"
        );
        let mut source = art.shared_source();
        let filename = "cameo.pal";
        let original = source
            .cameo_source()
            .unwrap()
            .read(filename, 768)
            .unwrap()
            .unwrap();
        fs::create_dir_all(out.0.join("override/assets")).unwrap();
        fs::write(out.0.join("override/assets/CAMEO.PAL"), b"local").unwrap();
        source.mount_pack(&out.0.join("override")).unwrap();
        assert_eq!(
            &*source
                .cameo_source()
                .unwrap()
                .read(filename, 768)
                .unwrap()
                .unwrap(),
            b"local"
        );
        assert_eq!(
            &*art
                .cameo_source()
                .unwrap()
                .read(filename, 768)
                .unwrap()
                .unwrap(),
            &*original
        );
    }
}

#[test]
fn dual_vehicle_production_native_media_and_power_limits() {
    let out = work("matrix");
    let src = out.0.join("src");
    let path = out.0.join("pack");
    fs::write(src.join("rulesmd.ini"),"[VehicleTypes]\n+=NEWCAR\n[NEWCAR]\nImage=htk\nOwner=Americans,Arabs\nUIName=Name:HTK\n[NAWEAP]\nPower=-150\n[GAWALL]\nCost=250\nArmor=wood\nStrength=123\n[E1]\nROT=3\n[GAPOWR]\nPower=0\n[GAPILE]\nPower=0").unwrap();
    let native = src.join("atomic");
    fs::create_dir(&native).unwrap();
    fs::write(native.join("visuals.ini"), "[Visual:NEWCAR]\nFirePivot=-40").unwrap();
    fs::write(
        native.join("sidebar.ini"),
        "[Button:NEWCAR_Train]\nLabel=Override",
    )
    .unwrap();
    fs::write(native.join("audio.ini"), "[Sound:GISelect]\nDuration=42").unwrap();
    fs::write(
        native.join("ui-layout.ini"),
        "[UiLayouts]\nDefault=HUD_Soviet",
    )
    .unwrap();
    expect(cli(&src, &path).arg("--strict"), true);
    for (file, key) in [
        ("visuals.ini", "FirePivot=-40"),
        ("sidebar.ini", "Label=Override"),
        ("audio.ini", "Duration=42"),
        ("ui-layout.ini", "Default=HUD_Soviet"),
        ("rules/buildings.ini", "ProductionFacility.Demand=150"),
        ("rules/buildings.ini", "PowerGenerator.Supply=0"),
        ("rules/buildings.ini", "BarrierSegment.Strength=123"),
    ] {
        assert!(
            engine_client::ini::read_bundle(&path.join(file), 1024 * 1024)
                .unwrap()
                .contains(key),
            "{key}"
        );
    }
    let buildings = fs::read_to_string(path.join("rules/buildings.ini")).unwrap();
    assert_eq!(buildings.matches("NEWCAR_Train").count(), 2);
    fs::write(
        src.join("rulesmd.ini"),
        "[VehicleTypes]\n+=MTNK\n[MTNK]\nImage=HTNK",
    )
    .unwrap();
    expect(&mut cli(&src, &path), false);
}

#[test]
fn service_countries_survive_both_outputs_and_reject_unsupported_remaps() {
    let root = work("countries");
    let src = root.0.join("src");
    let path = src.join("rulesmd.ini");
    fs::write(
        &path,
        "[ORCA]
ForbiddenHouses=Alliance
ROT=3
[BEAG]
RequiredHouses=Alliance
Cost=1300
",
    )
    .unwrap();
    let [ini, bin] = build_pair(&root.0, &src);
    let generated =
        engine_client::ini::read_bundle(&root.0.join("ini/rules.ini"), 1024 * 1024).unwrap();
    let aircraft = generated
        .split_once("[Ability:BEAG_Train]")
        .unwrap()
        .1
        .split('[')
        .next()
        .unwrap();
    assert!(
        aircraft
            .lines()
            .any(|line| line == "TrainSupportUnit.Cost=1300")
    );
    assert!(
        aircraft
            .lines()
            .any(|line| line == "TrainSupportUnit.Frames=810")
    );
    let reference = read_pack_rules(&pack()).unwrap();
    for name in ["BEAG_Train", "ORCA_Train"] {
        let idx = reference.symbols.ability(name).unwrap().0 as usize;
        let conditions = &reference.rules.abilities[idx].start_conditions;
        assert!(!conditions.is_empty());
        for c in [&ini, &bin] {
            assert_eq!(
                &c.rules.abilities[c.symbols.ability(name).unwrap().0 as usize].start_conditions,
                conditions
            );
        }
    }
    fs::write(
        path,
        "[BEAG]
RequiredHouses=Americans
",
    )
    .unwrap();
    assert!(expect(&mut cli(&src, &root.0.join("bad")), false).contains("country restriction"));
}
