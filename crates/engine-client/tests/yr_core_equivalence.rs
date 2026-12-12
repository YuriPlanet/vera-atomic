// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Exercise the real launch inputs without retail assets, desktop features or a shared Rules object.
#![cfg(feature = "app")]

use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_schema::{
    Compilation, IniLayer, RuleKind, RuleSources, Symbols, TileResourceId, compile_layers,
    vrules::{
        StripMode, compile_with_preset_packs, export_runtime_rules, read_preset_pack,
        read_runtime_rules,
    },
};
use engine_sim::{
    AbilityTarget, Command, EntityId, HouseId, HouseSetup, InitialScene, InitialTileResource,
    Position, ScopeTarget, Sim,
};
use std::{
    fs,
    path::{Path, PathBuf},
    process,
    sync::Arc,
};

fn pack() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack")
}

struct Exports(PathBuf);

impl Exports {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("yr-core-test-{}", process::id()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn export(&self, kind: &str, source: &Path, name: &str, preset: Option<&Path>) -> PathBuf {
        let dest = self.0.join(name);
        let mut cmd = process::Command::new(env!("CARGO_BIN_EXE_vera-headless"));
        cmd.current_dir(&self.0)
            .args(["export", kind])
            .arg(source)
            .arg(&dest);
        if let Some(preset) = preset {
            cmd.arg("--presets").arg(preset);
        }
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "{kind}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        dest
    }
}
impl Drop for Exports {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn inputs() -> [Compilation; 3] {
    let dir = pack();
    let out = Exports::new();

    // A. Resolve the complete human-authored include graph directly.
    let source = RuleSources::read(&dir.join("rules.ini")).unwrap();
    let plain = compile_layers(&source.layers().collect::<Vec<_>>()).unwrap();

    // B. The host's include root is confined to rules/. The library is a sibling.
    let library = out.export(
        "preset",
        &dir.join("yr-core/library.ini"),
        "yr-core.vrules",
        None,
    );
    let preset_bytes = fs::read(&library).unwrap();
    assert!(read_runtime_rules(&preset_bytes).is_err());
    let preset = read_preset_pack(&preset_bytes).unwrap();
    let host_dir = dir.join("rules");
    let host = RuleSources::read(&host_dir.join("rules.ini")).unwrap();
    let layers = host.layers().collect::<Vec<_>>();
    assert!(
        compile_layers(&layers).is_err(),
        "host silently includes its own library"
    );
    let mounted = compile_with_preset_packs(&[preset], &layers).unwrap();

    // C. A separate process compiles the complete pack again. Only its bytes enter this loader.
    let path = out.export("skirmish", &dir, "skirmish.vrules", None);
    let bytes = fs::read(path).unwrap();
    let direct = read_runtime_rules(&bytes).unwrap();
    assert!(read_preset_pack(&bytes).is_err());

    // Compare the CLI distribution form for B too, including every published binding.
    let path = out.export("skirmish", &host_dir, "mounted.vrules", Some(&library));
    assert!(
        fs::read(path).unwrap() == bytes,
        "mounted CLI output changed"
    );
    for (name, compiled) in [("plaintext", &plain), ("mounted", &mounted)] {
        assert_eq!(
            compiled.rules.fingerprint(),
            direct.rules.fingerprint(),
            "{name}"
        );
        assert!(
            compiled.rules.to_bytes() == direct.rules.to_bytes(),
            "{name} rule bytes"
        );
        assert!(
            export_runtime_rules(compiled, StripMode::Bindings).unwrap() == bytes,
            "{name} bindings"
        );
    }
    [plain, mounted, direct]
}

fn resource(symbols: &Symbols, name: &str) -> TileResourceId {
    TileResourceId(
        symbols
            .iter()
            .find(|s| s.kind == RuleKind::TileResource && s.name == name)
            .unwrap()
            .id,
    )
}

fn new_match(input: Compilation) -> Sim {
    let ground = TerrainCell {
        ramp: 0,
        land_type: 0,
        height: 0,
        blocked: false,
        edges: 15,
    };
    let cells = (0..32)
        .flat_map(|y| (0..32).map(move |x| (CellCoord { x, y }, ground)))
        .collect();
    let map = Arc::new(StaticMap::from_cells(cells).unwrap());
    let houses = [0, 5, 9]
        .map(|side| HouseSetup {
            side,
            alliance: side,
        })
        .to_vec();
    let mut scene = InitialScene::default();
    for (name, x) in [("OreField", 4), ("GemField", 24)] {
        let id = resource(&input.symbols, name);
        for y in 15..19 {
            scene.resources.push(InitialTileResource {
                cell: CellCoord { x, y },
                resource: id,
                amount: 12,
            });
        }
    }
    Sim::try_start_on_map(input.rules, houses, map, &scene, &[]).unwrap()
}

struct Match<const N: usize = 3> {
    sims: [Sim; N],
    frame: usize,
}

impl<const N: usize> Match<N> {
    fn check(&self) {
        let first = self.sims[0].state_hash();
        for (path, sim) in self.sims.iter().enumerate().skip(1) {
            assert_eq!(
                first,
                sim.state_hash(),
                "{path} diverged on frame {}",
                self.frame
            );
        }
    }

