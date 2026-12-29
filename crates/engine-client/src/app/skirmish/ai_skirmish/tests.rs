// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::match_observation::MatchObservation;
use super::*;
use crate::app::session::compile_scenario_rules;
use crate::session::SessionHost;
use engine_map::CellCoord;
use engine_net::ReplayError;
use engine_schema::{EventKind, QueueManagerId, RuleKind, TagId, TileResourceId};
use engine_sim::{AbilityTarget, Command, PresentationEvent, ScopeTarget, UiQueueRef};

fn preset(file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/classic-rules")
        .join(file)
}

#[test]
fn classic_optional_visuals_compile_against_classic_rules() {
    let layer = RuleLayerFile::read(&preset("rules.ini")).unwrap();
    let compiled = compile_scenario_rules(Some(&layer)).unwrap();
    let path = preset("visuals.ini");
    let text = std::fs::read_to_string(&path).unwrap();
    let config = crate::visuals::VisualConfig::compile(
        &path.to_string_lossy(),
        &text,
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    for name in ["OreField", "GemField"] {
        let id = compiled
            .symbols
            .iter()
            .find(|s| s.kind == RuleKind::TileResource && s.name == name)
            .unwrap()
            .id;
        assert!(config.resource_definition(id).is_some());
    }
}

#[test]
fn retail_capture_layer_preserves_infantry_abilities_and_visual_bindings() {
    let layer = RuleLayerFile::read(&preset("retail-rules.ini")).unwrap();
    let compiled = compile_scenario_rules(Some(&layer)).unwrap();
    let infantry = compiled.symbols.template("Infantry").unwrap();
    let expected = ["InfantryFire", "Treat", "RetailCapture"]
        .map(|name| compiled.symbols.ability(name).unwrap());
    assert_eq!(
        compiled.rules.entities[infantry.0 as usize].abilities,
        expected
    );

    let visuals = std::fs::read_to_string(preset("visuals.ini")).unwrap();
    crate::visuals::VisualConfig::compile(
        "visuals.ini",
        &visuals,
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
}

#[test]
#[ignore = "reads the installed retail archives from VERA_ASSET_ROOT"]
fn retail_classic_retail_resources_and_cameo_assets_decode_headlessly() {
    use crate::app::retail::{open_cameo_sources, open_visual_sources};
    use crate::visuals::{AssetLimits, VisualAssets, VisualConfig};
    use engine_assets::{ArchiveSource, pal_file::Palette, shp_file::ShpFile};

    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").expect("retail asset directory"));
    let source = open_visual_sources(&root).unwrap();
    let layer = RuleLayerFile::read(&preset("retail-rules.ini")).unwrap();
    let compiled = crate::app::session::compile_scenario_rules(Some(&layer)).unwrap();
    let ini = std::fs::read_to_string(preset("visuals.ini")).unwrap();
    let config =
        VisualConfig::compile("visuals.ini", &ini, &compiled.rules, &compiled.symbols).unwrap();
    let mut assets = VisualAssets::load(&config, &source, AssetLimits::default()).unwrap();
    let palette = Palette::from_bytes(
        &source
            .read("unittem.pal", 768)
            .unwrap()
            .expect("unit palette"),
    )
    .unwrap();
    for (template, image) in [
        ("RetailTIBTRE01", "tibtre01.tem"),
        ("RetailTIBTRE02", "tibtre02.tem"),
    ] {
        let id = compiled.symbols.template(template).unwrap().0;
        let visual = config
            .definition(id)
            .expect("configured mineral source visual");
        assert_eq!((visual.idle.frames, visual.shadow), (11, true));
        assert!(
            assets.has_template(id),
            "optional source art must resolve in the installation"
        );
        let bytes = source
            .read(image, 4 * 1024 * 1024)
            .unwrap()
            .expect("mineral source SHP");
        let shp = ShpFile::from_bytes_bounded(&bytes, 1024 * 1024).unwrap();
        assert_eq!((shp.width, shp.height, shp.frames.len()), (84, 56, 22));
        for frame in [0, 10, 11, 21] {
            assert!(
                shp.frame_to_rgba(frame, &palette)
                    .unwrap()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| pixel[3] > 0)
            );
        }
        println!("mineral source {template} {image} 84x56 body=11 shadow=11");
    }
    let oil = compiled.symbols.template("RetailCAOILD").unwrap().0;
    assert!(
        assets.has_template(oil),
        "retail oil art must resolve from the scene asset stack"
    );
    let bytes = source
        .read("ctoild.shp", 4 * 1024 * 1024)
        .unwrap()
        .expect("retail oil SHP");
    let shp = ShpFile::from_bytes_bounded(&bytes, 1024 * 1024).unwrap();
    assert_eq!((shp.width, shp.height, shp.frames.len()), (166, 122, 8));
    for frame in [0, 4] {
        assert!(
            shp.frame_to_rgba(frame, &palette)
                .unwrap()
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] > 0)
        );
    }
    for resource in ["OreField", "GemField"] {
        let id = compiled
            .symbols
            .iter()
            .find(|symbol| symbol.kind == RuleKind::TileResource && symbol.name == resource)
            .unwrap()
            .id;
        let first = assets
            .resolve_resource(&config, id, 1, 30)
            .unwrap()
            .unwrap();
        let full = assets
            .resolve_resource(&config, id, 30, 30)
            .unwrap()
            .unwrap();
        assert_ne!(
            first.frame.rgba(),
            full.frame.rgba(),
            "distinct {resource} stages"
        );
    }

    let cameos = open_cameo_sources(&root).unwrap();
    let palette = cameos
        .read("cameo.pal", 768)
        .unwrap()
        .expect("retail cameo palette");
    let palette = Palette::from_bytes(&palette).unwrap();
    let sidebar = std::fs::read_to_string(preset("sidebar.ini")).unwrap();
    let mut decoded = 0;
    for (key, file) in engine_schema::ini_text::lines(&sidebar).filter_map(|line| line.pair()) {
        if key.trim() == "Cameo" {
            let file = file.trim();
            let bytes = cameos
                .read(file, 4 * 1024 * 1024)
                .unwrap()
                .unwrap_or_else(|| panic!("missing {file}"));
            let shp = ShpFile::from_bytes_bounded(&bytes, 256 * 256).unwrap();
            assert_eq!((shp.width, shp.height), (60, 48));
            assert!(
                shp.frame_to_rgba(0, &palette)
                    .unwrap()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| pixel[3] > 0)
            );
            println!("Cameo {file} {}x{}", shp.width, shp.height);
            decoded += 1;
        }
    }
    assert_eq!(decoded, 9);
}

