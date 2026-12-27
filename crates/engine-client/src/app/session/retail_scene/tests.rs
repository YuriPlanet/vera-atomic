// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::app::scenario::scene::SceneFile;
use engine_map::{
    TerrainCell,
    native::{MapHeader, StructureRecord},
    retail::{OverlayRecord, RetailObjects, TerrainRecord, TerrainVisuals},
    theater::Theater,
};

const SCENE: &str = "[Retail]\nNeutralHouse=1\nNeutralTemplate=NeutralMarker\nOreResource=OreField\nGemResource=GemField\nOreAmount=40\nGemAmount=20\nOreOverlays=TIB01\nGemOverlays=GEM01\n[RetailWall:GAWALL]\nTemplate=Wall\nDamageLevels=3\n[RetailTerrain:TREE01]\nTemplate=Tree01\n[RetailStructure:CAOILD]\nTemplate=Derrick\n[RetailOwner:Neutral]\nHouse=1\n[House:0]\nSide=0\nAlliance=0\n[House:1]\nSide=1\nAlliance=1\n[Spawn:Scout]\nTemplate=Scout\nHouse=0\nCell=0,0\n";
const RULES: &str = "[Entity:Scout]\n[Entity:NeutralMarker]\nBlueprint=yes\nFootprint=Rect(1,1)\nEvents=Neutralize\n[Event:Neutralize]\nEvent=OnSpawn\nEffect=Eff_DefeatHouse(OwnerHouse),Eff_DestroyEntity(Self)\n[Entity:Wall]\nVitality.MaxHP=300\nFootprint=Rect(1,1)\n[Entity:Tree01]\nVitality.MaxHP=200\nFootprint=Rect(1,1)\n[Entity:Derrick]\nVitality.MaxHP=200\nFootprint=Rect(1,1)\n[TileResource:OreField]\nCapacity=200\nInterval=4\nGrowth=1\nSpread=0\nCells=Cell(7,3,10)\n[TileResource:GemField]\nCapacity=100\nInterval=4\nCells=Cell(6,3,10)\n";

