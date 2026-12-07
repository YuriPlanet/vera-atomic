// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Window reload and presentation behavior on a map with retained outside cells.
use super::tests::{prepare, rule};
use super::*;
use engine_map::{
    CellCoord, StaticMap, TerrainCell,
    native::{MapHeader, StructureRecord},
    retail::{LoadedMap, RetailObjects, TerrainVisuals},
    theater::Theater,
};
use engine_math::SimFixed;
use engine_sim::{Command, HouseId, Position};
use std::sync::Arc;

const SCENE: &str = "\
[Retail]\nNeutralHouse=1\nNeutralTemplate=NeutralMarker\nOreResource=OreField\nGemResource=GemField\nOreAmount=1\nGemAmount=1\nOreOverlays=TIB01\nGemOverlays=GEM01\n\
[RetailStructure:BUILDING]\nTemplate=Building\n[RetailStructure:EDGE]\nTemplate=EdgeBuilding\n[RetailOwner:Neutral]\nHouse=1\n\
[House:0]\nSide=0\nAlliance=0\n[House:1]\nSide=0\nAlliance=1\n\
[Spawn:Scout]\nTemplate=Scout\nHouse=0\nCell=0,0\n";
const RULES: &str = "\
[Tag:PermitA]\n[Tag:PermitB]\n[Pathfinding]\nOutsidePlayableTag=PermitA\n\
[Entity:NeutralMarker]\nBlueprint=yes\nFootprint=Rect(1,1)\nEvents=Neutralize\n\
[Event:Neutralize]\nEvent=OnSpawn\nEffect=Eff_DefeatHouse(OwnerHouse),Eff_DestroyEntity(Self)\n\
[Entity:Building]\nFootprint=Rect(2,1)\n[Entity:EdgeBuilding]\nFootprint=Rect(2,1)\nVitality.MaxHP=100\n[Entity:OutsideUnit]\nTags=PermitA\n\
[TileResource:OreField]\nCapacity=10\nInterval=10\n\
[TileResource:GemField]\nCapacity=10\nInterval=10\n";

fn retained() -> (SandboxReload, ScenarioSession) {
    let scene = SceneFile::parse("scene.ini", SCENE).unwrap();
    let tile = |blocked| TerrainCell {
        height: 0,
        blocked,
        edges: 15,
        land_type: 0,
    };
    let map = StaticMap::from_cells_with_playability(vec![
        (CellCoord { x: 0, y: 0 }, tile(false), true),
        (CellCoord { x: 0, y: 1 }, tile(false), true),
        (CellCoord { x: 1, y: 0 }, tile(true), false),
        (CellCoord { x: 1, y: 1 }, tile(false), false),
        (CellCoord { x: 2, y: 0 }, tile(true), false),
        (CellCoord { x: 3, y: 0 }, tile(false), false),
    ])
    .unwrap()
    .with_outside_structure_only(&[CellCoord { x: 1, y: 0 }]);
    let imported = LoadedMap {
        map,
        header: MapHeader {
            theater: "TEMPERATE".into(),
            size: [0, 0, 20, 20],
            local_size: [0, 0, 20, 20],
        },
        visuals: TerrainVisuals {
            theater: Theater::from_ini("theater.ini", b"", "tem").unwrap(),
            cells: vec![],
        },
        objects: RetailObjects {
            structures: vec![
                StructureRecord {
                    key: "0".into(),
                    owner: "Neutral".into(),
                    type_id: "BUILDING".into(),
                    health: 256,
                    cell: CellCoord { x: 1, y: 0 },
                    facing: 0,
                },
                StructureRecord {
                    key: "1".into(),
                    owner: "Neutral".into(),
                    type_id: "EDGE".into(),
                    health: 256,
                    cell: CellCoord { x: 0, y: 1 },
                    facing: 0,
                },
            ],
            ..RetailObjects::default()
        },
    };
    let mut session =
        ScenarioSession::from_retail_scene(imported, rule(RULES).as_ref(), &scene).unwrap();
    session.host.start_recording().unwrap();
    let reload = SandboxReload {
        paths: ConfigPaths::default(),
        accepted: ConfigFiles {
            rules: rule(RULES),
            ..Default::default()
        },
        scene: Some(scene),
        count: 0,
        sources: None,
        retail_plan: session.retail_plan(),
    };
    (reload, session)
}

