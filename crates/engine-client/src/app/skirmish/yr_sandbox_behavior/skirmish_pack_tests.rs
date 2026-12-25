// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

mod c2;
mod crossings;
mod ecology;
mod secret_lab;
use super::*;
use crate::sidebar::{TacticalAbility, TacticalTab};
use engine_schema::{RuleSources, compile_layers};

#[test]
fn skirmish_pack_sidebar_uses_resolved_rules_and_explicit_tactical_bindings() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&path.join("rules.ini")).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let mut sidebar = Sidebar::new(
        SidebarConfig::compile(
            "sidebar.ini",
            &crate::ini::read_bundle(&path.join("sidebar.ini"), 1024 * 1024).unwrap(),
            &compiled.rules,
            &compiled.symbols,
        )
        .unwrap(),
    );
    for tab in [
        TacticalTab::Structure,
        TacticalTab::Defense,
        TacticalTab::Infantry,
        TacticalTab::Unit,
    ] {
        assert!(sidebar.select_tactical_tab(tab));
    }
    let deploy = sidebar.tactical_bindings(TacticalAbility::Deploy);
    for name in [
        "Deploy",
        "DeploySoviet",
        "RepackAllied",
        "RepackSoviet",
        "GIDeploy",
        "GIUndeploy",
    ] {
        let ability = compiled.symbols.ability(name).unwrap();
        assert!(
            deploy.iter().any(|&(_, found)| found == ability),
            "missing {name}"
        );
    }
    for (name, panel) in [
        ("BuildGAPOWR", "Construction"),
        ("BuildNAPOWR", "Construction"),
        ("TrainGI", "Infantry"),
        ("TrainE2", "Infantry"),
        ("TrainGTNK", "Vehicles"),
        ("TrainHTNK", "Vehicles"),
    ] {
        let button = UiButtonId(named_id(&compiled.symbols, RuleKind::UiButton, name));
        assert_eq!(
            sidebar.canvas_button_ability(sidebar.panel_id(panel).unwrap(), button),
            compiled.symbols.ability(name)
        );
    }
    let defense = sidebar.panel_id("Defense").unwrap();
    for (button, ability) in [
        ("CallAmericanParaDropSpecial", "AmericanParaDropSpecial"),
        ("CallParaDropSpecial", "ParaDropSpecial"),
        ("CallParaDropSoviet", "ParaDropSoviet"),
        ("CallParaDropYuri", "ParaDropYuri"),
        ("CallSpyPlaneSpecial", "SpyPlaneSpecial"),
        ("CallPsychicReveal", "PsychicRevealSpecial"),
        ("CallIronCurtain", "IronCurtainSpecial"),
        ("CallGeneticConverter", "GeneticConverterSpecial"),
        ("CallChronoSphere", "ChronoSphereSpecial"),
        ("CallPsychicDominator", "PsychicDominatorSpecial"),
        ("CallLightningStorm", "LightningStormSpecial"),
        ("CallNuke", "NukeSpecial"),
    ] {
        let button = UiButtonId(named_id(&compiled.symbols, RuleKind::UiButton, button));
        assert_eq!(
            sidebar.canvas_button_ability(defense, button),
            compiled.symbols.ability(ability)
        );
    }
}

fn named_id(symbols: &engine_schema::Symbols, kind: RuleKind, name: &str) -> u32 {
    symbols
        .iter()
        .find(|item| item.kind == kind && item.name == name)
        .unwrap()
        .id
}