#[derive(Debug, Default)]
struct Milestones {
    deployment: Option<u64>,
    power: Option<u64>,
    refinery: Option<u64>,
    ore: Option<u64>,
    gems: Option<u64>,
    barracks: Option<u64>,
    factory: Option<u64>,
    infantry: Option<u64>,
    tank: Option<u64>,
    tech: Option<u64>,
    strike: Option<u64>,
    last_strike_deadline: Option<u64>,
    strike_count: usize,
    wall: Option<u64>,
}

impl Milestones {
    fn observe(&mut self, host: &SessionHost, house: HouseId, paid: [Option<u64>; 2]) {
        let sim = host.sim();
        let now = sim.frame();
        let symbols = host.symbols();
        let owned = |tag: TagId| {
            sim.entities().any(|entity| {
                sim.owner(entity) == Some(house)
                    && sim.is_blueprint_pending(entity) == Some(false)
                    && sim.has_tag(ScopeTarget::Entity(entity), tag)
            })
        };
        let supply = house_counter(host, house, "PowerSupply");
        let demand = house_counter(host, house, "PowerDemand");
        if supply > 0 && supply >= demand {
            self.power.get_or_insert(now);
        }
        [self.ore, self.gems] = paid;
        for (tag, entry) in [
            ("Yard", &mut self.deployment),
            ("RefineryReady", &mut self.refinery),
            ("BarracksReady", &mut self.barracks),
            ("WarFactoryReady", &mut self.factory),
            ("TechReady", &mut self.tech),
            ("Wall", &mut self.wall),
        ] {
            if entry.is_none() && owned(symbols.tag(tag).unwrap()) {
                *entry = Some(now);
            }
        }
        let infantry = symbols.template("Infantry").unwrap();
        let tank = symbols.template("Tank").unwrap();
        for event in sim.presentation_events() {
            if let PresentationEvent::UnitProduced {
                entity, template, ..
            } = *event
                && sim.owner(entity) == Some(house)
            {
                if template == infantry {
                    self.infantry.get_or_insert(now);
                }
                if template == tank {
                    self.tank.get_or_insert(now);
                }
            }
        }
        let strike = symbols.ability("LaunchSuperweapon").unwrap();
        let cooldown = sim
            .entities()
            .filter(|&entity| sim.owner(entity) == Some(house))
            .filter_map(|entity| sim.ability_cooldown_until(entity, strike))
            .max();
        if let Some(deadline) = cooldown
            && self.last_strike_deadline.is_none_or(|last| deadline > last)
        {
            self.strike.get_or_insert(now);
            self.last_strike_deadline = Some(deadline);
            self.strike_count += 1;
        }
    }

