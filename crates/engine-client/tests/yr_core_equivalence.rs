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
    sync::{Arc, OnceLock},
};

#[path = "yr_core_equivalence/distribution.rs"]
mod distribution;
#[path = "yr_core_equivalence/econ_entry.rs"]
mod econ_entry;
#[path = "yr_core_equivalence/fields.rs"]
mod fields;
#[path = "yr_core_equivalence/gunners.rs"]
mod gunners;
#[path = "yr_core_equivalence/identity.rs"]
mod identity;
#[path = "yr_core_equivalence/lab_production.rs"]
mod lab_production;
#[path = "yr_core_equivalence/mirage.rs"]
mod mirage;
#[path = "yr_core_equivalence/motion.rs"]
mod motion;
#[path = "yr_core_equivalence/overlays.rs"]
mod overlays;
#[path = "yr_core_equivalence/production.rs"]
mod production;
#[path = "yr_core_equivalence/profile.rs"]
mod profile;
#[path = "yr_core_equivalence/scenario.rs"]
mod scenario;
#[path = "yr_core_equivalence/skirmish.rs"]
mod skirmish;
#[path = "yr_core_equivalence/watch.rs"]
mod watch;

fn pack() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack")
}

struct Exports(PathBuf);

impl Exports {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "yr-core-test-{}-{}",
            process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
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
    // Export each path independently once. Parallel scenarios share immutable rule
    // data, never a temporary directory, simulation, or set of input commands.
    static PACKS: OnceLock<[Compilation; 3]> = OnceLock::new();
    PACKS.get_or_init(compile_inputs).clone()
}