#[test]
fn skirmish_pack_runtime_rules_retain_presentation_bindings() {
    use engine_schema::vrules::{StripMode, export_runtime_rules, read_runtime_rules};

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&path.join("rules.ini")).unwrap();
    let plain = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let runtime =
        read_runtime_rules(&export_runtime_rules(&plain, StripMode::Bindings).unwrap()).unwrap();
    assert_eq!(plain.rules.fingerprint(), runtime.rules.fingerprint());
    let sidebar = crate::ini::read_bundle(&path.join("sidebar.ini"), 1024 * 1024).unwrap();
    let audio = crate::ini::read_bundle(&path.join("audio.ini"), 1024 * 1024).unwrap();
    let visuals = crate::visuals::VisualConfig::read(path.join("visuals.ini")).unwrap();
    SidebarConfig::compile("sidebar.ini", &sidebar, &runtime.rules, &runtime.symbols).unwrap();
    AudioConfig::compile("audio.ini", &audio, &runtime.symbols).unwrap();
    for theater in ["TEMPERATE", "SNOW", "URBAN", "NEWURBAN", "DESERT", "LUNAR"] {
        VisualConfig::compile_for_theater(
            "visuals.ini",
            &visuals,
            &runtime.rules,
            &runtime.symbols,
            Some(theater),
        )
        .unwrap();
    }
}

#[test]
fn skirmish_pack_audio_binds_mobile_unit_commands_and_weapons() {
    use crate::presentation::audio::AudioEvent;
    use engine_render_proto::fx::{Cue, CueKind, Point, Pose};
    use engine_render_proto::{Handle, Layer as RenderLayer};

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&path.join("rules.ini")).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    let audio = AudioConfig::compile(
        "audio.ini",
        &crate::ini::read_bundle(&path.join("audio.ini"), 1024 * 1024).unwrap(),
        &compiled.symbols,
    )
    .unwrap();
    let point = Point { x: 0, y: 0, z: 0 };
    for name in [
        "AMCV",
        "SMCV",
        "CMIN",
        "HARV",
        "GI",
        "GI_Deployed",
        "E2",
        "ENGINEER",
        "GTNK",
        "HTNK",
        "FV",
        "HTK",
    ] {
        let template = compiled.symbols.template(name).unwrap().0;
        for event in [AudioEvent::Select, AudioEvent::Move, AudioEvent::Attack] {
            assert!(
                audio
                    .trigger_ui(event, Some(template), 1, 0, point)
                    .is_some(),
                "{name} {event:?}"
            );
        }
    }
    let pose = Pose {
        position: point,
        layer: RenderLayer::Ground,
        surface_id: 0,
    };
    for (name, ability) in [
        ("GI", "GIPrimary"),
        ("GI_Deployed", "GIDeployedPrimary"),
        ("E2", "E2Primary"),
        ("GTNK", "GTNKPrimary"),
        ("HTNK", "HTNKPrimary"),
        ("FV", "FVPrimary"),
        ("HTK", "HTKPrimary"),
        ("HARV", "HARVPrimary"),
        ("GAPILL", "PillboxPrimary"),
        ("NALASR", "SentryPrimary"),
    ] {
        let cue = Cue {
            frame: 1,
            sequence: 0,
            kind: CueKind::WeaponFired {
                port: None,
                source: Handle(1),
                source_template: compiled.symbols.template(name).unwrap().0,
                ability: compiled.symbols.ability(ability).unwrap().0,
                source_pose: pose,
                facing: 0,
                target: None,
                aim: pose,
            },
        };
        assert_eq!(audio.triggers(&[cue]).len(), 1, "{name} {ability}");
    }
}