#[test]
fn outside_reload_allows_equivalent_footprints_and_requires_reopen_for_changed_cells() {
    let (reload, active) = retained();
    let retagged = prepare(
        &reload,
        &active,
        ConfigFiles {
            rules: rule(&RULES.replace("OutsidePlayableTag=PermitA", "OutsidePlayableTag=PermitB")),
            ..Default::default()
        },
    )
    .unwrap()
    .world
    .unwrap()
    .session;
    assert!(Arc::ptr_eq(
        &active.host.shared_map(),
        &retagged.host.shared_map()
    ));

    let disabled = prepare(
        &reload,
        &active,
        ConfigFiles {
            rules: rule(&RULES.replace("OutsidePlayableTag=PermitA\n", "")),
            ..Default::default()
        },
    )
    .unwrap()
    .world
    .unwrap()
    .session;
    assert_eq!(disabled.host.rules().pathfinding.outside_playable_tag, None);
    assert!(Arc::ptr_eq(
        &active.host.shared_map(),
        &disabled.host.shared_map()
    ));

    // An inside anchor owns its own crossing footprint, so changing it is not a static-map change.
    let inside_changed = prepare(
        &reload,
        &active,
        ConfigFiles {
            rules: rule(&RULES.replace(
                "[Entity:EdgeBuilding]\nFootprint=Rect(2,1)",
                "[Entity:EdgeBuilding]\nFootprint=Rect(1,1)",
            )),
            ..Default::default()
        },
    )
    .unwrap()
    .world
    .unwrap()
    .session;
    assert!(Arc::ptr_eq(
        &active.host.shared_map(),
        &inside_changed.host.shared_map()
    ));

    // (2,0) is blocked independently by terrain: removing it changes no static geometry.
    let same = prepare(
        &reload,
        &active,
        ConfigFiles {
            rules: rule(&RULES.replace(
                "[Entity:Building]\nFootprint=Rect(2,1)",
                "[Entity:Building]\nFootprint=Rect(1,1)",
            )),
            ..Default::default()
        },
    )
    .unwrap()
    .world
    .unwrap()
    .session;
    assert!(Arc::ptr_eq(
        &active.host.shared_map(),
        &same.host.shared_map()
    ));

    let changed = prepare(
        &reload,
        &active,
        ConfigFiles {
            rules: rule(&RULES.replace(
                "[Entity:Building]\nFootprint=Rect(2,1)",
                "[Entity:Building]\nFootprint=Rect(3,1)",
            )),
            ..Default::default()
        },
    )
    .err()
    .expect("the outside walkable cell would become blocked");
    assert!(
        changed
            .to_string()
            .contains("outside structure footprints changed")
    );
}

#[test]
fn outside_terrain_and_objects_are_clipped_from_window_packets() {
    let (_, mut session) = retained();
    let host = &mut session.host;
    assert!(host.map().retains_outside_playable());
    let bounds = host.map().playable_bounds().unwrap();
    assert_eq!(
        (bounds.min(), bounds.width(), bounds.height()),
        (CellCoord { x: 0, y: 0 }, 1, 2)
    );
    assert_eq!(host.terrain().cells.len(), 2);
    let building = host.symbols().template("Building").unwrap();
    assert!(
        host.sim()
            .entities()
            .all(|id| host.sim().template(id) != Some(building))
    );
    let edge = host.symbols().template("EdgeBuilding").unwrap();
    let edge_id = host
        .sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(edge))
        .expect("inside-anchored building must spawn");
    assert!(
        host.snapshot()
            .entities
            .iter()
            .any(|entity| entity.handle.0 == edge_id.to_wire())
    );
    let template = host.symbols().template("OutsideUnit").unwrap();
    host.step(&[Command::Spawn {
        template,
        house: HouseId(0),
        position: Position {
            x: SimFixed::from_bits((3_i64 << 32) + (1_i64 << 31)),
            y: SimFixed::from_bits(1_i64 << 31),
        },
    }])
    .unwrap();
    let id = host
        .sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(template))
        .expect("outside unit must exist in simulation");
    assert!(
        host.snapshot()
            .entities
            .iter()
            .all(|entity| entity.handle.0 != id.to_wire())
    );
    let index = crate::terrain::TerrainIndex::new(host.terrain());
    assert_eq!(index.cell_bounds(), Some(((0, 0), (0, 1))));
}