fn compile_inputs() -> [Compilation; 3] {
    compile_directory(&pack())
}
fn compile_directory(dir: &Path) -> [Compilation; 3] {
    let out = Exports::new();

    // A. Resolve the complete human-authored include graph directly.
    let source = RuleSources::read(&dir.join("rules.ini")).unwrap();
    let plain = compile_layers(&source.layers().collect::<Vec<_>>()).unwrap();

    // B. The host's include root is confined to rules/. The library is a sibling.
    let library = out.export(
        "preset",
        &dir.join("yr-core/rules.ini"),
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
    let path = out.export("skirmish", dir, "skirmish.vrules", None);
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
    new_match_with_fog(input, None)
}

fn new_match_with_fog(input: Compilation, fog_mode: Option<engine_schema::FogMode>) -> Sim {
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
    let mut scene = InitialScene {
        fog_mode,
        ..InitialScene::default()
    };
    for (name, x) in [("TileResource_OreField", 4), ("TileResource_GemField", 24)] {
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
        profile::step(&mut self.sims[0], commands);
        for sim in &mut self.sims[1..] {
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
            stage: 0,
            attempt: 0,
            house: sim.owner(id).unwrap(),
            caster: id.into(),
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

#[test]
fn yr_core_ecology_matches_on_all_three_paths() {
    let inputs = inputs();
    let symbols = inputs[0].symbols.clone();
    for input in &inputs {
        for name in ["TIBTRE03", "CAFNCP", "CRATE", "WCRATE", "TREE36"] {
            assert_eq!(
                input.symbols.template(name),
                symbols.template(name),
                "{name}"
            );
        }
    }
    let mut m = Match {
        sims: inputs.map(new_match),
        frame: 0,
    };
    m.sims[1].set_presentation_enabled(true);
    let player = HouseId(0);
    let neutral = HouseId(2);
    m.step(&[
        spawn(&symbols, neutral, "Terrain_NeutralMarker", 31, 31),
        spawn(&symbols, neutral, "CRATE", 6, 4),
        spawn(&symbols, neutral, "CAFNCP", 6, 6),
        spawn(&symbols, neutral, "TIBTRE03", 20, 25),
        spawn(&symbols, player, "MTNK", 5, 6),
        spawn(&symbols, player, "E1", 5, 4),
    ]);
    let find = |s: &Sim, name: &str| {
        s.entities()
            .find(|&id| s.template(id) == symbols.template(name))
    };
    for name in ["CRATE", "CAFNCP", "TIBTRE03"] {
        assert!(find(&m.sims[0], name).is_some(), "{name}");
    }
    let orders = [("E1", 4), ("MTNK", 6)].map(|(name, y)| Command::Move {
        house: player,
        entities: vec![find(&m.sims[0], name).unwrap()],
        target: CellCoord { x: 6, y },
        append: false,
    });
    m.step(&orders);
    m.until(80);
    let sim = &m.sims[0];
    assert!(find(sim, "CRATE").is_none());
    assert_eq!(
        sim.counter(
            ScopeTarget::House(player),
            symbols.counter("Economy_Credits").unwrap()
        ),
        Some(2000)
    );
    assert!(find(sim, "CAFNCP").is_none());
    let mut seeded = false;
    for _ in 0..5000 {
        m.sims[0].visit_tile_resources(|v| {
            if (v.cell.x - 20).abs() <= 1 && (v.cell.y - 25).abs() <= 1 {
                assert_eq!(v.amount, 4);
                seeded = true;
            }
        });
        if seeded {
            break;
        }
        m.step(&[]);
    }
    assert!(seeded);
}

// Only the reference observation supplies ids. No path chooses its own commands.
#[test]
fn yr_core_skirmish_three_independent_inputs_match_frame_by_frame() {
    exercise(inputs());
}

#[path = "yr_core_equivalence/pack_layout.rs"]
mod pack_layout;
#[path = "yr_compiler/mod.rs"]
mod yr_compiler;

fn exercise(inputs: [Compilation; 3]) {
    let symbols = inputs[0].symbols.clone();
    let mut m = Match {
        sims: inputs.map(new_match),
        frame: 0,
    };
    // Exercise observation only on the mounted input. Its hash must still
    // match the other two inputs on every tick, including the power switch.
    m.sims[1].set_presentation_enabled(true);
    m.check();
    let a = HouseId(0);
    let b = HouseId(1);
    let neutral = HouseId(2);
    let money = symbols.counter("Economy_Credits").unwrap();
    let funds = |h| Command::AddCounter {
        target: ScopeTarget::House(h),
        counter: money,
        delta: 10000,
    };
    let cast = |house, caster: engine_sim::EntityId, name: &str| Command::RequestAbility {
        house,
        caster: caster.into(),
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
        spawn(&symbols, neutral, "Terrain_NeutralMarker", 31, 31),
        spawn(&symbols, a, "AMCV", 4, 5),
        spawn(&symbols, b, "SMCV", 25, 5),
        spawn(&symbols, neutral, "CAOILD", 13, 18),
        spawn(&symbols, a, "ENGINEER", 12, 18),
    ]);
    m.step(&[
        cast(a, find(&m, "AMCV"), "AMCV_Deploy"),
        cast(b, find(&m, "SMCV"), "SMCV_Deploy"),
    ]);
    let yard = find(&m, "GACNST");
    let soviet = find(&m, "NACNST");
    assert_eq!(
        m.sims[0].position(yard).unwrap().cell_floor(),
        CellCoord { x: 3, y: 4 }
    );
    let engineer = find(&m, "ENGINEER");
    let oil = find(&m, "CAOILD");
    m.step(&[cast(a, engineer, "Engineer_Capture")]);
    m.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house: a,
        caster: engineer.into(),
        cast: m.sims[0].cast_sessions(engineer)[0].id,
        target: AbilityTarget::Entity(oil),
    }]);
    // Ownership and the award commit only after traversal. Compare each
    // intervening frame across all three independent representations.
    let requested = m.frame;
    assert_eq!(m.sims[0].owner(oil), Some(neutral));
    let mut inside = false;
    while m.sims[0].is_alive(engineer) && m.frame - requested < 64 {
        assert_eq!(m.sims[0].owner(oil), Some(neutral));
        assert_eq!(m.sims[0].counter(ScopeTarget::House(a), money), Some(10000));
        inside |= m.sims[0].position(engineer).unwrap().cell_floor() == CellCoord { x: 13, y: 18 };
        m.step(&[]);
    }
    assert!(inside && !m.sims[0].is_alive(engineer));
    let transit = m.frame - requested;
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
        m.step(&[cast(h, building, "Ability_PlaceBuilding")]);
        m.place(building);
    }
    m.step(&[
        cast(a, yard, "GAWALL_Build"),
        cast(b, soviet, "NAWALL_Build"),
        cast(a, yard, "GAPOWR_Build"),
        cast(b, soviet, "NAPOWR_Build"),
        cast(a, find(&m, "GAPILE"), "E1_Train"),
        cast(b, find(&m, "NAHAND"), "E2_Train"),
    ]);
    m.until(24 + transit);
    let war = find(&m, "HARV");
    // Pin the Soviet worker to the first gem cell.
    let gems = resource(&symbols, "TileResource_GemField");
    m.step(&[Command::Gather {
        house: b,
        entities: vec![war],
        resource: gems,
        target: Some(CellCoord { x: 24, y: 15 }),
    }]);
    m.until(65 + transit);
    let balance = |m: &Match, h, name: &str| {
        m.sims[0]
            .counter(ScopeTarget::House(h), symbols.counter(name).unwrap())
            .unwrap()
    };
    for (h, name, x, power) in [(a, "GAPOWR", 9, 200), (b, "NAPOWR", 19, 150)] {
        assert_eq!(balance(&m, h, "Power_Supply"), 0);
        assert_eq!(balance(&m, h, "Power_Demand"), 60);
        m.step(&[spawn(&symbols, h, name, x, 10)]);
        let plant = find(&m, name);
        m.step(&[cast(h, plant, "Ability_PlaceBuilding")]);
        m.place(plant);
        assert_eq!(balance(&m, h, "Power_Supply"), power);
    }
    let chrono = find(&m, "CMIN");
    m.until(260);
    for (h, name) in [(a, "GAWALL"), (b, "NAWALL")] {
        let wall = find(&m, name);
        m.step(&[cast(h, wall, "Ability_PlaceBuilding")]);
        m.place(wall);
    }
    find(&m, "E2");
    m.step(&[cast(a, find(&m, "E1"), "E1_Deploy")]);
    m.step(&[cast(a, find(&m, "E1_FormDeployed"), "E1_Undeploy")]);
    find(&m, "E1");

    m.step(&[spawn(&symbols, a, "MTNK", 12, 26)]);
    let tank = find(&m, "MTNK");
    let xp = symbols.counter("Rank_Experience").unwrap();
    for (delta, badge) in [(2100, "Rank_Veteran"), (2100, "Rank_Elite")] {
        m.step(&[Command::AddCounter {
            target: ScopeTarget::Entity(tank),
            counter: xp,
            delta,
        }]);
        assert!(m.sims[0].has_tag(ScopeTarget::Entity(tank), symbols.tag(badge).unwrap()));
    }
    let mut docked = None;
    while m.frame < 740 + transit {
        m.step(&[]);
        if m.sims[0].route_delivery(chrono).is_some()
            && m.sims[0].route_service_ticks(chrono).is_some()
            && m.sims[0].counter(
                ScopeTarget::Entity(chrono),
                symbols.counter("Counter_ChronoOre").unwrap(),
            ) == Some(20)
        {
            docked.get_or_insert(m.frame);
        }
    }
    let first = docked.expect("full load must reach the reserved dock before payout");
    assert!(first < 1200);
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
        assert!(balance(&m, h, "Power_Supply") > 0);
    }
    assert_eq!(m.sims[0].owner(chrono), Some(a));
    assert_eq!(m.sims[0].owner(war), Some(b));
    // No payment while travelling back with a full load.
    let cargo = |m: &Match, id, key: &str| {
        m.sims[0]
            .counter(ScopeTarget::Entity(id), symbols.counter(key).unwrap())
            .unwrap()
    };
    assert!(cargo(&m, chrono, "Counter_ChronoOre") < 20);
    assert!(cargo(&m, war, "Counter_WarGem") > 12);
    assert_eq!(
        balance(&m, a, "Economy_Credits"),
        11000 - 800 - 100 - 200 + 7 * 20 + 20 * 25
    );
    assert_eq!(balance(&m, b, "Economy_Credits"), 10000 - 600 - 100 - 100);
    m.step(&[
        cast(a, yard, "GACNST_Repack"),
        cast(b, soviet, "NACNST_Repack"),
    ]);
    find(&m, "AMCV");
    find(&m, "SMCV");
    m.until(750 + transit);
    assert_eq!(
        balance(&m, a, "Economy_Credits"),
        11000 - 800 - 100 - 200 + 7 * 20 + 20 * 25
    );
    m.until(780 + transit);
    assert_eq!(
        balance(&m, a, "Economy_Credits"),
        11000 - 800 - 100 - 200 + 7 * 20 + 20 * 25
    );
    m.until(1150 + transit);
    assert_eq!(cargo(&m, war, "Counter_WarGem"), 40);
    assert!(cargo(&m, chrono, "Counter_ChronoOre") > 0);
    m.until(1520 + transit);
    assert_eq!(
        balance(&m, b, "Economy_Credits"),
        10000 - 600 - 100 - 100 + 40 * 50
    );
    assert_eq!(cargo(&m, war, "Counter_WarGem"), 0);
    // Keep the calibrated economic sequence intact. Only the direct
    // runtime input previews the command before all three submit it.
    let barracks = find(&m, "GAPILE");
    let toggle = symbols.ability("Structure_TogglePower").unwrap();
    assert_eq!(
        m.sims[2].observe_ability_admission(a, barracks, toggle, &mut 4096),
        Ok(false)
    );
    m.check();
    m.step(&[spawn(&symbols, a, "NAPSIS_OnMap", 17, 26)]);
    let radar = find(&m, "NAPSIS_OnMap");
    let load = cargo(&m, radar, "Power_Consumption");
    assert!(load > 0);
    let demand = balance(&m, a, "Power_Demand");
    for expected in [demand - load, demand] {
        assert_eq!(
            m.sims[2].observe_ability_admission(a, radar, toggle, &mut 4096),
            Ok(true)
        );
        m.check();
        m.step(&[cast(a, radar, "Structure_TogglePower")]);
        assert_eq!(balance(&m, a, "Power_Demand"), expected);
    }
    println!(
        "yr-core: {} matching frames, final={:016x}",
        m.frame,
        m.sims[0].state_hash()
    );
}