    fn ordered(&self) -> bool {
        let Some(deployment) = self.deployment else {
            return false;
        };
        let Some(power) = self.power else {
            return false;
        };
        let Some(refinery) = self.refinery else {
            return false;
        };
        let Some(ore) = self.ore else { return false };
        let Some(gems) = self.gems else {
            return false;
        };
        let Some(barracks) = self.barracks else {
            return false;
        };
        let Some(factory) = self.factory else {
            return false;
        };
        let Some(infantry) = self.infantry else {
            return false;
        };
        let Some(tank) = self.tank else { return false };
        let Some(tech) = self.tech else { return false };
        let Some(strike) = self.strike else {
            return false;
        };
        deployment < power
            && power < refinery
            && refinery <= ore
            && refinery < gems
            && refinery < barracks
            && barracks <= infantry
            && factory <= tank
            && tech < strike
            && gems < strike
            && self.wall.is_some()
    }
}

fn house_counter(host: &SessionHost, house: HouseId, name: &str) -> i64 {
    let id = host.symbols().counter(name).unwrap();
    host.sim().counter(ScopeTarget::House(house), id).unwrap()
}

fn base_health(host: &SessionHost, house: HouseId) -> Vec<(engine_sim::EntityId, i64)> {
    let core = host.symbols().tag("BaseCore").unwrap();
    let sim = host.sim();
    sim.entities()
        .filter(|&id| sim.owner(id) == Some(house) && sim.has_tag(ScopeTarget::Entity(id), core))
        .filter_map(|id| sim.health(id).map(|(current, _)| (id, current)))
        .collect()
}

fn budget_clear(host: &SessionHost) -> bool {
    let sim = host.sim();
    host.ai_work().exhausted_commanders == 0
        && sim.diagnostics().is_empty()
        && !sim.ability_work().due_deferred
        && !sim.production_work().exit_budget_deferred
        && !sim.movement_work().yield_modifier_budget_exhausted
        && !sim.status_validation_diagnostic()
        && sim.tile_resource_diagnostic().is_none()
        && sim.gather_diagnostic().is_none()
}

