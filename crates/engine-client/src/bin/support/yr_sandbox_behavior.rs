// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::{fs, path::PathBuf};

use crate::support::{
    demo::{DemoSession, RuleLayerFile},
    scene::SceneFile,
};
use engine_assets::ArchiveSource;
use engine_client::{
    presentation::audio::AudioConfig,
    session::SessionHost,
    sidebar::{Sidebar, SidebarConfig, StringTable},
    ui_canvas::CanvasConfig,
    visuals::VisualConfig,
};
use engine_map::CellCoord;
use engine_math::SimFixed;
use engine_schema::{RuleKind, TileResourceId, UiButtonId, UiPanelId};
use engine_sim::{AbilityTarget, Command, EntityId, HouseId, Layer, Position, ScopeTarget};

const PLAYER: HouseId = HouseId(0);

#[path = "yr_sandbox_retail_tests.rs"]
mod retail_tests;
#[path = "yr_sandbox_subcell_tests.rs"]
mod subcell_tests;

fn scenario_file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("scenarios/yr-sandbox")
        .join(name)
}

fn read(name: &str) -> String {
    fs::read_to_string(scenario_file(name)).unwrap()
}

fn session() -> DemoSession {
    let scene = SceneFile::read(&scenario_file("scene.ini")).unwrap();
    let rules = RuleLayerFile::read(&scenario_file("rules.ini")).unwrap();
    DemoSession::from_map_with_scene(scene.grid_map().unwrap(), Some(&rules), &scene).unwrap()
}

fn named(host: &SessionHost, kind: RuleKind, name: &str) -> u32 {
    host.symbols()
        .iter()
        .find(|entry| entry.kind == kind && entry.name == name)
        .unwrap_or_else(|| panic!("missing {kind:?} {name}"))
        .id
}

fn entity(host: &SessionHost, name: &str) -> EntityId {
    let template = host.symbols().template(name).unwrap();
    host.sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(template))
        .unwrap_or_else(|| panic!("missing spawned {name}"))
}

fn house_counter(host: &SessionHost, name: &str) -> i64 {
    host.sim()
        .counter(
            ScopeTarget::House(PLAYER),
            host.symbols().counter(name).unwrap(),
        )
        .unwrap()
}

fn request(host: &SessionHost, caster: EntityId, name: &str) -> Command {
    Command::RequestAbility {
        house: PLAYER,
        caster,
        ability: host.symbols().ability(name).unwrap(),
    }
}

