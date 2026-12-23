// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Imported walls share simulation life, path blocking and sprite picking.
use super::*;
use crate::app::{
    scenario::SceneFile,
    session::{RuleLayerFile, ScenarioSession},
};
use crate::{project_entity, visuals::VisualPose};
use engine_assets::{AssetError, SharedBytes};
use engine_map::{
    StaticMap, TerrainCell,
    native::MapHeader,
    retail::{LoadedMap, OverlayRecord, RetailObjects, TerrainVisuals},
    theater::Theater,
};
use engine_render_proto::{Handle, RenderFramePacket};
use engine_sim::{AbilityTarget, Command, EntityId, HouseId};
use std::sync::Arc;

const SCENE: &str = "\
[Retail]\nNeutralHouse=1\nNeutralTemplate=NeutralMarker\nOreResource=Ore\nGemResource=Gem\nOreAmount=1\nGemAmount=1\nOreOverlays=TIB01\nGemOverlays=GEM01\n\
[RetailWall:GAWALL]\nTemplate=Wall\nDamageLevels=3\n\
[House:0]\nSide=0\nAlliance=0\n[House:1]\nSide=1\nAlliance=1\n\
[Spawn:Scout]\nTemplate=Scout\nHouse=0\nCell=0,1\n";
const RULES: &str = "\
[Entity:NeutralMarker]\nBlueprint=yes\nFootprint=Rect(1,1)\nEvents=Neutralize\n\
[Event:Neutralize]\nEvent=OnSpawn\nEffect=Eff_DefeatHouse(OwnerHouse),Eff_DestroyEntity(Self)\n\
[Entity:Wall]\nVitality.MaxHP=300\nFootprint=Rect(1,1)\n\
[Entity:Scout]\nLocomotor=Track\nAbilities=Break\n\
[Locomotor:Track]\nMode=Ground\nSpeedPerTick=1\n\
[Ability:Break]\nTriggerMode=Active\nCastSteps=Pick\n\
[CastStep:Pick]\nInput=Entity\nEffects=Eff_DealDamage(Target,200)\n\
[TileResource:Ore]\nCapacity=10\nInterval=10\n[TileResource:Gem]\nCapacity=10\nInterval=10\n";
const VISUAL: &str = "[Visual:Wall]\nKind=SHP\nImage=w.shp\nPalette=p.pal\nDepthBias=2\nConnectivity.Group=Wall\nConnectivity.DamageStages=3\n";