#[test]
fn skirmish_pack_schp_and_hind_bind_deploy_and_weapon_audio() {
    use engine_render_proto::fx::{Cue, CueKind, Point, Pose};
    use engine_render_proto::{Handle, Layer as RenderLayer};

    let (compiled, path) = compile_skirmish_pack();
    let audio = AudioConfig::compile(
        "audio.ini",
        &crate::ini::read_bundle(&path.join("audio.ini"), 1024 * 1024).unwrap(),
        &compiled.symbols,
    )
    .unwrap();
    let point = Point { x: 0, y: 0, z: 0 };
    let pose = Pose {
        position: point,
        layer: RenderLayer::Ground,
        surface_id: 0,
    };
    for (template, ability, asset) in [
        ("SCHP", "SCHPPrimary", "vchoa1a"),
        ("SCHP", "SCHPPrimaryElite", "vchoa1a"),
        ("SCHPDEPL", "160mm", "vchoat2a"),
        ("SCHPDEPL", "160mmE", "vchoat2a"),
        ("HIND", "HINDPrimary", "vchoa1a"),
    ] {
        let cue = Cue {
            frame: 1,
            sequence: 0,
            kind: CueKind::WeaponFired {
                port: None,
                source: Handle(1),
                source_template: compiled.symbols.template(template).unwrap().0,
                ability: compiled.symbols.ability(ability).unwrap().0,
                source_pose: pose,
                facing: 0,
                target: None,
                aim: pose,
            },
        };
        let triggers = audio.triggers(&[cue]);
        assert_eq!(triggers.len(), 1, "{template} {ability}");
        assert_eq!(
            audio.sounds[triggers[0].sound as usize].asset, asset,
            "{template} {ability}"
        );
    }
    let transformed = Cue {
        frame: 1,
        sequence: 0,
        kind: CueKind::EntityTransformed {
            old_entity: Some(Handle(1)),
            old_template: compiled.symbols.template("SCHP").unwrap().0,
            old_pose: Some(pose),
            new_entity: Handle(2),
            new_template: compiled.symbols.template("SCHPDEPL").unwrap().0,
            new_pose: pose,
        },
    };
    let triggers = audio.triggers(&[transformed]);
    assert_eq!(triggers.len(), 1);
    assert_eq!(audio.sounds[triggers[0].sound as usize].asset, "vchodepa");
}

fn compile_skirmish_pack() -> (engine_schema::Compilation, PathBuf) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&path.join("rules.ini")).unwrap();
    let compiled = compile_layers(&sources.layers().collect::<Vec<_>>()).unwrap();
    (compiled, path)
}