    fn step(&mut self, commands: &[Command]) {
        for sim in &mut self.sims {
            sim.step(commands).unwrap();
        }
        self.frame += 1;
        self.check();
    }

    fn until(&mut self, frame: usize) {
        while self.frame < frame {
            self.step(&[]);
        }
    }

    fn place(&mut self, id: EntityId) {
        let sim = &self.sims[0];
        self.step(&[Command::SelectAbilityTarget {
            house: sim.owner(id).unwrap(),
            caster: id,
            cast: sim.cast_sessions(id)[0].id,
            target: AbilityTarget::Cell(sim.position(id).unwrap().cell_floor()),
        }]);
    }
}

fn spawn(symbols: &Symbols, house: HouseId, name: &str, x: i32, y: i32) -> Command {
    let center = |v: i32| SimFixed::from_bits((i64::from(v) << 32) + (1 << 31));
    Command::Spawn {
        house,
        template: symbols.template(name).unwrap(),
        position: Position {
            x: center(x),
            y: center(y),
        },
    }
}

// Only the reference observation supplies ids. No path chooses its own commands.
#[test]
fn yr_core_skirmish_three_independent_inputs_match_frame_by_frame() {
    exercise(inputs());
}

#[path = "yr_compiler/mod.rs"]
mod yr_compiler;

fn exercise(inputs: [Compilation; 3]) {
    let symbols = inputs[0].symbols.clone();
    let mut m = Match {
        sims: inputs.map(new_match),
        frame: 0,
    };
    m.check();
    let a = HouseId(0);
    let b = HouseId(1);
    let neutral = HouseId(2);
    let money = symbols.counter("Money").unwrap();
    let funds = |h| Command::AddCounter {
        target: ScopeTarget::House(h),
        counter: money,
        delta: 10000,
    };
    let cast = |house, caster, name: &str| Command::RequestAbility {
        house,
        caster,
        ability: symbols.ability(name).unwrap(),
    };
    let find = |m: &Match, name: &str| {
        let template = symbols.template(name).unwrap();
        m.sims[0]
            .entities()
            .find(|&id| m.sims[0].template(id) == Some(template))
            .unwrap_or_else(|| panic!("missing {name} at frame {}", m.frame))
    };
    m.step(&[
        funds(a),
        funds(b),
        spawn(&symbols, neutral, "NeutralMarker", 31, 31),
        spawn(&symbols, a, "AMCV", 4, 5),
        spawn(&symbols, b, "SMCV", 25, 5),
        spawn(&symbols, neutral, "CAOILD", 13, 18),
        spawn(&symbols, a, "ENGINEER", 12, 18),
    ]);
    m.step(&[
        cast(a, find(&m, "AMCV"), "Deploy"),
        cast(b, find(&m, "SMCV"), "DeploySoviet"),
    ]);
    let yard = find(&m, "GACNST");
    let soviet = find(&m, "NACNST");
    assert_eq!(
        m.sims[0].position(yard).unwrap().cell_floor(),
        CellCoord { x: 3, y: 4 }
    );
    let engineer = find(&m, "ENGINEER");
    let oil = find(&m, "CAOILD");
    m.step(&[cast(a, engineer, "CaptureBuilding")]);
    m.step(&[Command::SelectAbilityTarget {
        house: a,
        caster: engineer,
        cast: m.sims[0].cast_sessions(engineer)[0].id,
        target: AbilityTarget::Entity(oil),
    }]);
    assert_eq!(m.sims[0].owner(oil), Some(a));
    assert_eq!(m.sims[0].counter(ScopeTarget::House(a), money), Some(11000));

    // Start production in a deficit. Restore power while both house queues run.
    for (h, name, x, y) in [
        (a, "GAPILE", 9, 4),
        (b, "NAHAND", 20, 4),
        (a, "GAREFN", 4, 10),
        (b, "NAREFN", 24, 10),
    ] {
        m.step(&[spawn(&symbols, h, name, x, y)]);
        let building = find(&m, name);
        m.step(&[cast(h, building, "PlaceBuilding")]);
        m.place(building);
    }
    m.step(&[
        cast(a, yard, "BuildGAWALL"),
        cast(b, soviet, "BuildNAWALL"),
        cast(a, yard, "BuildGAPOWR"),
        cast(b, soviet, "BuildNAPOWR"),
        cast(a, find(&m, "GAPILE"), "TrainGI"),
        cast(b, find(&m, "NAHAND"), "TrainE2"),
    ]);
    m.until(24);
    let war = find(&m, "HARV");
    // Pin the Soviet worker to the first gem cell.
    let gems = resource(&symbols, "GemField");
    m.step(&[Command::Gather {
        house: b,
        entities: vec![war],
        resource: gems,
        target: Some(CellCoord { x: 24, y: 15 }),
    }]);
    m.until(65);
    let balance = |m: &Match, h, name: &str| {
        m.sims[0]
            .counter(ScopeTarget::House(h), symbols.counter(name).unwrap())
            .unwrap()
    };
    for (h, name, x, power) in [(a, "GAPOWR", 9, 200), (b, "NAPOWR", 19, 150)] {
        assert_eq!(balance(&m, h, "PowerSupply"), 0);
        assert_eq!(balance(&m, h, "PowerDemand"), 60);
        m.step(&[spawn(&symbols, h, name, x, 10)]);
        let plant = find(&m, name);
        m.step(&[cast(h, plant, "PlaceBuilding")]);
        m.place(plant);
        assert_eq!(balance(&m, h, "PowerSupply"), power);
    }
    let chrono = find(&m, "CMIN");
    m.until(260);
    for (h, name) in [(a, "GAWALL"), (b, "NAWALL")] {
        let wall = find(&m, name);
        m.step(&[cast(h, wall, "PlaceBuilding")]);
        m.place(wall);
    }
    find(&m, "E2");
    m.step(&[cast(a, find(&m, "GI"), "GIDeploy")]);
    m.step(&[cast(a, find(&m, "GI_Deployed"), "GIUndeploy")]);
    find(&m, "GI");

    m.step(&[spawn(&symbols, a, "GTNK", 12, 26)]);
    let tank = find(&m, "GTNK");
    let xp = symbols.counter("CombatXP").unwrap();
    for (delta, badge) in [(2100, "Veteran"), (2100, "Elite")] {
        m.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(tank),
            counter: xp,
            delta,
        }]);
        assert!(m.sims[0].has_tag(ScopeTarget::Entity(tank), symbols.tag(badge).unwrap()));
    }
    let mut docked = None;
    while m.frame < 700 {
        m.step(&[]);
        if m.sims[0].route_delivery(chrono).is_some()
            && m.sims[0].route_service_ticks(chrono).is_some()
            && m.sims[0].counter(
                ScopeTarget::Entity(chrono),
                symbols.counter("ChronoOre").unwrap(),
            ) == Some(20)
        {
            docked.get_or_insert(m.frame);
        }
    }
    let first = docked.expect("full load must reach the reserved dock before payout");
    assert!(first < 700);
    for (h, name) in [(a, "GAPOWR"), (b, "NAPOWR")] {
        let template = symbols.template(name).unwrap();
        assert_eq!(
            m.sims[0]
                .entities()
                .filter(|&id| m.sims[0].template(id) == Some(template))
                .count(),
            2,
            "{name} production"
        );
        assert!(balance(&m, h, "PowerSupply") > 0);
    }
    assert_eq!(m.sims[0].owner(chrono), Some(a));
    assert_eq!(m.sims[0].owner(war), Some(b));
    // No payment while travelling back with a full load.
    let cargo = |m: &Match, id, key: &str| {
        m.sims[0]
            .counter(ScopeTarget::Entity(id), symbols.counter(key).unwrap())
            .unwrap()
    };
    assert!(cargo(&m, chrono, "ChronoOre") < 20);
    assert!(cargo(&m, war, "WarGem") > 12);
    assert_eq!(
        balance(&m, a, "Money"),
        11000 - 800 - 100 - 200 + 6 * 20 + 20 * 25
    );
    assert_eq!(balance(&m, b, "Money"), 10000 - 600 - 100 - 100);
    m.step(&[
        cast(a, yard, "RepackAllied"),
        cast(b, soviet, "RepackSoviet"),
    ]);
    find(&m, "AMCV");
    find(&m, "SMCV");
    m.until(750);
    assert_eq!(
        balance(&m, a, "Money"),
        11000 - 800 - 100 - 200 + 7 * 20 + 20 * 25
    );
    m.until(780);
    assert_eq!(
        balance(&m, a, "Money"),
        11000 - 800 - 100 - 200 + 7 * 20 + 20 * 25
    );
    m.until(1100);
    assert_eq!(cargo(&m, war, "WarGem"), 40);
    assert!(cargo(&m, chrono, "ChronoOre") > 0);
    m.until(1300);
    assert_eq!(balance(&m, b, "Money"), 10000 - 600 - 100 - 100 + 40 * 50);
    assert_eq!(cargo(&m, war, "WarGem"), 0);
    println!(
        "yr-core: {} matching frames, final={:016x}",
        m.frame,
        m.sims[0].state_hash()
    );
}