struct Source;
impl ArchiveSource for Source {
    fn read(&self, name: &str, _maximum: usize) -> Result<Option<SharedBytes>, AssetError> {
        let bytes = if name == "p.pal" {
            (0..768).map(|index| ((index / 3) % 64) as u8).collect()
        } else if name == "w.shp" {
            let mut bytes = Vec::new();
            for value in [0_u16, 1, 1, 48] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            for frame in 0..48_u32 {
                for value in [0_u16, 0, 1, 1] {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                bytes.extend_from_slice(&[0; 12]);
                bytes.extend_from_slice(&(8 + 48 * 24 + frame).to_le_bytes());
            }
            bytes.extend(1_u8..=48);
            bytes
        } else {
            return Ok(None);
        };
        Ok(Some(Arc::<[u8]>::from(bytes).into()))
    }
}

fn imported() -> LoadedMap {
    let map = StaticMap::from_cells(
        (0..3)
            .flat_map(|y| {
                (0..5).map(move |x| {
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
    let overlays = (0..3)
        .map(|y| OverlayRecord {
            cell: CellCoord { x: 2, y },
            id: 1,
            name: Some("GAWALL".into()),
            data: Some(if y == 1 { 0x10 } else { 0 }),
            wall: true,
            tiberium: false,
            crate_type: false,
            entity_selected: Some(engine_map::retail::OverlayEntityKind::Wall),
        })
        .collect();
    LoadedMap {
        lighting: None,
        map,
        header: MapHeader {
            theater: "TEMPERATE".into(),
            size: [0, 0, 5, 3],
            local_size: [0, 0, 5, 3],
        },
        visuals: TerrainVisuals {
            theater: Theater::from_ini("theater", b"", "tem").unwrap(),
            cells: vec![],
        },
        objects: RetailObjects {
            overlays,
            terrain: vec![],
            structures: vec![],
        },
    }
}

fn wall_at(session: &ScenarioSession, cell: CellCoord) -> EntityId {
    let sim = session.host.sim();
    let wall = session.host.symbols().template("Wall").unwrap();
    sim.entities()
        .find(|&id| {
            sim.template(id) == Some(wall)
                && sim.position(id).is_some_and(|pos| pos.cell_floor() == cell)
        })
        .unwrap()
}

fn draw_and_check(
    session: &ScenarioSession,
    visuals: &mut SceneVisuals,
    expected: &[(EntityId, u32)],
    expected_assets: &mut VisualAssets,
    config: &VisualConfig,
) -> RenderFramePacket {
    let frame = session.host.snapshot();
    visuals
        .update(&frame, &[], &Vec::<Option<i64>>::new())
        .unwrap();
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [400.0, 400.0],
    };
    let terrain = TerrainIndex::new(session.host.terrain());
    let wall_template = session.host.symbols().template("Wall").unwrap().0;
    assert_eq!(
        frame
            .entities
            .iter()
            .filter(|entity| entity.template_id == wall_template)
            .count(),
        expected.len()
    );
    assert_eq!(
        visuals.sprites.instances.len(),
        expected.len() + 1,
        "one sprite per wall plus scout"
    );
    for &(id, index) in expected {
        let handle = Handle(id.to_wire());
        let entity = frame
            .entities
            .iter()
            .find(|entity| entity.handle == handle)
            .unwrap();
        let sprite = visuals
            .sprites
            .instances
            .iter()
            .find(|sprite| sprite.entity == handle)
            .unwrap();
        let expected_frame = expected_assets
            .resolve_frame(config, entity, VisualPose::Connectivity { index })
            .unwrap();
        assert_eq!(sprite.frame.rgba(), expected_frame.frame.rgba());
        assert_eq!(sprite.frame.depth(), expected_frame.frame.depth());
        let screen = camera.screen(project_entity(entity));
        assert_eq!(
            pick(
                &camera,
                &terrain,
                &visuals.sprites,
                [screen[0] + 0.5, screen[1] + 0.5]
            ),
            Some(handle)
        );
    }
    frame
}

#[test]
fn imported_damage_opens_lane_and_rebuilds_draw_and_pick_from_survivors() {
    let scene = SceneFile::parse("scene.ini", SCENE).unwrap();
    let rules = RuleLayerFile::new("rules.ini".into(), RULES.into());
    let mut session = ScenarioSession::from_retail_scene(imported(), Some(&rules), &scene).unwrap();
    let scout_template = session.host.symbols().template("Scout").unwrap();
    let scout = session
        .host
        .sim()
        .entities()
        .find(|&id| session.host.sim().template(id) == Some(scout_template))
        .unwrap();
    let top = wall_at(&session, CellCoord { x: 2, y: 0 });
    let middle = wall_at(&session, CellCoord { x: 2, y: 1 });
    let bottom = wall_at(&session, CellCoord { x: 2, y: 2 });
    assert_eq!(session.host.sim().health(middle), Some((200, 300)));
    let config = VisualConfig::compile(
        "visual.ini",
        VISUAL,
        session.host.rules(),
        session.host.symbols(),
    )
    .unwrap();
    let mut expected_assets = VisualAssets::load(&config, &Source, AssetLimits::default()).unwrap();
    let mut visuals =
        SceneVisuals::load(config.clone(), &Source, session.host.map().bounds()).unwrap();
    draw_and_check(
        &session,
        &mut visuals,
        &[(top, 4), (middle, 21), (bottom, 1)],
        &mut expected_assets,
        &config,
    );

    let movement = || Command::Move {
        house: HouseId(0),
        entities: vec![scout],
        target: CellCoord { x: 4, y: 1 },
        append: false,
    };
    session.host.step(&[movement()]).unwrap();
    for _ in 0..8 {
        session.host.step(&[]).unwrap();
    }
    assert!(
        session.host.sim().position(scout).unwrap().cell_floor().x < 2,
        "intact wall blocks the lane"
    );

    let ability = session.host.rules().templates()[scout_template.0 as usize].abilities[0];
    session
        .host
        .step(&[Command::RequestAbility {
            house: HouseId(0),
            caster: scout.into(),
            ability,
        }])
        .unwrap();
    let cast = session
        .host
        .sim()
        .cast_sessions(scout)
        .into_iter()
        .next()
        .unwrap()
        .id;
    session
        .host
        .step(&[Command::SelectAbilityTarget {
            stage: 0,
            attempt: 0,
            house: HouseId(0),
            caster: scout.into(),
            cast,
            target: AbilityTarget::Entity(middle),
        }])
        .unwrap();
    for _ in 0..8 {
        if session.host.sim().health(middle).is_none() {
            break;
        }
        session.host.step(&[]).unwrap();
    }
    assert_eq!(
        session.host.sim().health(middle),
        None,
        "the INI damage effect destroys the middle segment"
    );
    assert_eq!(session.host.sim().health(top), Some((300, 300)));
    assert_eq!(session.host.sim().health(bottom), Some((300, 300)));
    draw_and_check(
        &session,
        &mut visuals,
        &[(top, 0), (bottom, 0)],
        &mut expected_assets,
        &config,
    );

    session.host.step(&[movement()]).unwrap();
    let mut crossed =
        session.host.sim().position(scout).unwrap().cell_floor() == CellCoord { x: 2, y: 1 };
    for _ in 0..16 {
        session.host.step(&[]).unwrap();
        crossed |=
            session.host.sim().position(scout).unwrap().cell_floor() == CellCoord { x: 2, y: 1 };
    }
    assert!(crossed, "the scout traverses the destroyed segment's cell");
    assert_eq!(
        session.host.sim().position(scout).unwrap().cell_floor(),
        CellCoord { x: 4, y: 1 }
    );
}