fn flat_skirmish_sim(compiled: &engine_schema::Compilation, houses: u32) -> engine_sim::Sim {
    skirmish_with_side(compiled, houses, 0)
}
fn skirmish_with_side(
    compiled: &engine_schema::Compilation,
    houses: u32,
    side: u32,
) -> engine_sim::Sim {
    use engine_map::{StaticMap, TerrainCell};
    use std::sync::Arc;

    let cells = (0..32)
        .flat_map(|y| {
            (0..32).map(move |x| {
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
        .collect();
    let setup = (0..houses)
        .map(|alliance| engine_sim::HouseSetup { side, alliance })
        .collect();
    engine_sim::Sim::try_new_on_map(
        compiled.rules.clone(),
        setup,
        Arc::new(StaticMap::from_cells(cells).unwrap()),
    )
    .unwrap()
}

fn cell_pos(x: i32, y: i32) -> Position {
    Position {
        x: SimFixed::from_bits((i64::from(x) << 32) + (1 << 31)),
        y: SimFixed::from_bits((i64::from(y) << 32) + (1 << 31)),
    }
}

fn spawn_template(
    sim: &mut engine_sim::Sim,
    symbols: &engine_schema::Symbols,
    name: &str,
    house: HouseId,
    x: i32,
    y: i32,
) -> EntityId {
    let before: std::collections::BTreeSet<EntityId> = sim.entities().collect();
    sim.step(&[Command::Spawn {
        template: symbols.template(name).unwrap(),
        house,
        position: cell_pos(x, y),
    }])
    .unwrap();
    sim.entities()
        .find(|id| !before.contains(id))
        .expect("spawned entity")
}

fn place_building(
    sim: &mut engine_sim::Sim,
    symbols: &engine_schema::Symbols,
    name: &str,
    house: HouseId,
    x: i32,
    y: i32,
) -> EntityId {
    let id = spawn_template(sim, symbols, name, house, x, y);
    let place = symbols.ability("PlaceBuilding").unwrap();
    sim.step(&[Command::RequestAbility {
        house,
        caster: id.into(),
        ability: place,
    }])
    .unwrap();
    let cast = sim.cast_sessions(id).first().unwrap().id;
    sim.step(&[Command::SelectAbilityTarget {
        stage: 0,
        attempt: 0,
        house,
        caster: engine_sim::AbilityCaster::Entity(id),
        cast,
        target: AbilityTarget::Cell(CellCoord { x, y }),
    }])
    .unwrap();
    id
}

#[test]
fn skirmish_pack_parallel_defense_queue_rally_and_sort_weights() {
    use engine_schema::QueueManagerId;

    let (compiled, _) = compile_skirmish_pack();
    let symbols = &compiled.symbols;
    let button_weight = |name: &str| {
        let id = named_id(symbols, RuleKind::UiButton, name) as usize;
        compiled.rules.ui_buttons[id].sort_weight.unwrap()
    };
    assert!(button_weight("BuildGAPOWR") < button_weight("BuildGAWEAP"));
    assert!(button_weight("BuildGAWEAP") < button_weight("BuildGAAIRC"));
    assert!(button_weight("BuildGAPILL") < button_weight("BuildATESLA"));
    assert!(button_weight("TrainGI") < button_weight("TrainENGINEER"));
    assert!(button_weight("TrainCMIN") <= button_weight("TrainGTNK"));
    assert!(button_weight("TrainGTNK") < button_weight("TrainAMCV"));

    let mut sim = flat_skirmish_sim(&compiled, 2);
    let money = symbols.counter("Money").unwrap();
    sim.step(&[Command::AddCounter {
        target: ScopeTarget::House(PLAYER),
        counter: money,
        delta: 10_000,
    }])
    .unwrap();
    let yard = spawn_template(&mut sim, symbols, "GACNST", PLAYER, 10, 10);
    let _powr = place_building(&mut sim, symbols, "GAPOWR", PLAYER, 15, 10);
    let barracks = place_building(&mut sim, symbols, "GAPILE", PLAYER, 10, 16);

    sim.step(&[
        Command::RequestAbility {
            house: PLAYER,
            caster: yard.into(),
            ability: symbols.ability("BuildGAPOWR").unwrap(),
        },
        Command::RequestAbility {
            house: PLAYER,
            caster: yard.into(),
            ability: symbols.ability("BuildGAPILL").unwrap(),
        },
        Command::RequestAbility {
            house: PLAYER,
            caster: barracks.into(),
            ability: symbols.ability("TrainGI").unwrap(),
        },
    ])
    .unwrap();

    let building_q = QueueManagerId(named_id(symbols, RuleKind::QueueManager, "BuildingQueue"));
    let defense_q = QueueManagerId(named_id(symbols, RuleKind::QueueManager, "DefenseQueue"));
    assert_eq!(sim.house_production_queue(PLAYER, building_q).len(), 1);
    assert_eq!(sim.house_production_queue(PLAYER, defense_q).len(), 1);

    let gi_template = symbols.template("GI").unwrap();
    let mut spawned_gi = None;
    for _ in 0..200 {
        sim.step(&[]).unwrap();
        if let Some(gi) = sim
            .entities()
            .find(|&id| sim.template(id) == Some(gi_template))
        {
            spawned_gi = Some(gi);
            break;
        }
    }
    let gi = spawned_gi.expect("GI trained");
    let start_pos = sim.position(gi).unwrap();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    let moved_pos = sim.position(gi).unwrap();
    assert_ne!(
        moved_pos, start_pos,
        "TrainGI should rally toward RallyOffset"
    );
}

#[test]
fn skirmish_pack_damage_speed_and_nonflammable_trees() {
    let (compiled, _) = compile_skirmish_pack();
    let symbols = &compiled.symbols;
    assert!(compiled.rules.elevation_model.damage_by_delta.is_empty());
    assert!(compiled.rules.elevation_model.range_by_delta.is_empty());
    for name in [
        "Track",
        "GrizzlyTrack",
        "RhinoTrack",
        "FastWheels",
        "FlakTrack",
    ] {
        let id = named_id(symbols, RuleKind::Locomotor, name) as usize;
        let loco = &compiled.rules.locomotors[id];
        assert_eq!(loco.uphill_speed_factor, 1_i64 << 32, "{name} uphill");
        assert_eq!(loco.downhill_speed_factor, 1_i64 << 32, "{name} downhill");
    }

    let mut sim = flat_skirmish_sim(&compiled, 2);
    let healthy = spawn_template(&mut sim, symbols, "GTNK", PLAYER, 2, 4);
    let damaged = spawn_template(&mut sim, symbols, "GTNK", PLAYER, 2, 12);
    let enemy = spawn_template(&mut sim, symbols, "HTNK", HouseId(1), 6, 12);
    for _ in 0..200 {
        if sim.health(damaged).unwrap().0 <= 150 {
            break;
        }
        sim.step(&[Command::Attack {
            house: HouseId(1),
            entities: vec![enemy],
            target: damaged,
        }])
        .unwrap();
    }
    assert!(sim.health(damaged).unwrap().0 <= 150);
    assert!(sim.status_count(damaged).unwrap() >= 1);
    sim.step(&[Command::Despawn { entity: enemy }]).unwrap();

    let h_start = sim.position(healthy).unwrap().x;
    let d_start = sim.position(damaged).unwrap().x;
    sim.step(&[
        Command::Move {
            house: PLAYER,
            entities: vec![healthy],
            target: CellCoord { x: 20, y: 4 },
            append: false,
        },
        Command::Move {
            house: PLAYER,
            entities: vec![damaged],
            target: CellCoord { x: 20, y: 12 },
            append: false,
        },
    ])
    .unwrap();
    for _ in 0..20 {
        sim.step(&[]).unwrap();
    }
    let h_dist = sim.position(healthy).unwrap().x.to_bits() - h_start.to_bits();
    let d_dist = sim.position(damaged).unwrap().x.to_bits() - d_start.to_bits();
    assert!(h_dist > d_dist && d_dist > 0, "{h_dist} vs {d_dist}");

    let tree = spawn_template(&mut sim, symbols, "TREE01", PLAYER, 15, 22);
    let burner = spawn_template(&mut sim, symbols, "GTNK", HouseId(1), 13, 22);
    for _ in 0..70 {
        sim.step(&[]).unwrap();
    }
    assert_eq!(
        sim.health(tree).unwrap().0,
        200,
        "Auto-target must ignore TREE01"
    );
    sim.step(&[Command::ForceAttack {
        house: HouseId(1),
        entities: vec![burner],
        target: AbilityTarget::Cell(CellCoord { x: 15, y: 22 }),
    }])
    .unwrap();
    for _ in 0..40 {
        sim.step(&[]).unwrap();
        if sim.health(tree).unwrap().0 < 200 {
            break;
        }
    }
    let hp_after_hit = sim.health(tree).unwrap().0;
    assert!(hp_after_hit < 200);
    assert_eq!(sim.status_count(tree), Some(0));
    sim.step(&[Command::Stop {
        house: HouseId(1),
        entities: vec![burner],
    }])
    .unwrap();
    for _ in 0..110 {
        sim.step(&[]).unwrap();
    }
    assert!(sim.is_alive(tree));
    assert_eq!(
        sim.health(tree).unwrap().0,
        hp_after_hit,
        "tree must not burn after attack stops"
    );
}

#[test]
fn skirmish_pack_veterancy_tiers_and_projectile_kill_credit() {
    let (compiled, _) = compile_skirmish_pack();
    let symbols = &compiled.symbols;
    let xp_counter = symbols.counter("CombatXP").unwrap();
    let vet_tag = symbols.tag("Veteran").unwrap();
    let elite_tag = symbols.tag("Elite").unwrap();

    // Projectile kill credit via GTNK.
    let mut proj_sim = flat_skirmish_sim(&compiled, 2);
    let gtnk = spawn_template(&mut proj_sim, symbols, "GTNK", PLAYER, 10, 10);
    let victim = spawn_template(&mut proj_sim, symbols, "ENGINEER", HouseId(1), 13, 10);
    for _ in 0..400 {
        if !proj_sim.is_alive(victim) {
            break;
        }
        proj_sim
            .step(&[Command::Attack {
                house: PLAYER,
                entities: vec![gtnk],
                target: victim,
            }])
            .unwrap();
    }
    assert!(!proj_sim.is_alive(victim));
    assert_eq!(
        proj_sim.counter(ScopeTarget::Entity(gtnk), xp_counter),
        Some(500)
    );

    // A neutral wall is a Combatant but not a MatchAsset; its destruction grants no XP.
    let mut neutral_sim = flat_skirmish_sim(&compiled, 2);
    neutral_sim
        .step(&[Command::Spawn {
            template: symbols.template("NeutralMarker").unwrap(),
            house: HouseId(1),
            position: cell_pos(2, 2),
        }])
        .unwrap();
    let tank = spawn_template(&mut neutral_sim, symbols, "GTNK", PLAYER, 10, 10);
    let wall = spawn_template(&mut neutral_sim, symbols, "MapGAWALL", HouseId(1), 13, 10);
    for _ in 0..900 {
        if !neutral_sim.is_alive(wall) {
            break;
        }
        neutral_sim
            .step(&[Command::ForceAttack {
                house: PLAYER,
                entities: vec![tank],
                target: AbilityTarget::Cell(CellCoord { x: 13, y: 10 }),
            }])
            .unwrap();
    }
    assert!(
        !neutral_sim.is_alive(wall),
        "neutral wall must actually be destroyed"
    );
    assert_eq!(
        neutral_sim.counter(ScopeTarget::Entity(tank), xp_counter),
        Some(0)
    );

    // Value-based tier promotion + EliteSelfHeal.
    let mut sim = flat_skirmish_sim(&compiled, 2);
    let hero = spawn_template(&mut sim, symbols, "E2", PLAYER, 10, 10);
    let _enemy_reserve = spawn_template(&mut sim, symbols, "E2", HouseId(1), 28, 28);
    for kill in 1..=2 {
        let eng = spawn_template(&mut sim, symbols, "ENGINEER", HouseId(1), 13, 10);
        for _ in 0..400 {
            if !sim.is_alive(eng) {
                break;
            }
            sim.step(&[Command::Attack {
                house: PLAYER,
                entities: vec![hero],
                target: eng,
            }])
            .unwrap();
        }
        assert!(!sim.is_alive(eng), "kill {kill}");
        if kill == 1 {
            assert!(sim.has_tag(ScopeTarget::Entity(hero), vet_tag));
        }
    }
    assert_eq!(
        sim.counter(ScopeTarget::Entity(hero), xp_counter),
        Some(1000)
    );
    assert!(!sim.has_tag(ScopeTarget::Entity(hero), vet_tag));
    assert!(sim.has_tag(ScopeTarget::Entity(hero), elite_tag));

    let foe = spawn_template(&mut sim, symbols, "E2", HouseId(1), 13, 10);
    for _ in 0..60 {
        if sim.health(hero).unwrap().0 < 125 {
            break;
        }
        sim.step(&[Command::Attack {
            house: HouseId(1),
            entities: vec![foe],
            target: hero,
        }])
        .unwrap();
    }
    sim.step(&[Command::Despawn { entity: foe }]).unwrap();
    let hurt_hp = sim.health(hero).unwrap().0;
    assert!(hurt_hp < 125);
    for _ in 0..55 {
        sim.step(&[]).unwrap();
    }
    assert!(
        sim.health(hero).unwrap().0 > hurt_hp,
        "EliteSelfHeal should heal"
    );
}

#[test]
fn skirmish_pack_registers_base_and_unit_starts_once_per_house() {
    use engine_sim::HouseOutcome;
    let (compiled, _) = compile_skirmish_pack();
    let symbols = &compiled.symbols;
    for (friendly, enemy) in [("AMCV", "SMCV"), ("GI", "E2")] {
        let mut sim = flat_skirmish_sim(&compiled, 3);
        sim.step(&[Command::Spawn {
            template: symbols.template("NeutralMarker").unwrap(),
            house: HouseId(2),
            position: cell_pos(2, 2),
        }])
        .unwrap();
        sim.step(&[
            Command::Spawn {
                template: symbols.template(friendly).unwrap(),
                house: HouseId(0),
                position: cell_pos(5, 5),
            },
            Command::Spawn {
                template: symbols.template("GTNK").unwrap(),
                house: HouseId(0),
                position: cell_pos(8, 5),
            },
            Command::Spawn {
                template: symbols.template(enemy).unwrap(),
                house: HouseId(1),
                position: cell_pos(20, 20),
            },
            Command::Spawn {
                template: symbols.template("GI").unwrap(),
                house: HouseId(2),
                position: cell_pos(25, 25),
            },
        ])
        .unwrap();
        let living = symbols.counter("LivingHouses").unwrap();
        assert_eq!(
            sim.counter(ScopeTarget::Global, living),
            Some(2),
            "{friendly}"
        );
        assert_eq!(sim.house_outcome(HouseId(2)), Some(HouseOutcome::Defeated));
        let target = sim
            .entities()
            .find(|&id| sim.template(id) == Some(symbols.template(enemy).unwrap()))
            .unwrap();
        sim.step(&[Command::Despawn { entity: target }]).unwrap();
        sim.step(&[]).unwrap();
        assert_eq!(sim.house_outcome(HouseId(1)), Some(HouseOutcome::Defeated));
        assert_eq!(sim.counter(ScopeTarget::Global, living), Some(1));
        assert_eq!(
            sim.house_outcome(HouseId(0)),
            Some(HouseOutcome::Victorious)
        );
    }
}

#[test]
fn skirmish_pack_ffa_victory_ignores_neutral_house() {
    use engine_sim::HouseOutcome;

    let (compiled, _) = compile_skirmish_pack();
    let symbols = &compiled.symbols;
    let mut sim = flat_skirmish_sim(&compiled, 3);
    let _p0_cnst = spawn_template(&mut sim, symbols, "GACNST", HouseId(0), 6, 6);
    let p1_cnst = spawn_template(&mut sim, symbols, "NACNST", HouseId(1), 20, 20);
    sim.step(&[Command::Spawn {
        template: symbols.template("NeutralMarker").unwrap(),
        house: HouseId(2),
        position: cell_pos(2, 2),
    }])
    .unwrap();
    let attacker_a = spawn_template(&mut sim, symbols, "HTNK", HouseId(0), 16, 20);
    let attacker_b = spawn_template(&mut sim, symbols, "HTNK", HouseId(0), 16, 22);
    sim.step(&[]).unwrap();

    let living = symbols.counter("LivingHouses").unwrap();
    assert_eq!(sim.counter(ScopeTarget::Global, living), Some(2));
    assert_eq!(sim.house_outcome(HouseId(0)), Some(HouseOutcome::Active));
    assert_eq!(sim.house_outcome(HouseId(2)), Some(HouseOutcome::Defeated));

    for _ in 0..900 {
        if !sim.is_alive(p1_cnst) {
            break;
        }
        sim.step(&[Command::Attack {
            house: HouseId(0),
            entities: vec![attacker_a, attacker_b],
            target: p1_cnst,
        }])
        .unwrap();
    }
    sim.step(&[]).unwrap();
    assert!(!sim.is_alive(p1_cnst));
    assert_eq!(sim.house_outcome(HouseId(1)), Some(HouseOutcome::Defeated));
    assert_eq!(sim.counter(ScopeTarget::Global, living), Some(1));
    assert_eq!(
        sim.house_outcome(HouseId(0)),
        Some(HouseOutcome::Victorious)
    );
}

mod feedback;
mod field;
mod mechanics;
mod presentation;
mod radiation;
mod switch;
mod technology;