// Exercise the library with names and values absent from the shipped scenario.
#[test]
fn yr_core_sugar_and_explicit_presets_have_the_same_typed_expansion() {
    let src = RuleSources::read(&pack().join("yr-core/library.ini")).unwrap();
    let layers = src.layers().collect::<Vec<_>>();
    let native = r#"
[Locomotor:Scout]
Mode=Ground
Speed=5.5
TurnRate=6.5
CornerArc=CellArc
CornerArcRadius=0.38
MoveWhileTurningAngle=0
CornerSpeedFactor=0.95
[Locomotor:Arc]
Mode=Ballistic
InitialAim=Ballistic
Gravity=0.03125
TerrainStep=4
ArcTimeScale=0.70
LeadFactor=1
LaunchPivot=-0.3125
LaunchOffset=Vector3(0.5,-0.125,0.25)
BlockedByTerrain=yes
"#;
    let sugar = r#"
[Locomotor:Scout]
Drive.Speed=5.5
Drive.TurnRate=6.5
[Locomotor:Arc]
Cannon.Forward=128
Cannon.Left=-32
Cannon.Height=64
Cannon.Gravity=8
Cannon.Pivot=-80
"#;
    let explicit = r#"
[Locomotor:Scout]
@Preset=YRDrive(Speed=5.5,TurnRate=6.5)
[Locomotor:Arc]
@Preset=YRCannon(Forward=128,Left=-32,Height=64,Gravity=8,Pivot=-80)
"#;
    let compile = |text: &str| {
        let mut all = layers.clone();
        all.push(IniLayer {
            name: "sample.ini",
            text,
        });
        compile_layers(&all)
    };
    let reference = compile(native).unwrap().rules.to_bytes();
    for text in [sugar, explicit] {
        assert_eq!(compile(text).unwrap().rules.to_bytes(), reference);
    }
    for bad in [
        "[Locomotor:A]\nCannon.Forward=12\nCannon.Height=7\nCannon.Gravity=0",
        "[Ability:Order]\nTrain.Frames=1\nTrain.Queue=Line\nTrain.Cost=1",
        "[Entity:Station]\nPlant.Refund=200\nPlant.Supply=201",
        "[Entity:Truck]\nMiner.Capacity=0",
        "[Locomotor:A]\nDrive.Speed=6\n@Preset=YRDrive(Speed=6,TurnRate=5)",
    ] {
        let diagnostics = compile(bad).expect_err("invalid preset must fail");
        assert!(
            diagnostics.iter().any(|e| e.source == "sample.ini"
                && e.line > 0
                && (e.message.contains("argument") || e.message.contains("cannot combine"))),
            "{diagnostics:?}"
        );
    }
}

#[test]
fn yr_core_shared_factory_lines_reject_conflicting_exit_geometry() {
    let input = RuleSources::read(&pack().join("rules.ini")).unwrap();
    let mut layers = input.layers().collect::<Vec<_>>();
    layers.push(IniLayer {
        name: "patch.ini",
        text: "[Entity:NAHAND]\nFactory.ExitX=4\n",
    });
    let failure = compile_layers(&layers).expect_err("inconsistent shared queue");
    assert!(
        failure
            .iter()
            .any(|d| d.message.contains("QueueManager:InfantryQueue")
                && d.message.contains("incompatible")),
        "{failure:?}"
    );
}
