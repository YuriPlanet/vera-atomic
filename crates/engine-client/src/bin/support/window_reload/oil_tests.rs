// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    tests::{prepare, rule},
    *,
};
use engine_map::{
    StaticMap, TerrainCell,
    native::MapHeader,
    retail::{LoadedMap, RetailObjects, StructureTypeMetadata, TerrainVisuals},
    theater::Theater,
};

#[test]
fn retail_reload_reuses_native_defaults_and_honors_authored_override() {
    let scene = SceneFile::parse("scene.ini", "[Retail]\nNeutralHouse=1\nNeutralTemplate=NeutralMarker\nOreResource=OreField\nGemResource=GemField\nOreAmount=1\nGemAmount=1\nOreOverlays=TIB01\nGemOverlays=GEM01\n[RetailStructure:CAOILD]\nTemplate=RetailCAOILD\nNativeFields=yes\n[House:0]\nSide=0\nAlliance=0\n[House:1]\nSide=1\nAlliance=1\n[Spawn:Scout]\nTemplate=Scout\nHouse=0\nCell=0,0\n").unwrap();
    let map = StaticMap::from_cells(
        (0..4)
            .flat_map(|y| {
                (0..4).map(move |x| {
                    (
                        CellCoord { x, y },
                        TerrainCell {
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
    let imported = LoadedMap {
        map,
        header: MapHeader {
            theater: "TEMPERATE".into(),
            size: [0, 0, 4, 4],
            local_size: [0, 0, 4, 4],
        },
        visuals: TerrainVisuals {
            theater: Theater::from_ini("theater", b"", "tem").unwrap(),
            cells: vec![],
        },
        objects: RetailObjects {
            structure_types: vec![StructureTypeMetadata {
                type_id: "CAOILD".into(),
                image: "OILART".into(),
                foundation: (2, 2),
                produce_cash_startup: 1000,
                produce_cash_amount: 20,
                produce_cash_delay: 100,
                cash_sources: [
                    "rulesmd.ini".into(),
                    "rulesmd.ini".into(),
                    "rulesmd.ini".into(),
                ],
            }],
            ..RetailObjects::default()
        },
    };
    let text = format!(
        "[Counter:Money]\nScope=House\nMin=0\nMax=10000\nInitial=0\n[Armor:ClassicStructure]\n[Tag:RetailCaptureTarget]\n[Entity:NeutralMarker]\nBlueprint=yes\nFootprint=Rect(1,1)\nEvents=ExcludeSceneryHouse\n[TileResource:OreField]\nCapacity=10\nInterval=10\n[TileResource:GemField]\nCapacity=10\nInterval=10\n{}",
        include_str!("../../../../scenarios/classic-ai/rules/retail-oil.ini")
    )
    .replace("\r\n", "\n")
    .replace('\n', "\r\n");
    assert!(!text.replace("\r\n", "").contains('\n'));
    let mut active =
        DemoSession::from_retail_scene(imported, rule(&text).as_ref(), &scene).unwrap();
    active.host.start_recording().unwrap();
    active.host.step(&[]).unwrap();
    let reload = SandboxReload {
        paths: ConfigPaths::default(),
        accepted: ConfigFiles {
            rules: rule(&text),
            ..Default::default()
        },
        scene: Some(scene),
        count: 0,
        asset_dir: PathBuf::new(),
        grid_assets: None,
        retail_plan: active.retail_plan(),
    };
    let equivalent = prepare(
        &reload,
        &active,
        ConfigFiles {
            rules: rule(&format!("; comment\n{text}")),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(equivalent.world.is_none());
    let section = "[Entity:RetailCAOILD]";
    assert_eq!(text.matches(section).count(), 1);
    let changed_text = text.replace(section, "[Entity:RetailCAOILD]\r\nProduceCashAmount=35");
    assert_ne!(
        changed_text, text,
        "the reload fixture must change the rule"
    );
    let changed = prepare(
        &reload,
        &active,
        ConfigFiles {
            rules: rule(&changed_text),
            ..Default::default()
        },
    )
    .unwrap();
    let restarted = changed.world.unwrap().session;
    assert_ne!(
        active.host.scenario_fingerprints().0,
        restarted.host.scenario_fingerprints().0
    );
    let template = restarted.host.symbols().template("RetailCAOILD").unwrap();
    assert_eq!(
        restarted.host.rules().templates()[template.0 as usize]
            .footprint
            .len(),
        4
    );
}