#[test]
fn classic_low_power_retimes_an_order_already_under_construction() {
    let scene = SceneFile::read(&preset("spawns.ini")).unwrap();
    let rules = RuleLayerFile::read(&preset("rules.ini")).unwrap();
    let mut session =
        ScenarioSession::from_map_with_scene(test_map(), Some(&rules), &scene).unwrap();
    let host = &mut session.host;
    let house = HouseId(0);
    let owner = ScopeTarget::House(house);
    let mcv = host.symbols().template("MCV").unwrap();
    let yard = host.symbols().template("Yard").unwrap();
    let find = |host: &SessionHost, template| {
        host.sim().entities().find(|&entity| {
            host.sim().template(entity) == Some(template) && host.sim().owner(entity) == Some(house)
        })
    };
    let deploy = host.symbols().ability("Deploy").unwrap();
    host.step(&[Command::RequestAbility {
        house,
        caster: find(host, mcv).unwrap().into(),
        ability: deploy,
    }])
    .unwrap();
    for _ in 0..4 {
        if find(host, yard).is_some() {
            break;
        }
        host.step(&[]).unwrap();
    }
    let plant = host.symbols().ability("BuildPowerPlant").unwrap();
    let supply = host.symbols().counter("PowerSupply").unwrap();
    let demand = host.symbols().counter("PowerDemand").unwrap();
    let manager = host
        .symbols()
        .iter()
        .find(|symbol| symbol.kind == RuleKind::QueueManager && symbol.name == "ConstructionQueue")
        .map(|symbol| QueueManagerId(symbol.id))
        .unwrap();
    let progress = |host: &SessionHost| {
        let queue = host
            .sim()
            .observe_production(house, UiQueueRef::House { manager })
            .unwrap();
        let order = queue
            .orders
            .first()
            .expect("order must still be in production");
        let work = order.progress.unwrap();
        (order.id, (work.whole << 32) | u64::from(work.fraction_q32))
    };
    host.step(&[
        Command::AddCounter {
            target: owner,
            counter: supply,
            delta: 100,
        },
        Command::AddCounter {
            target: owner,
            counter: demand,
            delta: 50,
        },
        Command::RequestAbility {
            house,
            caster: find(host, yard).unwrap().into(),
            ability: plant,
        },
    ])
    .unwrap();
    host.step(&[]).unwrap();
    let (order, full_before) = progress(host);
    host.step(&[]).unwrap();
    assert_eq!(progress(host), (order, full_before + (1 << 32)));

    host.step(&[Command::AddCounter {
        target: owner,
        counter: supply,
        delta: -100,
    }])
    .unwrap();
    host.step(&[]).unwrap();
    let (_, slowed) = progress(host);
    host.step(&[]).unwrap();
    assert_eq!(progress(host), (order, slowed + (1 << 31)));

    host.step(&[Command::AddCounter {
        target: owner,
        counter: supply,
        delta: 100,
    }])
    .unwrap();
    host.step(&[]).unwrap();
    let (_, restored) = progress(host);
    host.step(&[]).unwrap();
    assert_eq!(progress(host), (order, restored + (1 << 32)));
}

mod contact;

