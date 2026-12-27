// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::app::scenario::scene::SceneFile;
use engine_assets::{ArchiveSource, AssetError, SharedBytes};
use engine_sim::{AbilityTarget, EntityId, ScopeTarget};
use std::sync::Arc;

const MAP: &str = "[Map]\nTheater=TEMPERATE\nSize=0,0,20,20\nLocalSize=0,0,20,20\n[Basic]\nNewINIFormat=4\n[IsoMapPack5]\n1=jACIAJkMAA0AAAAAAAAAAA0ADQAAAAAAAAAADgANAAAAAAAAAAAMAA4AAAAAAAAAAA0ADgAAAAAAAAAADgAOAAAAAAAAAAAMAA8AAAAAAAAAAA0ADwAAAAAAAAAADgAPAAAAAAAAAAAPAA0AAAAAAAAAAA8ADgAAAAAAAAAADwAPAAAAAAAAAAAAAAAAEQAA\n[CAOILD]\nProduceCashStartup=9999\nProduceCashAmount=999\nProduceCashDelay=1\n[Structures]\n0=Neutral,CAOILD,256,12,13,64\n";
const SCENE: &str = "[Retail]\nNeutralHouse=2\nNeutralTemplate=NeutralMarker\nOreResource=OreField\nGemResource=GemField\nOreAmount=1\nGemAmount=1\nOreOverlays=TIB01\nGemOverlays=GEM01\n[RetailStructure:CAOILD]\nTemplate=RetailCAOILD\n[RetailOwner:Neutral]\nHouse=2\n[House:0]\nSide=0\nAlliance=0\n[House:1]\nSide=1\nAlliance=1\n[House:2]\nSide=2\nAlliance=2\n[Spawn:A]\nTemplate=Captor\nHouse=0\nCell=14,13\n[Spawn:B]\nTemplate=Captor\nHouse=1\nCell=14,14\n[Spawn:C]\nTemplate=Captor\nHouse=0\nCell=15,15\n";
const RULES: &str = "[Counter:Money]\nScope=House\nMin=0\nMax=100000\nInitial=0\n[Armor:ClassicStructure]\n[Entity:NeutralMarker]\nBlueprint=yes\nFootprint=Rect(1,1)\nEvents=ExcludeSceneryHouse\n[Entity:Captor]\nAbilities=RetailCapture\n[TileResource:OreField]\nCapacity=100\nInterval=10\n[TileResource:GemField]\nCapacity=100\nInterval=10\n";

struct Source;
impl ArchiveSource for Source {
    fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
        let bytes = match name.to_ascii_lowercase().as_str() {
            "rulesmd.ini" => b"[Clear]\nTrack=1\n[CAOILD]\nImage=OILART\nProduceCashStartup=8888\nProduceCashAmount=888\nProduceCashDelay=1\n".to_vec(),
            "temperatmd.ini" => b"[General]\nClearTile=0\n[TileSet0000]\nTilesInSet=1\nFileName=tile\n".to_vec(),
            "tile01.tem" => {
                let mut tmp = vec![0; 72];
                tmp[0..4].copy_from_slice(&1_u32.to_le_bytes());
                tmp[4..8].copy_from_slice(&1_u32.to_le_bytes());
                tmp[8..12].copy_from_slice(&60_u32.to_le_bytes());
                tmp[12..16].copy_from_slice(&30_u32.to_le_bytes());
                tmp[16..20].copy_from_slice(&20_u32.to_le_bytes());
                tmp
            }
            _ => return Ok(None),
        };
        Ok(Some(SharedBytes::from(Arc::<[u8]>::from(bytes))))
    }
}

fn capture(session: &mut ScenarioSession, house: u32, caster: EntityId, target: EntityId) {
    let ability = session.host.symbols().ability("RetailCapture").unwrap();
    session
        .host
        .step(&[Command::RequestAbility {
            house: HouseId(house),
            caster: caster.into(),
            ability,
        }])
        .unwrap();
    let cast = session.host.sim().cast_sessions(caster)[0].id;
    session
        .host
        .step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(house),
            caster: caster.into(),
            cast,
            target: AbilityTarget::Entity(target),
        }])
        .unwrap();
}