// Exercise the library with names and values absent from the shipped scenario.
#[test]
fn dispatch_preset_binds_the_same_link_to_the_product_and_its_order() {
    let src = RuleSources::read(&pack().join("yr-core/rules.ini")).unwrap();
    let input = r#"
[Counter:Cargo]
Scope=Entity
Min=0
Max=4
Initial=0
[Filter:Dock]
RequireTags=Port
[Entity:Port]
Abilities=Dispatch
[TileResource:Stock]
Capacity=10
Interval=5
Pulse=Collect
[Event:Collect]
Event=OnCustomSignal(Collect)
Effect=Eff_TransferTileCounter(Stock,Self,Cargo,1,1)
[Event:Unload]
Event=OnCustomSignal(Unload)
Effect=Eff_SetCounter(Self,Cargo,0)
[DataLink:Origin]
OnSourceLost=Detach
[QueueManager:Work]
Capacity=5
ExitOffsets=Offset(1,0)
[Locomotor:Walk]
Mode=Ground
SpeedPerTick=0.0625
[Entity:Carrier]
Locomotor=Walk
Counters=Cargo
Events=Collect,Unload
RouteCycle.Resources=Stock
RouteCycle.Counters=Cargo
RouteCycle.DepotFilter=Dock
RouteCycle.Signal=Unload
RouteCycle.Period=1
RouteCycle.AutoStart=yes
"#;
    let expand = |body: &str| {
        let text = format!("{input}{body}");
        let mut layers = src.layers().collect::<Vec<_>>();
        layers.push(IniLayer {
            name: "dispatch.ini",
            text: &text,
        });
        compile_layers(&layers).unwrap().rules.to_bytes()
    };
    let native = expand(
        "RouteCycle.DepotLink=Origin\n[Ability:Dispatch]\nTriggerMode=Active\nQueueManager=Work\nChargeTime=5\nProductPlacement=Exit\nProduceEntity=Carrier\nDataLink=Origin",
    );
    for entry in [
        "LaunchAircraft.Product=Carrier\nLaunchAircraft.Link=Origin\nLaunchAircraft.Queue=Work\nLaunchAircraft.Frames=5",
        "@Preset=YRLaunchAircraft(Product=Carrier,Link=Origin,Queue=Work,Frames=5)",
    ] {
        assert_eq!(expand(&format!("[Ability:Dispatch]\n{entry}")), native);
    }
    let native = expand(
        "RouteCycle.DepotLink=Carrier_Home\n[DataLink:Carrier_Home]\nOnSourceLost=FollowTransform\nRetainQueue=Work\nReuseDelay=9\n[Ability:Dispatch]\nTriggerMode=Auto\nQueueManager=Work\nChargeTime=1\nProductPlacement=Exit\nProduceEntity=Carrier\nDataLink=Carrier_Home",
    );
    for call in [
        "WorkerPool.Product=Carrier\nWorkerPool.Queue=Work\nWorkerPool.Delay=9",
        "@Preset=YRWorkerPool(Product=Carrier,Queue=Work,Delay=9)",
    ] {
        assert_eq!(expand(&format!("[Ability:Dispatch]\n{call}")), native);
    }
}

