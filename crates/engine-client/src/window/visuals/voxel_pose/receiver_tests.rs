// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::tests::{PoseSource, actor};
use super::*;
use crate::{session::SessionHost, terrain::TerrainIndex, window::visuals::SceneVisuals};
use engine_map::{CellCoord, StaticMap, TerrainCell};
use engine_math::SimFixed;
use engine_render_proto::fog::{FogCell, FogMode, FogView};
use engine_sim::{Command, HouseId, HouseSetup, Position};
use std::sync::Arc;

const RULES: &str = r#"
[SurfaceSpan:Deck]
SurfaceId=7
From=1,0
To=2,0
Height=4
LandType=Clear
[Entity:Plane]
[Entity:Close]
OccupiesCell=no
Events=Close
[Event:Close]
Event=OnSpawn
Effect=Eff_SetSurfaceSpan(Deck,false,Destroy)
"#;

fn fixture() -> (SessionHost, SceneVisuals, Entity) {
    let rules = engine_schema::compile_ini("rules", RULES).unwrap();
    let config = VisualConfig::compile(
        "v",
        concat!(
            "[Visual:Plane]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\n",
            "Palette=unit.pal\nShadow=yes\nShadowByHeight=0.5,0.1,512\n",
        ),
        &rules.rules,
        &rules.symbols,
    )
    .unwrap();
    let visual = SceneVisuals::load(config, &PoseSource, None).unwrap();
    let entity = actor(
        2,
        rules.symbols.template("Plane").unwrap().0,
        3 << 31,
        1 << 31,
        2 << 32,
        0,
    );
    let map = StaticMap::from_cells(
        (0..4)
            .map(|x| {
                (
                    CellCoord { x, y: 0 },
                    TerrainCell {
                        height: 0,
                        ramp: 0,
                        edges: 15,
                        land_type: 0,
                        blocked: false,
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    let host = SessionHost::new(
        map,
        rules,
        vec![HouseSetup {
            side: 0,
            alliance: 0,
        }],
        vec![],
    )
    .unwrap();
    (host, visual, entity)
}

fn packet(entity: Entity, visibility: FogCell, frame: u64) -> RenderFramePacket {
    RenderFramePacket {
        frame,
        observer: Some(0),
        entities: vec![entity],
        fog: Some(FogView {
            observer: 0,
            allied_houses: 1,
            mode: FogMode::ShroudAndFog,
            min: [0, 0],
            width: 4,
            height: 1,
            cells: vec![visibility as u8; 4].into(),
        }),
        ..Default::default()
    }
}

#[test]
fn air_shadow_uses_pack_aircraft_scale_over_the_switchable_water_span() {
    use engine_schema::{IniLayer, RuleSources, compile_layers};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let sources = RuleSources::read(&root.join("rules.ini")).unwrap();
    let section = std::fs::read_to_string(root.join("testing/surface.ini")).unwrap();
    let rules = compile_layers(
        &sources
            .layers()
            .chain([IniLayer {
                name: "testing/surface.ini",
                text: &section,
            }])
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let visuals = VisualConfig::read(root.join("visuals.ini")).unwrap();
    let config = VisualConfig::compile_for_theater(
        "visuals.ini",
        &visuals,
        &rules.rules,
        &rules.symbols,
        Some("TEMPERATE"),
    )
    .unwrap();
    let map = StaticMap::from_cells(
        (82..=88)
            .map(|x| {
                (
                    CellCoord { x, y: 54 },
                    TerrainCell {
                        height: 0,
                        ramp: 0,
                        edges: 15,
                        blocked: false,
                        land_type: if (83..=87).contains(&x) {
                            engine_schema::LandType::Water as u8
                        } else {
                            0
                        },
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    let center = |x: i64| (x << 32) + (1 << 31);
    let start = Command::Spawn {
        house: HouseId(0),
        template: rules.symbols.template("Test_TrialSurfaceClock").unwrap(),
        position: Position {
            x: SimFixed::from_bits(center(82)),
            y: SimFixed::from_bits(center(54)),
        },
    };
    let mut host = SessionHost::new(
        map,
        rules,
        vec![
            HouseSetup {
                side: 0,
                alliance: 0,
            },
            HouseSetup {
                side: 1,
                alliance: 1,
            },
        ],
        vec![start],
    )
    .unwrap();
    let terrain = TerrainIndex::new(host.terrain());
    for enabled in [true, false, true] {
        let before = host.sim().state_hash();
        for name in ["ORCA", "BEAG"] {
            let id = host.symbols().template(name).unwrap().0;
            let scale = config.definition(id).unwrap().shadow_scale.unwrap();
            for x in [82, 83, 85, 87, 88] {
                let entity = actor(9, id, center(x), center(54), 3 << 32, 0);
                let z =
                    super::super::shadow::receiver(&entity, &terrain, Some(&host), None).unwrap();
                let on_deck = enabled && (83..=87).contains(&x);
                assert_eq!(
                    z,
                    if on_deck { 13. / 8. } else { 0. },
                    "{name} {x} {enabled}"
                );
                assert_eq!(
                    scale.permille(((3. - z) * 256.) as u32) > scale.permille(3 * 256),
                    on_deck
                );
            }
        }
        assert_eq!(host.sim().state_hash(), before);
        for _ in 0..150 {
            host.step(&[]).unwrap();
        }
    }
}

#[test]
fn air_shadow_tracks_bridge_head_and_rescales_without_a_facing_change() {
    use crate::presentation::timing::interpolate_for_display;
    let (host, mut visuals, plane) = fixture();
    let terrain = TerrainIndex::new(host.terrain());
    let before = host.sim().state_hash();
    let prior = packet(
        Entity {
            x: 1 << 31,
            ..plane
        },
        FogCell::Visible,
        1,
    );
    let current = packet(plane, FogCell::Visible, 2);
    let mut masks = Vec::new();
    for frame in [&prior, &current] {
        visuals
            .update_with_terrain(frame, &[], &[], Some(&terrain), Some(&host))
            .unwrap();
        let mask = visuals
            .sprites
            .instances
            .iter()
            .find(|item| item.frame.darken())
            .unwrap();
        masks.push(Arc::clone(&mask.frame));
    }
    assert!(!Arc::ptr_eq(&masks[0], &masks[1]));
    for (alpha, on_deck) in [(0.25, false), (0.5, true), (0.75, true), (0.25, false)] {
        let (display, mut scene, snapped) =
            interpolate_for_display(&prior, &current, &visuals.sprites, alpha);
        assert!(snapped.is_empty());
        visuals.reanchor_air_shadows(&mut scene, &terrain, Some((&host, &display)));
        visuals
            .interpolate_facing_with_snaps(&mut scene, alpha, &snapped)
            .unwrap();
        let shadow = scene
            .instances
            .iter()
            .find(|item| item.frame.darken())
            .unwrap();
        assert_eq!(
            shadow.position,
            [0.5 + alpha, 0.5, if on_deck { 13. / 8. } else { 0. }]
        );
        assert!(
            Arc::ptr_eq(&shadow.frame, &masks[usize::from(on_deck)]),
            "scale at {alpha}"
        );
        assert_eq!(shadow.depth_offset, 0.);
        assert_eq!(display.entities[0].z, plane.z);
    }
    assert_eq!(host.sim().state_hash(), before);
}

#[test]
fn air_shadow_chooses_visible_intact_deck_and_conceals_unobserved_destruction() {
    let (mut host, mut visuals, plane) = fixture();
    let terrain = TerrainIndex::new(host.terrain());
    let mut hidden = None;
    for disabled in [false, true] {
        if disabled {
            host.step(&[Command::Spawn {
                house: HouseId(0),
                template: host.symbols().template("Close").unwrap(),
                position: Position {
                    x: SimFixed::from_bits(1 << 31),
                    y: SimFixed::from_bits(1 << 31),
                },
            }])
            .unwrap();
        }
        let before = host.sim().state_hash();
        for (i, (fog, z)) in [
            (FogCell::Visible, plane.z),
            (FogCell::Visible, 1 << 32),
            (FogCell::Fog, plane.z),
            (FogCell::Unexplored, plane.z),
        ]
        .into_iter()
        .enumerate()
        {
            let high = z == plane.z;
            let deck = high && !disabled && fog == FogCell::Visible;
            let frame = packet(
                Entity { z, ..plane },
                fog,
                1 + i as u64 + 4 * u64::from(disabled),
            );
            visuals
                .update_with_terrain(&frame, &[], &[], Some(&terrain), Some(&host))
                .unwrap();
            let mask = visuals
                .sprites
                .instances
                .iter()
                .find(|s| s.frame.darken())
                .unwrap();
            assert_eq!(
                mask.position[2],
                if deck { 13. / 8. } else { 0. },
                "disabled={disabled} fog={fog:?} z={z}"
            );
            assert!(!mask.pickable);
            if high && fog != FogCell::Visible {
                if let Some(ref old) = hidden {
                    assert!(Arc::ptr_eq(old, &mask.frame));
                }
                hidden = Some(Arc::clone(&mask.frame));
            }
        }
        assert_eq!(host.sim().state_hash(), before);
    }
}