#[test]
fn atomic_structure_rules_capture_income_and_replay_share_one_plan() {
    let legacy = SCENE.replace(
        "Template=RetailCAOILD\n",
        "Template=RetailCAOILD\nNativeFields=yes\n",
    );
    assert!(SceneFile::parse("legacy.ini", &legacy).is_err());
    let scene = SceneFile::parse("scene.ini", SCENE).unwrap();
    let imported = engine_map::retail::project_map_with_options(
        "fixture.map",
        MAP.as_bytes(),
        &Source,
        &scene.retail().unwrap().projection(),
    )
    .unwrap();
    assert_eq!(imported.objects.structures.len(), 1);
    let oil_rules = include_str!("../../../../tests/fixtures/classic-rules/retail-oil.ini");
    let layer = RuleLayerFile::new(
        "rules.ini".into(),
        format!(
            "{RULES}\n{}\n{oil_rules}",
            include_str!("../../../../tests/fixtures/classic-rules/capture.ini")
        ),
    );
    let blocked_import = engine_map::retail::project_map_with_options(
        "fixture.map",
        MAP.as_bytes(),
        &Source,
        &scene.retail().unwrap().projection(),
    )
    .unwrap();
    let mut blocked =
        ScenarioSession::from_retail_scene(blocked_import, Some(&layer), &scene).unwrap();
    let blocker_template = blocked.host.symbols().template("Captor").unwrap();
    assert!(
        blocked
            .host
            .step(&[Command::Spawn {
                template: blocker_template,
                house: HouseId(0),
                position: Position {
                    x: center_coordinate(13),
                    y: center_coordinate(14)
                },
            }])
            .is_err(),
        "the configured 2x2 footprint blocks an overlapping spawn"
    );
    let mut session = ScenarioSession::from_retail_scene(imported, Some(&layer), &scene).unwrap();
    let sim = session.host.sim();
    let oil = session.host.symbols().template("RetailCAOILD").unwrap();
    assert_eq!(
        session.host.rules().templates()[oil.0 as usize]
            .footprint
            .len(),
        4
    );
    let oil = sim
        .entities()
        .find(|&id| sim.template(id) == Some(oil))
        .unwrap();
    let captor = session.host.symbols().template("Captor").unwrap();
    let a = sim
        .entities()
        .find(|&id| {
            sim.template(id) == Some(captor)
                && sim
                    .position(id)
                    .is_some_and(|p| p.cell_floor() == CellCoord { x: 14, y: 13 })
        })
        .unwrap();
    let b = sim
        .entities()
        .find(|&id| sim.template(id) == Some(captor) && sim.owner(id) == Some(HouseId(1)))
        .unwrap();
    let far = sim
        .entities()
        .find(|&id| {
            sim.template(id) == Some(captor)
                && sim
                    .position(id)
                    .is_some_and(|p| p.cell_floor() == CellCoord { x: 15, y: 15 })
        })
        .unwrap();
    let counter = session.host.symbols().counter("Money").unwrap();
    let balance = |s: &ScenarioSession, house| {
        s.host
            .sim()
            .counter(ScopeTarget::House(HouseId(house)), counter)
            .unwrap()
    };
    session.host.start_recording().unwrap();
    let ability = session.host.symbols().ability("RetailCapture").unwrap();
    session
        .host
        .step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: far.into(),
            ability,
        }])
        .unwrap();
    let far_cast = session.host.sim().cast_sessions(far)[0].id;
    session
        .host
        .step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(0),
            caster: far.into(),
            cast: far_cast,
            target: AbilityTarget::Entity(oil),
        }])
        .unwrap();
    assert_eq!(
        session.host.sim().owner(oil),
        Some(HouseId(2)),
        "the configured distance rejects a remote captor"
    );
    session
        .host
        .step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: a.into(),
            ability,
        }])
        .unwrap();
    let cast = session.host.sim().cast_sessions(a)[0].id;
    session
        .host
        .step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(0),
            caster: a.into(),
            cast,
            target: AbilityTarget::Entity(b),
        }])
        .unwrap();
    assert_eq!(
        session.host.sim().owner(b),
        Some(HouseId(1)),
        "the capture filter rejects unrelated entities"
    );
    let retry = session.host.sim().cast_session(a, cast).unwrap();
    assert_eq!((retry.stage, retry.attempt), (0, 1));
    session
        .host
        .step(&[Command::SelectAbilityTarget {
            stage: retry.stage,
            attempt: retry.attempt,
            house: HouseId(0),
            caster: a.into(),
            cast,
            target: AbilityTarget::Entity(oil),
        }])
        .unwrap();
    let first = session.host.sim().frame();
    assert_eq!(balance(&session, 0), 1000);
    while session.host.sim().frame() < first + 98 {
        session.host.step(&[]).unwrap();
    }
    capture(&mut session, 1, b, oil);
    assert_eq!(session.host.sim().frame(), first + 100);
    assert_eq!(balance(&session, 0), 1000);
    assert_eq!(balance(&session, 1), 20);
    let replay = session.host.finish_recording().unwrap();
    assert_eq!(
        session.host.verify(&replay).unwrap().last().copied(),
        Some(session.host.sim().state_hash())
    );
    let recompiled = compile_scenario_rules(Some(&layer)).unwrap();
    assert_eq!(&recompiled.rules, session.host.rules());
}