#[test]
fn yr_core_sugar_and_explicit_presets_have_the_same_typed_expansion() {
    let src = RuleSources::read(&pack().join("yr-core/rules.ini")).unwrap();
    let layers = src.layers().collect::<Vec<_>>();
    let native = r#"
[Locomotor:Scout]
Mode=Ground
DownhillSpeedFactor=1.2
SpeedPerTick=0.0546875
TurnSpeed=0.025390625
CornerArc=CellArc
CornerArcRadius=0.38
CornerArcCut=0.7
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
[SearchArea:Near]
Radius=3
[Ability:Respond]
TriggerMode=Auto
Cooldown=5
SearchArea=Near
Effects=Eff_DealDamage(Target,10)
[Entity:Post]
Abilities=Respond
Aim.TurnRate=8
Aim.InitialFacing=160
Aim.ReturnRate=0
"#;
    let sugar = r#"
[Locomotor:Scout]
GroundTravel.Speed=5.5
GroundTravel.TurnRate=6.5
[Locomotor:Arc]
BallisticShell.Forward=128
BallisticShell.Left=-32
BallisticShell.Height=64
BallisticShell.Gravity=8
BallisticShell.Pivot=-80
[SearchArea:Near]
Radius=3
[Ability:Respond]
TriggerMode=Auto
Cooldown=5
SearchArea=Near
Effects=Eff_DealDamage(Target,10)
[Entity:Post]
Abilities=Respond
FixedTurret.ROT=8
"#;
    let explicit = r#"
[Locomotor:Scout]
@Preset=YRGroundTravel(Speed=5.5,TurnRate=6.5)
[Locomotor:Arc]
@Preset=YRBallisticShell(Forward=128,Left=-32,Height=64,Gravity=8,Pivot=-80)
[SearchArea:Near]
Radius=3
[Ability:Respond]
TriggerMode=Auto
Cooldown=5
SearchArea=Near
Effects=Eff_DealDamage(Target,10)
[Entity:Post]
Abilities=Respond
@Preset=YRFixedTurret(Rate=8)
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
        "[Entity:Post]\nFixedTurret.ROT=129",
        "[Locomotor:A]\nBallisticShell.Forward=12\nBallisticShell.Height=7\nBallisticShell.Gravity=0",
        "[Ability:Order]\nTrainUnit.Frames=1\nTrainUnit.Queue=Line\nTrainUnit.Cost=1",
        "[Entity:Station]\nPowerGenerator.Refund=200\nPowerGenerator.Supply=2001",
        "[Entity:Truck]\nHarvestOre.Capacity=0",
        "[Locomotor:A]\nGroundTravel.Speed=6\n@Preset=YRGroundTravel(Speed=6,TurnRate=5)",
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
        text: "[Entity:NAHAND]\nProductionFacility.ExitX=4\n",
    });
    let failure = compile_layers(&layers).expect_err("inconsistent shared queue");
    assert!(
        failure.iter().any(|d| d
            .message
            .contains("QueueManager:QueueManager_InfantryQueue")
            && d.message.contains("incompatible")),
        "{failure:?}"
    );
}