#[test]
fn authored_ai_completes_economy_combat_and_victory_with_exact_replay() {
    let rules = preset("rules.ini");
    let ai = preset("ai.ini");
    let scene_path = preset("spawns.ini");
    let scene_text = std::fs::read_to_string(&scene_path).unwrap();
    // A pair of idle scouts exchange ordinary delayed tank shells after
    // initialization, while both commanders continue the authored match.
    let scene = SceneFile::parse(
        &scene_path.to_string_lossy(),
        &format!(
            "{scene_text}\n[Spawn:WestScout]\nTemplate=Tank\nHouse=0\nCell=20,25\n\
             [Spawn:EastScout]\nTemplate=Tank\nHouse=1\nCell=24,25\n"
        ),
    )
    .unwrap();
    let layer = RuleLayerFile::read(&rules).unwrap();
    let mut first = ScenarioSession::from_map_with_scene(test_map(), Some(&layer), &scene).unwrap();
    let mut second =
        ScenarioSession::from_map_with_scene(test_map(), Some(&layer), &scene).unwrap();
    let sidebar = preset("sidebar.ini");
    let text = crate::ini::read(&sidebar, 256 * 1024).unwrap();
    crate::sidebar::SidebarConfig::compile(
        &sidebar.to_string_lossy(),
        &text,
        first.host.rules(),
        first.host.symbols(),
    )
    .unwrap();
    configure(&mut first, &ai).unwrap();
    configure(&mut second, &ai).unwrap();
    let houses = [HouseId(0), HouseId(1)];
    assert!(
        first
            .host
            .rules()
            .rules()
            .iter()
            .all(|rule| !matches!(rule.event, EventKind::PeriodicTick(1)))
    );
    let ore = first
        .host
        .symbols()
        .iter()
        .find(|symbol| symbol.kind == RuleKind::TileResource && symbol.name == "OreField")
        .map(|symbol| TileResourceId(symbol.id))
        .unwrap();
    let neighboring_resource = CellCoord { x: 7, y: 10 };
    assert_eq!(
        first.host.sim().tile_resource(neighboring_resource, ore),
        None
    );
    assert_eq!(
        first
            .host
            .map()
            .cell(CellCoord { x: 14, y: 8 })
            .unwrap()
            .height,
        1
    );

    first.host.start_recording().unwrap();
    first.host.enable_presentation();
    first.host.set_inspection_enabled(true);
    let mut mechanics = MatchObservation::new(&first.host);
    let mut observed: [Milestones; 2] = Default::default();
    let mut expected = Vec::new();
    let mut strike_damage = None;
    let mut peak_work = 0;
    let mut defeats = [None; 2];
    for _ in 0..DEFAULT_FRAMES {
        let first_strike_before = observed[0].strike;
        let old_bases = first_strike_before
            .is_none()
            .then(|| base_health(&first.host, HouseId(1)));
        if first.host.sim().frame() == 47 {
            let sim = first.host.sim();
            assert!(sim.entities().any(|id| {
                sim.owner(id) == Some(HouseId(1))
                    && sim
                        .position(id)
                        .is_some_and(|p| p.cell_floor() == CellCoord { x: 41, y: 7 })
                    && sim.visible_to(HouseId(0), id, &mut 1024) == Ok(false)
            }));
        }
        mechanics.before_step(&first.host);
        first.host.step(&[]).unwrap();
        second.host.step(&[]).unwrap();
        mechanics.after_step(&first.host);
        if first.host.sim().frame() == 48 {
            assert!(first.host.ai_commands().any(|(command, rejection)| {
                rejection.is_none()
                    && matches!(
                        command,
                        Command::AttackMove {
                            house: HouseId(0),
                            target: CellCoord { x: 41, y: 7 },
                            ..
                        }
                    )
            }));
        }
        let sim = first.host.sim();
        peak_work = peak_work.max(first.host.ai_work().evaluated);
        assert_eq!(
            sim.state_hash(),
            second.host.sim().state_hash(),
            "frame {}",
            sim.frame()
        );
        assert!(
            budget_clear(&first.host),
            "budget at frame {}: AI {:?}, ability {:?}, production {:?}, movement {:?}, events {:?}",
            sim.frame(),
            first.host.ai_work(),
            sim.ability_work(),
            sim.production_work(),
            sim.movement_work(),
            sim.diagnostics(),
        );
        expected.push(sim.state_hash());
        for (index, &house) in houses.iter().enumerate() {
            observed[index].observe(&first.host, house, mechanics.evidence.paid[index]);
            if sim.house_outcome(house) == Some(HouseOutcome::Defeated) {
                defeats[index].get_or_insert(sim.frame());
            }
        }
        if observed[0].strike.is_some()
            && let Some(old_bases) = old_bases
        {
            strike_damage = old_bases
                .into_iter()
                .map(|(id, before)| before - sim.health(id).map_or(0, |(current, _)| current))
                .max();
        }
        if winner(&first).is_some() {
            break;
        }
    }
    let sim = first.host.sim();
    let evidence = &mechanics.evidence;
    println!("milestones={observed:?} strike_damage={strike_damage:?} mechanics={evidence:?}");
    let base = first.host.symbols().tag("BaseCore").unwrap();
    let winning_house = winner(&first).unwrap_or_else(|| {
        let superweapon = first.host.symbols().ability("LaunchSuperweapon").unwrap();
        let end = houses.map(|house| {
            let cores: Vec<_> = sim
                .entities()
                .filter(|&entity| {
                    sim.owner(entity) == Some(house)
                        && sim.has_tag(ScopeTarget::Entity(entity), base)
                })
                .map(|entity| {
                    (
                        sim.template(entity),
                        sim.position(entity).map(|p| p.cell_floor()),
                        sim.health(entity),
                    )
                })
                .collect();
            let launchers: Vec<_> = sim
                .entities()
                .filter(|&entity| sim.owner(entity) == Some(house))
                .filter_map(|entity| sim.observe_ability(house, entity, superweapon).ok())
                .collect();
            (
                house,
                sim.house_outcome(house),
                house_counter(&first.host, house, "Money"),
                cores,
                launchers,
            )
        });
        panic!(
            "the match must reach victory, final frame {}: {end:?}",
            sim.frame()
        );
    });
    let losing_house = houses
        .into_iter()
        .find(|house| *house != winning_house)
        .unwrap();
    assert_eq!(
        sim.house_outcome(losing_house),
        Some(HouseOutcome::Defeated)
    );
    assert!(sim.entities().all(|entity| {
        sim.owner(entity) != Some(losing_house) || !sim.has_tag(ScopeTarget::Entity(entity), base)
    }));
    assert!(observed.iter().all(Milestones::ordered), "{observed:?}");
    assert!(
        evidence.flight_and_impact.is_some(),
        "no shell finished a flight"
    );
    assert!(
        evidence.shell_burst.is_some(),
        "no shell used the authored burst delay"
    );
    assert!(
        evidence.elevation_shot.is_some(),
        "no weapon fired from higher ground"
    );
    assert!(evidence.veteran.is_some(), "no veteran became active");
    assert!(evidence.elite.is_some(), "no elite became active");
    assert!(
        evidence.radiation.is_some(),
        "no field exposed a unit to radiation"
    );
    assert!(
        evidence.retaliation.is_some(),
        "no previously idle unit switched to retaliation"
    );
    assert!(
        evidence.plant_power_loss.is_some(),
        "a damaged or destroyed plant did not reduce its house's output"
    );
    assert!(
        evidence.low_power.is_some(),
        "no factory operated under low power"
    );
    assert!(
        evidence.faster_factory.is_some(),
        "no factory received the multi-plant multiplier"
    );
    // Neither side now crosses a crate on the fog-safe approach. Contact
    // and payment are tested separately on the unchanged fixture above.
    assert_eq!(evidence.crate_pickup, None);
    assert!(evidence.burning_tree.is_some(), "no tree ignited");
    assert!(evidence.concealed.is_some() && evidence.detected.is_some());
    assert!(
        evidence.revealed_by_fire.is_some(),
        "no firing unit revealed itself"
    );
    assert!(evidence.treated.is_some() && evidence.cleansed.is_some());
    assert_eq!(strike_damage, Some(220));
    assert!(
        sim.tile_resource(neighboring_resource, ore)
            .is_some_and(|amount| amount > 0)
    );
    let final_frame = sim.frame();
    let mut replay = first.host.finish_recording().unwrap();
    let mut mark = [[None; 5]; 2];
    let mut first_input = None;
    for index in 0..replay.frame_count() {
        let commands = replay.frame_commands_mut(index).unwrap();
        if !commands.is_empty() {
            first_input.get_or_insert(index);
        }
        for command in commands {
            let (house, kind) = match &*command {
                Command::RequestAbility { house, .. }
                | Command::Patrol { house, .. }
                | Command::Guard { house, .. }
                | Command::SetRallyPoint { house, .. } => (house, None),
                Command::Move { house, .. } => (house, Some(0)),
                Command::AttackMove { house, .. } => (house, Some(1)),
                Command::Attack { house, .. } => (house, Some(2)),
                Command::Gather { house, .. } => (house, Some(4)),
                Command::SelectAbilityTarget {
                    house,
                    target: AbilityTarget::Cell(_),
                    ..
                } => (house, Some(3)),
                Command::SelectAbilityTarget { house, .. } => (house, None),
                other => panic!("non-player command emitted by AI: {other:?}"),
            };
            assert!(houses.contains(house));
            if let Some(kind) = kind {
                mark[house.0 as usize][kind].get_or_insert(index + 2);
            }
        }
    }
    assert!(
        mark.iter()
            .all(|house| (0..2).all(|kind| house[kind].is_some())
                && house[3].is_some()
                && house[4].is_some())
            && mark.iter().any(|house| house[2].is_some()),
        "{mark:?}"
    );
    let replayed = first.host.verify(&replay).unwrap();
    assert_eq!(replayed, expected);
    assert_eq!(replayed.len() as u64 + 1, final_frame);
    let defeat = defeats[losing_house.0 as usize];
    assert_eq!(defeat, Some(final_frame - 1));
    let digest = replayed
        .iter()
        .fold(0x537d_a11c_85e9_0013_u64, |digest, hash| {
            engine_math::mix_u64(digest ^ hash)
        });
    println!(
        "winner={} defeat={} victory={final_frame} commands={mark:?} recorded={} final={:016x} digest={digest:016x} peak_ai_work={peak_work}",
        winning_house.0,
        defeat.unwrap(),
        replayed.len(),
        replayed.last().unwrap()
    );
    // The first changed order is house 0's attack-move at frame 48.
    // Hidden occupancy no longer redirects the squad to (40, 6).
    assert_eq!((winning_house, final_frame), (HouseId(0), 1969));
    assert_eq!(replayed.last(), Some(&0x285e_cae9_d8ce_3f8e));
    assert_eq!(digest, 0x7a8c_babe_b91b_ac8e);
    let first_input = first_input.unwrap();
    replay.frame_commands_mut(first_input).unwrap().clear();
    assert!(matches!(
        first.host.verify(&replay),
        Err(ReplayError::Diverged { frame, .. }) if frame == first_input + 1
    ));
}