#[test]
fn authored_grid_and_all_presentation_configs_load_without_assets() {
    let session = session();
    let host = &session.host;
    assert_eq!(host.terrain().cells.len(), 100 * 100);
    for y in 0..100 {
        for x in 0..100 {
            assert!(host.map().cell(CellCoord { x, y }).is_some());
        }
    }
    assert!(host.map().cell(CellCoord { x: 100, y: 99 }).is_none());
    let elevated = host.map().cell(CellCoord { x: 13, y: 4 }).unwrap();
    let beach = host.map().cell(CellCoord { x: 13, y: 20 }).unwrap();
    let water = host.map().cell(CellCoord { x: 14, y: 20 }).unwrap();
    assert_eq!(elevated.height, 1);
    assert_eq!(beach.land_type, engine_schema::LandType::Beach as u8);
    assert_eq!(water.land_type, engine_schema::LandType::Water as u8);
    for (name, cell, owner) in [
        ("LightVehicle", CellCoord { x: 3, y: 5 }, PLAYER),
        ("ImpulseSample", CellCoord { x: 44, y: 10 }, PLAYER),
        ("TargetVehicle", CellCoord { x: 59, y: 16 }, HouseId(1)),
        ("SandboxYard", CellCoord { x: 74, y: 6 }, PLAYER),
        ("Harvester", CellCoord { x: 47, y: 64 }, PLAYER),
        ("VisualTank", CellCoord { x: 12, y: 68 }, PLAYER),
    ] {
        let id = entity(host, name);
        assert_eq!(
            host.sim().position(id).unwrap().cell_floor(),
            cell,
            "{name}"
        );
        assert_eq!(host.sim().owner(id), Some(owner), "{name}");
    }
    assert_eq!(house_counter(host, "Money"), 50_000);
    let infantry_template = host.symbols().template("VisualInfantry").unwrap();
    let target_tag = host.symbols().tag("SandboxTarget").unwrap();
    for house in [PLAYER, HouseId(2)] {
        let infantry = host
            .sim()
            .entities()
            .find(|&id| {
                host.sim().template(id) == Some(infantry_template)
                    && host.sim().owner(id) == Some(house)
            })
            .unwrap();
        assert!(
            host.sim()
                .has_tag(ScopeTarget::Entity(infantry), target_tag)
        );
    }
    assert_eq!(
        host.sim().houses_are_allied(PLAYER, HouseId(2)),
        Some(false)
    );
    for name in [
        "SandboxYard",
        "SandboxPower",
        "SandboxRefinery",
        "SandboxBarracks",
        "SandboxFactory",
        "SandboxTech",
    ] {
        assert_eq!(host.sim().owner(entity(host, name)), Some(PLAYER), "{name}");
    }

    let strings_text = read("strings.ini");
    let strings = StringTable::compile(None, Some(("strings.ini", &strings_text))).unwrap();
    let sidebar_text = read("sidebar.ini");
    let config = SidebarConfig::compile_with_strings(
        "sidebar.ini",
        &sidebar_text,
        host.rules(),
        host.symbols(),
        &strings,
    )
    .unwrap();
    let sidebar = Sidebar::new(config);
    let panels: Vec<_> = sidebar
        .panel_info()
        .into_iter()
        .map(|panel| panel.id)
        .collect();
    let panel = UiPanelId(named(host, RuleKind::UiPanel, "Sandbox"));
    assert!(panels.contains(&panel));
    for ability_name in [
        "ConsoleCash",
        "ConsolePower",
        "ConsoleHitPower",
        "ConsoleRepairPower",
        "ConsoleHeavy",
        "ConsoleInfantry",
        "ConsoleEnemies",
        "ConsoleYellow",
        "ConsoleHeal",
        "ConsoleShield",
        "ConsoleSpeed",
        "ConsoleImpulse",
        "ConsoleClear",
    ] {
        let button = UiButtonId(named(
            host,
            RuleKind::UiButton,
            &format!("{ability_name}Button"),
        ));
        assert_eq!(
            sidebar.canvas_button_ability(panel, button),
            host.symbols().ability(ability_name)
        );
    }
    let canvas = CanvasConfig::compile(
        "ui-yr-classic.ini",
        include_str!("ui-yr-classic.ini"),
        host.symbols(),
    )
    .unwrap();
    canvas
        .validate_context(host.rules(), Some(&panels))
        .unwrap();
    VisualConfig::compile(
        "visuals.ini",
        &read("visuals.ini"),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    AudioConfig::compile("audio.ini", &read("audio.ini"), host.symbols()).unwrap();

    for root in [None, Some(scenario_file("missing-optional-assets"))] {
        let source = crate::support::retail::open_grid_sources(root.as_deref()).unwrap();
        assert!(source.read("missing.shp", 1024).unwrap().is_none());
    }
}

#[test]
fn sandbox_power_damage_and_repair_update_supply_without_cross_house_effects() {
    let mut session = session();
    let host = &mut session.host;
    let console = entity(host, "SandboxConsole");
    let plant = entity(host, "SandboxPower");
    let supply = host.symbols().counter("PowerSupply").unwrap();
    let contribution = host.symbols().counter("SandboxPowerContribution").unwrap();
    let demand = house_counter(host, "PowerDemand");
    assert_eq!(house_counter(host, "PowerSupply"), 200);
    assert!(demand > 75 && demand <= 200);
    assert_eq!(host.sim().health(plant), Some((400, 400)));
    assert_eq!(
        host.sim().counter(ScopeTarget::Entity(plant), contribution),
        Some(200)
    );

    let template = host.symbols().template("SandboxPower").unwrap();
    let center = |n: i32| SimFixed::from_bits((i64::from(n) << 32) + (1_i64 << 31));
    host.step(&[Command::Spawn {
        template,
        house: HouseId(1),
        position: Position {
            x: center(32),
            y: center(42),
        },
    }])
    .unwrap();
    let enemy = host
        .sim()
        .entities()
        .find(|&id| {
            host.sim().template(id) == Some(template) && host.sim().owner(id) == Some(HouseId(1))
        })
        .unwrap();
    let enemy_supply = host.sim().counter(ScopeTarget::House(HouseId(1)), supply);
    assert_eq!(enemy_supply, Some(200));

    for _ in 0..2 {
        host.step(&[request(host, console, "ConsoleHitPower")])
            .unwrap();
        assert_eq!(host.sim().health(plant), Some((150, 400)));
        assert_eq!(house_counter(host, "PowerSupply"), 75);
        assert_eq!(house_counter(host, "PowerDemand"), demand);
        assert_eq!(
            host.sim().counter(ScopeTarget::Entity(plant), contribution),
            Some(75)
        );
        host.step(&[request(host, console, "ConsoleHitPower")])
            .unwrap();
        assert_eq!(
            host.sim().health(plant),
            Some((150, 400)),
            "repeat hit must not destroy the plant"
        );
        host.step(&[request(host, console, "ConsoleRepairPower")])
            .unwrap();
        for _ in 0..2 {
            host.step(&[]).unwrap();
        }
        assert_eq!(host.sim().health(plant), Some((400, 400)));
        assert_eq!(house_counter(host, "PowerSupply"), 200);
        assert_eq!(house_counter(host, "PowerDemand"), demand);
        assert_eq!(
            host.sim().counter(ScopeTarget::Entity(plant), contribution),
            Some(200)
        );
        assert_eq!(host.sim().health(enemy), Some((400, 400)));
        assert_eq!(
            host.sim().counter(ScopeTarget::House(HouseId(1)), supply),
            enemy_supply
        );
    }
}

#[test]
fn base_produces_units_and_research_unlocks_a_timed_button() {
    let mut session = session();
    let host = &mut session.host;
    let barracks = entity(host, "SandboxBarracks");
    let tech = entity(host, "SandboxTech");
    let infantry = host.symbols().template("Infantry").unwrap();
    let initial = host
        .sim()
        .entities()
        .filter(|&id| host.sim().template(id) == Some(infantry))
        .count();

    let strings_text = read("strings.ini");
    let strings = StringTable::compile(None, Some(("strings.ini", &strings_text))).unwrap();
    let sidebar = Sidebar::new(
        SidebarConfig::compile_with_strings(
            "sidebar.ini",
            &read("sidebar.ini"),
            host.rules(),
            host.symbols(),
            &strings,
        )
        .unwrap(),
    );
    let lab = UiPanelId(named(host, RuleKind::UiPanel, "Lab"));
    let button = UiButtonId(named(host, RuleKind::UiButton, "ClaimResearchButton"));
    let ui_request = sidebar
        .ui_request_for(lab, PLAYER, &[tech], Some(tech))
        .unwrap();
    let button_value = |host: &SessionHost| {
        host.ui_snapshot(&ui_request)
            .unwrap()
            .buttons
            .into_iter()
            .find(|item| item.id == button.0)
            .unwrap()
            .value
    };
    use engine_render_proto::ui::ButtonValue;
    assert!(matches!(
        button_value(host),
        ButtonValue::Known { visible: false, .. }
    ));
    host.step(&[
        request(host, barracks, "TrainInfantry"),
        request(host, tech, "Research"),
    ])
    .unwrap();
    for _ in 0..50 {
        host.step(&[]).unwrap();
    }
    assert_eq!(
        host.sim()
            .entities()
            .filter(|&id| host.sim().template(id) == Some(infantry))
            .count(),
        initial + 1
    );
    assert!(matches!(
        button_value(host),
        ButtonValue::Known { visible: true, .. }
    ));
    host.step(&[request(host, tech, "ClaimResearch")]).unwrap();
    assert_eq!(house_counter(host, "ResearchCount"), 1);
    assert!(matches!(
        button_value(host),
        ButtonValue::Known { visible: false, .. }
    ));
    host.step(&[request(host, tech, "ClaimResearch")]).unwrap();
    assert_eq!(house_counter(host, "ResearchCount"), 1);
}

#[test]
fn console_changes_only_its_intended_targets() {
    let mut session = session();
    let host = &mut session.host;
    let console = entity(host, "SandboxConsole");
    let sample = entity(host, "VisualTank");
    let impulse_sample = entity(host, "ImpulseSample");
    let visual_template = host.symbols().template("VisualTank").unwrap();
    let enemy_sample = host
        .sim()
        .entities()
        .find(|&id| {
            host.sim().template(id) == Some(visual_template)
                && host.sim().owner(id) == Some(HouseId(1))
        })
        .unwrap();
    let enemy_health = host.sim().health(enemy_sample);
    let spawner = entity(host, "SandboxTargetSpawner");
    let enemy_template = host.symbols().template("EnemyInfantry").unwrap();
    let members = |host: &SessionHost, name: &str| {
        let template = host.symbols().template(name).unwrap();
        host.sim()
            .entities()
            .filter(|&id| host.sim().template(id) == Some(template))
            .collect::<Vec<_>>()
    };

    host.step(&[request(host, console, "ConsoleCash")]).unwrap();
    assert_eq!(house_counter(host, "Money"), 60_000);
    let demand = house_counter(host, "PowerDemand");
    host.step(&[request(host, console, "ConsolePower")])
        .unwrap();
    for _ in 0..2 {
        host.step(&[]).unwrap();
    }
    assert_eq!(house_counter(host, "PowerDemand"), demand + 10_000);
    host.step(&[request(host, console, "ConsolePower")])
        .unwrap();
    for _ in 0..2 {
        host.step(&[]).unwrap();
    }
    assert_eq!(house_counter(host, "PowerDemand"), demand);

    let tanks = members(host, "HeavyTank").len();
    let infantry = members(host, "Infantry").len();
    let enemies = members(host, "EnemyInfantry").len();
    // The enemy generator cannot be commanded as if it belonged to the player.
    host.step(&[request(host, spawner, "SandboxMakeEnemy")])
        .unwrap();
    for _ in 0..3 {
        host.step(&[]).unwrap();
    }
    assert_eq!(members(host, "EnemyInfantry").len(), enemies);
    host.step(&[
        request(host, console, "ConsoleHeavy"),
        request(host, console, "ConsoleInfantry"),
        request(host, console, "ConsoleEnemies"),
    ])
    .unwrap();
    for _ in 0..12 {
        host.step(&[]).unwrap();
    }
    assert_eq!(members(host, "HeavyTank").len(), tanks + 1);
    assert_eq!(members(host, "Infantry").len(), infantry + 1);
    let all_enemies = members(host, "EnemyInfantry");
    assert_eq!(all_enemies.len(), enemies + 3);
    assert!(
        all_enemies
            .iter()
            .all(|&id| host.sim().owner(id) == Some(HouseId(1)))
    );

    host.enable_presentation();
    let visual = VisualConfig::compile(
        "visuals.ini",
        &read("visuals.ini"),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    host.step(&[request(host, console, "ConsoleYellow")])
        .unwrap();
    let mut particle = None;
    for _ in 0..4 {
        host.step(&[]).unwrap();
        for cue in host.presentation_frame().cues {
            particle = particle.or_else(|| visual.particles(&cue.kind));
        }
    }
    assert_eq!(host.sim().health(sample), Some((120, 300)));
    assert_eq!(host.sim().health(enemy_sample), enemy_health);
    let particle = particle.expect("yellow damage must emit the configured particle cue");
    assert_eq!(
        (
            particle.count,
            particle.ticks,
            particle.speed_leptons,
            particle.color
        ),
        (8, 75, 12, [136, 136, 136])
    );
    host.step(&[request(host, console, "ConsoleHeal")]).unwrap();
    assert_eq!(host.sim().health(sample), Some((300, 300)));
    host.step(&[
        request(host, console, "ConsoleShield"),
        request(host, console, "ConsoleSpeed"),
    ])
    .unwrap();
    let shield = host.symbols().counter("SandboxShieldCharge").unwrap();
    assert_eq!(
        host.sim().counter(ScopeTarget::Entity(sample), shield),
        Some(100)
    );
    assert!(host.sim().status_count(sample).unwrap() >= 2);
    let visual_pose = host.sim().spatial_pose(sample).unwrap();
    let impulse_pose = host.sim().spatial_pose(impulse_sample).unwrap();
    assert_eq!(impulse_pose.layer, Layer::Ground);
    host.step(&[request(host, console, "ConsoleImpulse")])
        .unwrap();
    let mut airborne = host.sim().spatial_pose(impulse_sample).unwrap().layer == Layer::Air;
    for _ in 0..3 {
        host.step(&[]).unwrap();
        airborne |= host.sim().spatial_pose(impulse_sample).unwrap().layer == Layer::Air;
    }
    assert!(airborne, "the B-area impulse sample never became airborne");
    assert_ne!(host.sim().spatial_pose(impulse_sample), Some(impulse_pose));
    assert_eq!(host.sim().spatial_pose(sample), Some(visual_pose));

    let friendly = entity(host, "Infantry");
    host.step(&[request(host, console, "ConsoleClear")])
        .unwrap();
    for _ in 0..3 {
        host.step(&[]).unwrap();
    }
    assert!(all_enemies.into_iter().all(|id| !host.sim().is_alive(id)));
    assert_eq!(
        host.sim().template(friendly),
        host.symbols().template("Infantry")
    );
    assert_eq!(host.sim().owner(friendly), Some(PLAYER));
    assert!(
        !host
            .sim()
            .entities()
            .any(|id| host.sim().template(id) == Some(enemy_template))
    );
}

#[test]
fn independently_loaded_sessions_match_each_frame_with_console_commands() {
    let mut first = session();
    let mut second = session();
    assert_eq!(
        first.host.sim().state_hash(),
        second.host.sim().state_hash()
    );
    let script = [
        "ConsoleCash",
        "ConsoleHeavy",
        "ConsoleEnemies",
        "ConsoleYellow",
        "ConsolePower",
        "ConsoleSpeed",
        "ConsoleClear",
    ];
    for frame in 0..40 {
        for host in [&mut first.host, &mut second.host] {
            let commands = script
                .get(frame)
                .map(|name| request(host, entity(host, "SandboxConsole"), name));
            host.step(commands.as_slice()).unwrap();
        }
        assert_eq!(
            first.host.sim().state_hash(),
            second.host.sim().state_hash(),
            "frame {frame}"
        );
    }
}

#[test]
fn charged_beam_and_air_defense_hit_after_entering_range() {
    let mut session = session();
    let host = &mut session.host;
    let beam = entity(host, "BeamStation");
    let missile = entity(host, "MissileStation");
    let vehicle = entity(host, "TargetVehicle");
    let aircraft = entity(host, "TargetAircraft");
    let ammo = host.symbols().counter("Ammo").unwrap();
    let projectile = host.symbols().template("PracticeMissile").unwrap();
    let initial_vehicle = host.sim().health(vehicle).unwrap().0;
    let initial_aircraft = host.sim().health(aircraft).unwrap().0;
    assert_eq!(
        host.sim().counter(ScopeTarget::Entity(beam), ammo),
        Some(20)
    );
    host.step(&[
        Command::Move {
            house: PLAYER,
            entities: vec![beam],
            target: CellCoord { x: 55, y: 16 },
            append: false,
        },
        Command::Move {
            house: PLAYER,
            entities: vec![missile],
            target: CellCoord { x: 52, y: 25 },
            append: false,
        },
    ])
    .unwrap();
    let mut saw_missile = false;
    let mut saw_charged_hit = false;
    let mut saw_air_hit = false;
    for _ in 0..200 {
        host.step(&[]).unwrap();
        saw_missile |= host
            .sim()
            .entities()
            .any(|id| host.sim().template(id) == Some(projectile));
        if !saw_charged_hit && host.sim().health(vehicle).unwrap().0 < initial_vehicle {
            assert_eq!(
                host.sim().counter(ScopeTarget::Entity(beam), ammo),
                Some(19)
            );
            saw_charged_hit = true;
        }
        saw_air_hit |= host.sim().health(aircraft).unwrap().0 < initial_aircraft;
        if saw_charged_hit && saw_air_hit && saw_missile {
            break;
        }
    }
    assert!(saw_charged_hit, "beam never hit the armored target");
    assert!(saw_missile, "anti-air weapon never launched its missile");
    assert!(saw_air_hit, "missile never damaged the aircraft");
}

#[test]
fn superweapon_requires_both_selections_before_impact() {
    let mut session = session();
    let host = &mut session.host;
    let tech = entity(host, "SandboxTech");
    let victim = entity(host, "TargetVehicle");
    let original_health = host.sim().health(victim).unwrap();
    host.step(&[request(host, tech, "TwoStepStrike")]).unwrap();
    for _ in 0..25 {
        host.step(&[]).unwrap();
    }
    let cast = host
        .sim()
        .cast_sessions(tech)
        .first()
        .expect("charged cast")
        .id;
    assert_eq!(host.sim().health(victim), Some(original_health));
    host.step(&[Command::SelectAbilityTarget {
        house: PLAYER,
        caster: tech,
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 20, y: 20 }),
    }])
    .unwrap();
    assert_eq!(house_counter(host, "StrikeMarks"), 1);
    assert_eq!(host.sim().health(victim), Some(original_health));
    assert_eq!(
        host.sim().cast_sessions(tech).first().map(|item| item.id),
        Some(cast)
    );
    host.step(&[Command::SelectAbilityTarget {
        house: PLAYER,
        caster: tech,
        cast,
        target: AbilityTarget::Cell(CellCoord { x: 59, y: 16 }),
    }])
    .unwrap();
    assert!(host.sim().health(victim).unwrap().0 < original_health.0);
}