pub(in crate::app::session) fn fixture() -> LoadedMap {
    let map = StaticMap::from_cells(
        (0..4)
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
    let overlay = |x, name: &str, wall, tiberium, data, entity_selected: bool| OverlayRecord {
        cell: CellCoord { x, y: 1 },
        id: 1,
        name: Some(name.into()),
        data: Some(data),
        wall,
        tiberium,
        crate_type: false,
        entity_selected: entity_selected.then_some(OverlayEntityKind::Wall),
    };
    LoadedMap {
        lighting: None,
        map,
        header: MapHeader {
            theater: "TEMPERATE".into(),
            size: [0, 0, 8, 4],
            local_size: [0, 0, 8, 4],
        },
        visuals: TerrainVisuals {
            theater: Theater::from_ini("theater", b"", "tem").unwrap(),
            cells: vec![],
        },
        objects: RetailObjects {
            overlays: vec![
                overlay(1, "tib01", false, true, 7, false),
                overlay(2, "gem01", false, true, 7, false),
                overlay(3, "gawall", true, false, 0x10, true),
            ],
            terrain: vec![TerrainRecord {
                cell: CellCoord { x: 4, y: 1 },
                name: "TREE01".into(),
                entity_selected: true,
            }],
            structures: vec![StructureRecord {
                key: "0".into(),
                owner: "Neutral".into(),
                type_id: "CAOILD".into(),
                health: 128,
                cell: CellCoord { x: 5, y: 1 },
                facing: 64,
            }],
        },
    }
}

#[test]
fn imported_density_is_one_based_clamped_and_falls_back_only_when_absent() {
    let text = SCENE.replace("[Retail]", "[Retail]\nDensityLevels=12");
    let scene = SceneFile::parse("scene.ini", &text).unwrap();
    for n in 0..12 {
        let mut map = fixture();
        map.objects.overlays[0].data = Some(n);
        map.objects.overlays[1].data = Some(11 - n);
        let plan = RetailPlan::new(&map, &scene).unwrap();
        assert_eq!(plan.ore[0].1, i64::from(n) + 1);
        assert_eq!(plan.gems[0].1, 12 - i64::from(n));
    }
    let mut map = fixture();
    map.objects.overlays[0].data = None;
    map.objects.overlays[1].data = Some(255);
    let plan = RetailPlan::new(&map, &scene).unwrap();
    assert_eq!(plan.ore[0].1, 40);
    assert_eq!(plan.gems[0].1, 12);
}

#[test]
fn typed_records_replace_only_selected_resources_and_replay() {
    let scene = SceneFile::parse("scene.ini", SCENE).unwrap();
    let rules = RuleLayerFile::new("rules.ini".into(), RULES.into());
    let mut session = ScenarioSession::from_retail_scene(fixture(), Some(&rules), &scene).unwrap();
    let sim = session.host.sim();
    let find = |name: &str| {
        let template = session.host.symbols().template(name).unwrap();
        sim.entities()
            .find(|&entity| sim.template(entity) == Some(template))
            .unwrap()
    };
    assert_eq!(sim.health(find("Wall")), Some((200, 300)));
    assert_eq!(sim.health(find("Tree01")), Some((200, 200)));
    assert_eq!(sim.health(find("Derrick")), Some((100, 200)));
    assert_eq!(sim.facing(find("Derrick")), Some(57344));
    assert_eq!(
        sim.house_outcome(HouseId(1)),
        Some(engine_sim::HouseOutcome::Defeated)
    );
    let mut resources = Vec::new();
    sim.visit_tile_resources(|item| resources.push((item.cell, item.amount)));
    resources.sort_unstable();
    assert_eq!(
        resources,
        [
            (CellCoord { x: 1, y: 1 }, 40),
            (CellCoord { x: 2, y: 1 }, 20)
        ]
    );
    session.host.start_recording().unwrap();
    for _ in 0..8 {
        session.host.step(&[]).unwrap();
    }
    let replay = session.host.finish_recording().unwrap();
    assert_eq!(
        session.host.verify(&replay).unwrap().last().copied(),
        Some(session.host.sim().state_hash())
    );
    let mut resources = Vec::new();
    session
        .host
        .sim()
        .visit_tile_resources(|item| resources.push((item.cell, item.amount)));
    assert_eq!(resources.len(), 2);
    assert!(
        resources
            .iter()
            .any(|(cell, amount)| *cell == CellCoord { x: 1, y: 1 } && *amount > 40)
    );
}

#[test]
fn selected_records_fail_instead_of_being_silently_dropped() {
    let scene = SceneFile::parse("scene.ini", SCENE).unwrap();
    let rules = RuleLayerFile::new("rules.ini".into(), RULES.into());
    let mut imported = fixture();
    imported.objects.overlays[2].data = Some(0x30);
    assert!(ScenarioSession::from_retail_scene(imported, Some(&rules), &scene).is_err());
    let mut imported = fixture();
    imported.objects.terrain[0].cell = imported.objects.overlays[2].cell;
    assert!(ScenarioSession::from_retail_scene(imported, Some(&rules), &scene).is_err());
    let mut imported = fixture();
    imported.objects.structures[0].owner = "Unknown".into();
    assert!(ScenarioSession::from_retail_scene(imported, Some(&rules), &scene).is_err());
    let bad = format!("{SCENE}\n[RetailWall:NAWALL]\nTemplate=Wall\nDamageLevels=2\n");
    let bad = SceneFile::parse("scene.ini", &bad).unwrap();
    assert!(ScenarioSession::from_retail_scene(fixture(), Some(&rules), &bad).is_err());
}

#[test]
fn missing_overlay_data_starts_selected_wall_intact() {
    let scene = SceneFile::parse("scene.ini", SCENE).unwrap();
    let rules = RuleLayerFile::new("rules.ini".into(), RULES.into());
    let mut imported = fixture();
    imported.objects.overlays[2].data = None;
    let session = ScenarioSession::from_retail_scene(imported, Some(&rules), &scene).unwrap();
    let wall = session.host.symbols().template("Wall").unwrap();
    let entity = session
        .host
        .sim()
        .entities()
        .find(|&id| session.host.sim().template(id) == Some(wall))
        .unwrap();
    assert_eq!(session.host.sim().health(entity), Some((300, 300)));
}

#[test]
fn one_overlay_cannot_create_two_authorities() {
    let rules = RuleLayerFile::new("rules.ini".into(), RULES.into());
    let scene = SceneFile::parse(
        "scene.ini",
        &SCENE.replace("OreOverlays=TIB01", "OreOverlays=TIB01,GAWALL"),
    )
    .unwrap();
    let mut imported = fixture();
    imported.objects.overlays[2].tiberium = true;
    assert!(ScenarioSession::from_retail_scene(imported, Some(&rules), &scene).is_err());

    let scene = SceneFile::parse(
        "scene.ini",
        &SCENE.replace("GemOverlays=GEM01", "GemOverlays=GEM01,TIB01"),
    )
    .unwrap();
    assert!(ScenarioSession::from_retail_scene(fixture(), Some(&rules), &scene).is_err());

    let scene = SceneFile::parse("scene.ini", SCENE).unwrap();
    let mut imported = fixture();
    imported.objects.overlays[0].cell = imported.objects.overlays[2].cell;
    assert!(ScenarioSession::from_retail_scene(imported, Some(&rules), &scene).is_ok());
}

#[test]
fn selected_wall_and_tree_require_ground_occupying_templates() {
    let scene = SceneFile::parse("scene.ini", SCENE).unwrap();
    for (template, selected_index) in [("Tree01", 0), ("Wall", 2)] {
        let original = format!("[Entity:{template}]\n");
        let replacement = format!("[Entity:{template}]\nLocomotor=Air\n");
        let input = format!(
            "{}\n[Locomotor:Air]\nMode=Flight\nSpeedPerTick=0.78125\nGravity=0.5\n",
            RULES.replace(&original, &replacement)
        );
        let rules = RuleLayerFile::new("rules.ini".into(), input);
        let mut control = fixture();
        if template == "Tree01" {
            control.objects.terrain[selected_index].entity_selected = false;
        } else {
            control.objects.overlays[selected_index].entity_selected = None;
        }
        assert!(ScenarioSession::from_retail_scene(control, Some(&rules), &scene).is_ok());
        let error = ScenarioSession::from_retail_scene(fixture(), Some(&rules), &scene)
            .err()
            .expect("non-ground mapping must be rejected");
        assert!(error.to_string().contains("must occupy ground"));
    }
}

#[test]
#[ignore = "reads the installed retail archives from VERA_ASSET_ROOT"]
fn retail_actual_anytown_preserves_mapped_deposits_and_scenery() {
    let root =
        std::path::PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").expect("retail assets"));
    let classic =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/classic-rules");
    let scene = SceneFile::read(&classic.join("retail-scene.ini")).unwrap();
    let rules = RuleLayerFile::read(&classic.join("retail-rules.ini")).unwrap();
    let imported = crate::app::retail::load_retail_scene_map(
        &root,
        "multimd.mix",
        "XMP03T4.MAP",
        &scene.retail().unwrap().projection(),
    )
    .unwrap();
    assert_eq!(imported.map.cells().count(), 10_286);
    assert_eq!(imported.objects.structures.len(), 80);
    assert_eq!(
        imported
            .objects
            .structures
            .iter()
            .filter(|row| imported.map.cell(row.cell).is_some())
            .count(),
        79
    );
    let plan = RetailPlan::new(&imported, &scene).unwrap();
    assert_eq!(plan.ore.len(), 305);
    assert_eq!(plan.gems.len(), 165);
    let expected_ore: Vec<_> = plan.ore.iter().map(|&(c, _)| c).collect();
    let expected_scenery = plan.objects.len();
    assert_eq!(expected_scenery, 607);
    let walls = imported
        .objects
        .overlays
        .iter()
        .filter(|row| row.entity_selected == Some(OverlayEntityKind::Wall))
        .count();
    assert_eq!(walls, 95);
    for (name, count) in [("cafncb", 45), ("cafncw", 23), ("cakrmw", 27)] {
        assert_eq!(
            imported
                .objects
                .overlays
                .iter()
                .filter(|row| row.entity_selected == Some(OverlayEntityKind::Wall)
                    && row.name.as_deref() == Some(name))
                .count(),
            count
        );
    }
    let trees = imported
        .objects
        .terrain
        .iter()
        .filter(|row| row.entity_selected && row.name.to_ascii_uppercase().starts_with("TREE"))
        .count();
    assert_eq!(trees, 504);
    for name in ["TIBTRE01", "TIBTRE02"] {
        assert_eq!(
            imported
                .objects
                .terrain
                .iter()
                .filter(|row| row.entity_selected && row.name.eq_ignore_ascii_case(name))
                .count(),
            4,
            "one entity selected for each {name} record"
        );
    }
    for row in
        imported.objects.terrain.iter().filter(|row| {
            row.entity_selected && row.name.to_ascii_uppercase().starts_with("TIBTRE")
        })
    {
        assert!(
            !imported.map.cell(row.cell).unwrap().blocked,
            "selected source must not retain a static blocker"
        );
    }
    let crates = imported
        .objects
        .overlays
        .iter()
        .filter(|row| row.entity_selected == Some(OverlayEntityKind::Crate))
        .count();
    println!(
        "map_cells={} ore={} gems={} walls={} trees={} mineral_sources=8 crates={} structures={} mapped_entities={}",
        imported.map.cells().count(),
        plan.ore.len(),
        plan.gems.len(),
        walls,
        trees,
        crates,
        imported.objects.structures.len(),
        expected_scenery
    );
    let mut session = ScenarioSession::from_retail_scene(imported, Some(&rules), &scene).unwrap();
    // Four authored units and the marker are handled separately; marker destroys itself.
    assert_eq!(session.host.sim().entities().count(), expected_scenery + 4);
    for name in ["RetailTIBTRE01", "RetailTIBTRE02"] {
        let template = session.host.symbols().template(name).unwrap();
        assert_eq!(
            session
                .host
                .sim()
                .entities()
                .filter(|&id| session.host.sim().template(id) == Some(template))
                .count(),
            4
        );
    }
    for _ in 0..4 {
        session.host.step(&[]).unwrap();
    }
    let ore = session
        .host
        .symbols()
        .iter()
        .find(|symbol| symbol.kind == RuleKind::TileResource && symbol.name == "OreField")
        .unwrap()
        .id;
    let mut actual = Vec::new();
    session.host.sim().visit_tile_resources(|cell| {
        if cell.resource.0 == ore {
            assert_eq!(cell.amount, 101);
            actual.push(cell.cell);
        }
    });
    actual.sort_unstable_by_key(|cell| (cell.y, cell.x));
    assert_eq!(actual, expected_ore);
    let mut replay_session =
        ScenarioSession::load_scene(&root, "multimd.mix", "XMP03T4.MAP", Some(&rules), &scene)
            .unwrap();
    let replay = replay_session.record_empty(3).unwrap();
    let verified = ScenarioSession::verify_retail(
        &root,
        "multimd.mix",
        "XMP03T4.MAP",
        &replay,
        Some(&rules),
        Some(&scene),
    )
    .unwrap();
    assert_eq!(
        verified.last().copied(),
        Some(replay_session.host.sim().state_hash())
    );
}

#[test]
fn configured_land_and_water_crates_preserve_independent_resource_layer() {
    let text = format!(
        "{SCENE}\n[RetailCrate:CRATE]\nTemplate=LandBox\nSurface=Land\n[RetailCrate:WCRATE]\nTemplate=WaterBox\nSurface=Water\n"
    );
    let scene = SceneFile::parse("scene.ini", &text).unwrap();
    let rule_text = format!(
        "{RULES}\n[Entity:LandBox]\nOccupiesCell=no\n[Entity:WaterBox]\nFootprint.Surfaces=Water\nOccupiesCell=no\n"
    );
    let rules = RuleLayerFile::new("rules.ini".into(), rule_text.clone());
    let make = || {
        let mut imported = fixture();
        imported.map = StaticMap::from_cells(
            imported
                .map
                .cells()
                .map(|(cell, mut terrain)| {
                    if cell == (CellCoord { x: 6, y: 1 }) {
                        terrain.land_type = 3;
                    }
                    (cell, terrain)
                })
                .collect(),
        )
        .unwrap();
        for (cell, name) in [
            (CellCoord { x: 1, y: 1 }, "crate"),
            (CellCoord { x: 6, y: 1 }, "wcrate"),
        ] {
            imported.objects.overlays.push(OverlayRecord {
                cell,
                id: 2,
                name: Some(name.into()),
                data: None,
                wall: false,
                tiberium: false,
                crate_type: true,
                entity_selected: Some(OverlayEntityKind::Crate),
            });
        }
        imported
    };
    // A native authored pickup survives match assembly alongside a filtered retail crate.
    let mut mixed = make();
    mixed.objects.overlays.last_mut().unwrap().entity_selected =
        Some(OverlayEntityKind::AuthoredPickup);
    let plan = RetailPlan::from_config(&mixed, scene.retail().unwrap(), true).unwrap();
    let pickups = plan
        .objects
        .iter()
        .filter(|object| matches!(object.kind, RetailSpawnKind::Crate))
        .map(|object| object.template.as_str())
        .collect::<Vec<_>>();
    assert_eq!(pickups, ["WaterBox"]);
    let session = ScenarioSession::from_retail_scene(make(), Some(&rules), &scene).unwrap();
    for name in ["LandBox", "WaterBox"] {
        let template = session.host.symbols().template(name).unwrap();
        assert!(
            session
                .host
                .sim()
                .entities()
                .any(|id| session.host.sim().template(id) == Some(template))
        );
    }
    let mut ore = Vec::new();
    session
        .host
        .sim()
        .visit_tile_resources(|view| ore.push(view.cell));
    assert!(ore.contains(&CellCoord { x: 1, y: 1 }));
    let wrong =
        SceneFile::parse("scene.ini", &text.replace("Surface=Water", "Surface=Land")).unwrap();
    assert!(ScenarioSession::from_retail_scene(make(), Some(&rules), &wrong).is_err());
    let wrong = RuleLayerFile::new(
        "bad.ini".into(),
        rule_text.replace(
            "[Entity:LandBox]\nOccupiesCell=no",
            "[Entity:LandBox]\nOccupiesCell=yes",
        ),
    );
    assert!(ScenarioSession::from_retail_scene(make(), Some(&wrong), &scene).is_err());
    let wrong = RuleLayerFile::new(
        "bad.ini".into(),
        rule_text.replace("[Entity:Wall]\n", "[Entity:Wall]\nOccupiesCell=no\n"),
    );
    assert!(ScenarioSession::from_retail_scene(make(), Some(&wrong), &scene).is_err());
    let flying = RuleLayerFile::new(
        "bad.ini".into(),
        format!(
            "{}\n[Locomotor:Air]\nMode=Flight\nSpeedPerTick=0.78125\nGravity=0.5\n",
            rule_text.replace(
                "[Entity:LandBox]\nOccupiesCell=no",
                "[Entity:LandBox]\nOccupiesCell=no\nLocomotor=Air"
            )
        ),
    );
    let mut control = make();
    let index = control.objects.overlays.len() - 2;
    control.objects.overlays[index].entity_selected = None;
    assert!(ScenarioSession::from_retail_scene(control, Some(&flying), &scene).is_ok());
    let error = ScenarioSession::from_retail_scene(make(), Some(&flying), &scene)
        .err()
        .expect("flying crate must be rejected");
    assert!(error.to_string().contains("must occupy ground"));
    let mut mixed = make();
    mixed.objects.overlays.last_mut().unwrap().tiberium = true;
    let mixed_scene = SceneFile::parse(
        "scene.ini",
        &text.replace("OreOverlays=TIB01", "OreOverlays=TIB01,WCRATE"),
    )
    .unwrap();
    assert!(ScenarioSession::from_retail_scene(mixed, Some(&rules), &mixed_scene).is_err());
}

#[test]
fn mapped_mineral_source_seeds_then_stops_after_removal() {
    let text = format!("{SCENE}\n[RetailTerrain:TIBTRE01]\nTemplate=RetailTIBTRE01\n");
    let scene = SceneFile::parse("scene.ini", &text).unwrap();
    let rules_with_tree_tag = RULES.replace(
        "[Entity:Tree01]\n",
        "[Tag:RetailTree]\n[Entity:Tree01]\nTags=RetailTree\n",
    );
    let layer = RuleLayerFile::new(
        "rules.ini".into(),
        format!(
            "{rules_with_tree_tag}\n{}",
            include_str!("../../../../tests/fixtures/classic-rules/retail-mineral.ini")
        ),
    );
    let mut imported = fixture();
    let source_cell = CellCoord { x: 6, y: 2 };
    imported.objects.terrain.push(TerrainRecord {
        cell: source_cell,
        name: "TIBTRE01".into(),
        entity_selected: true,
    });
    let mut session = ScenarioSession::from_retail_scene(imported, Some(&layer), &scene).unwrap();
    let template = session.host.symbols().template("RetailTIBTRE01").unwrap();
    let source = session
        .host
        .sim()
        .entities()
        .find(|&id| session.host.sim().template(id) == Some(template))
        .unwrap();
    assert_eq!(
        session.host.sim().position(source).unwrap().cell_floor(),
        source_cell
    );
    let ore = engine_schema::TileResourceId(
        session
            .host
            .symbols()
            .iter()
            .find(|symbol| symbol.kind == RuleKind::TileResource && symbol.name == "OreField")
            .unwrap()
            .id,
    );
    let ore_cells = |session: &ScenarioSession| {
        let mut cells = Vec::new();
        session.host.sim().visit_tile_resources(|view| {
            if view.resource == ore {
                cells.push((view.cell, view.amount));
            }
        });
        cells.sort_unstable_by_key(|(cell, _)| (cell.y, cell.x));
        cells
    };
    assert_eq!(ore_cells(&session), [(CellCoord { x: 1, y: 1 }, 40)]);
    session.host.start_recording().unwrap();
    while session.host.sim().frame() < 3000 && ore_cells(&session).len() == 1 {
        session.host.step(&[]).unwrap();
    }
    let seeded = ore_cells(&session);
    assert_eq!(seeded.len(), 2);
    let &(seeded_cell, seeded_amount) = seeded
        .iter()
        .find(|(cell, _)| *cell != CellCoord { x: 1, y: 1 })
        .unwrap();
    assert_eq!(seeded_amount, 4, "the source writes its configured amount");
    assert!(
        (seeded_cell.x - source_cell.x).abs() <= 1
            && (seeded_cell.y - source_cell.y).abs() <= 1
            && seeded_cell != source_cell
    );
    session
        .host
        .step(&[Command::Despawn { entity: source }])
        .unwrap();
    assert!(!session.host.sim().is_alive(source));
    let scout = session.host.symbols().template("Scout").unwrap();
    session
        .host
        .step(&[Command::Spawn {
            template: scout,
            house: HouseId(0),
            position: Position {
                x: center_coordinate(source_cell.x),
                y: center_coordinate(source_cell.y),
            },
        }])
        .unwrap();
    assert!(session.host.sim().entities().any(|id| {
        session.host.sim().template(id) == Some(scout)
            && session
                .host
                .sim()
                .position(id)
                .is_some_and(|position| position.cell_floor() == source_cell)
    }));
    while session.host.sim().frame() < 370 {
        session.host.step(&[]).unwrap();
    }
    let after = ore_cells(&session);
    assert_eq!(
        after.len(),
        2,
        "a removed source must not seed another cell"
    );
    assert!(
        session
            .host
            .sim()
            .tile_resource(seeded_cell, ore)
            .is_some_and(|amount| amount > seeded_amount),
        "already seeded ore keeps its independent growth timer"
    );
    let replay = session.host.finish_recording().unwrap();
    assert_eq!(
        session.host.verify(&replay).unwrap().last().copied(),
        Some(session.host.sim().state_hash())
    );
}