#[test]
fn ore_harvester_collects_and_returns_value_to_its_owner() {
    let mut session = session();
    let host = &mut session.host;
    let harvester = entity(host, "Harvester");
    let cargo = host.symbols().counter("OreCargo").unwrap();
    let ore = TileResourceId(named(host, RuleKind::TileResource, "OreField"));
    let cells: Vec<_> = (64..=65)
        .flat_map(|y| (49..=51).map(move |x| CellCoord { x, y }))
        .collect();
    let other_money = host
        .sim()
        .counter(
            ScopeTarget::House(HouseId(1)),
            host.symbols().counter("Money").unwrap(),
        )
        .unwrap();
    assert!(
        cells
            .iter()
            .all(|&cell| host.sim().tile_resource(cell, ore) == Some(100))
    );
    let mut gathered = false;
    let mut depleted = false;
    for _ in 0..600 {
        host.step(&[]).unwrap();
        gathered |= host
            .sim()
            .counter(ScopeTarget::Entity(harvester), cargo)
            .unwrap()
            > 0;
        depleted |= cells
            .iter()
            .any(|&cell| host.sim().tile_resource(cell, ore).unwrap_or(0) < 100);
        if gathered && depleted && house_counter(host, "Money") > 50_000 {
            break;
        }
    }
    assert!(gathered, "harvester never acquired cargo");
    assert!(depleted, "authored ore cells never lost resources");
    assert!(
        house_counter(host, "Money") > 50_000,
        "cargo was never unloaded for money"
    );
    assert_eq!(
        host.sim().counter(
            ScopeTarget::House(HouseId(1)),
            host.symbols().counter("Money").unwrap()
        ),
        Some(other_money)
    );
}

#[test]
fn trees_receive_player_fire_but_only_flammable_tree_keeps_burning() {
    for (target_name, spawn_x, should_burn) in
        [("BurningTree", 51, true), ("NonflammableTree", 62, false)]
    {
        let mut session = session();
        let host = &mut session.host;
        let tree = entity(host, target_name);
        assert_eq!(host.sim().owner(tree), Some(HouseId(2)));
        assert_eq!(
            host.sim().houses_are_allied(PLAYER, HouseId(2)),
            Some(false)
        );
        let template = host.symbols().template("HeavyTank").unwrap();
        let before: Vec<_> = host.sim().entities().collect();
        let center = |n: i32| SimFixed::from_bits((i64::from(n) << 32) + (1_i64 << 31));
        host.step(&[Command::Spawn {
            template,
            house: PLAYER,
            position: Position {
                x: center(spawn_x),
                y: center(66),
            },
        }])
        .unwrap();
        let tank = host
            .sim()
            .entities()
            .find(|id| !before.contains(id))
            .unwrap();
        host.step(&[Command::ForceAttack {
            house: PLAYER,
            entities: vec![tank],
            target: AbilityTarget::Entity(tree),
        }])
        .unwrap();
        for _ in 0..20 {
            if host.sim().health(tree).unwrap().0 < 100 {
                break;
            }
            host.step(&[]).unwrap();
        }
        let after_hit = host.sim().health(tree).unwrap().0;
        assert!(after_hit < 100, "{target_name} did not take the direct hit");
        // Retire the attacker so later damage can only come from the tree's own status.
        host.step(&[Command::Despawn { entity: tank }]).unwrap();
        for _ in 0..25 {
            host.step(&[]).unwrap();
        }
        let after_wait = host.sim().health(tree).unwrap().0;
        if should_burn {
            assert!(
                after_wait < after_hit,
                "flammable tree did not keep burning"
            );
        } else {
            assert_eq!(
                after_wait, after_hit,
                "nonflammable tree took periodic damage"
            );
        }
    }
}
