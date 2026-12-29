// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::{
    collections::BTreeSet,
    io::{BufWriter, Write},
    path::PathBuf,
};

use crate::{
    Camera, HALF_HEIGHT, HALF_WIDTH, HEIGHT_STEP,
    geometry::{self, CacheStats, StaticGeometry},
    gpu::render_offscreen,
    project, project_cell,
    session::SessionHost,
    sprite,
    terrain::TerrainIndex,
};
use engine_map::CellCoord;
use engine_math::SimFixed;
use engine_render_proto::{RenderFramePacket, fx::CueKind};
use engine_schema::compile_ini;
use engine_sim::{Command, HouseId, HouseSetup, Position};

use super::{SceneVisuals, Shape, VisualConfig};
use crate::app::retail;

const VISUALS: &str = concat!(
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/retail-scout-visuals.ini"
    )),
    r#"
FireFLH.Fire=60,0,110
FireBeam.Fire=yes
[Visual:Tank]
Kind=VXL
Image=gtnk.vxl
HVA=gtnk.hva
Palette=unittem.pal
Anchor=0,0
Idle.Facings=32
[Visual:Plant]
Kind=SHP
Image=ggpowr.shp
Palette=unittem.pal
Anchor=70,106
[Visual:Plan]
Kind=SHP
Image=ggpowr.shp
Palette=unittem.pal
Anchor=70,106
Alpha=35%
[Meter:ShieldBar]
Color=Blue
"#
);

const RULES: &str = r#"
[Tag:Target]
[Counter:Shield]
Scope=Entity
Min=0
Max=20
Initial=12
[UiSlot:ShieldBar]
[UiBinding:ShieldMeter]
Source=EntityCounter(Shield)
VisualSlot=ShieldBar
[Entity:Scout]
Vitality.MaxHP=100
Abilities=Fire
[Entity:Tank]
Vitality.MaxHP=200
Tags=Target
Counters=Shield
UiBindings=ShieldMeter
[Entity:Plant]
Vitality.MaxHP=200
[Entity:Plan]
Blueprint=yes
Footprint=Offset(0,0)
[SearchArea:Acquisition]
Radius=8
[Filter:Enemy]
AllowRelation=Enemy
RequireTags=Target
[Ability:Fire]
SearchArea=Acquisition
TargetFilter=Enemy
TriggerMode=Auto
Cooldown=100
Effects=Eff_DealDamage(Target,20)
"#;

fn center(cell: CellCoord) -> Position {
    let coordinate = |value| SimFixed::from_bits((i64::from(value) << 32) + (1 << 31));
    Position {
        x: coordinate(cell.x),
        y: coordinate(cell.y),
    }
}

#[test]
#[ignore = "reads the installed retail archives from VERA_ASSET_ROOT"]
fn retail_anytown_mineral_sources_have_one_body_and_one_shadow() {
    use crate::app::{
        scenario::SceneFile,
        session::{RuleLayerFile, ScenarioSession},
    };

    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let classic =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/classic-rules");
    let scene = SceneFile::read(&classic.join("retail-scene.ini")).unwrap();
    let rules = RuleLayerFile::read(&classic.join("retail-rules.ini")).unwrap();
    let imported = retail::load_retail_scene_map(
        &root,
        "multimd.mix",
        "XMP03T4.MAP",
        &scene.retail().unwrap().projection(),
    )
    .unwrap();
    let session = ScenarioSession::from_retail_scene(imported, Some(&rules), &scene).unwrap();
    let config = VisualConfig::compile(
        "visuals.ini",
        &std::fs::read_to_string(classic.join("visuals.ini")).unwrap(),
        session.host.rules(),
        session.host.symbols(),
    )
    .unwrap();
    let source = retail::open_visual_sources(&root).unwrap();
    let mut visuals = SceneVisuals::load(config, &source, session.host.map().bounds()).unwrap();
    let packet = session.host.snapshot();
    visuals
        .update(&packet, &[], &Vec::<Option<i64>>::new())
        .unwrap();
    let terrain = TerrainIndex::new(session.host.terrain());
    let mut adjacent_pick_checked = false;
    for name in ["RetailTIBTRE01", "RetailTIBTRE02"] {
        let template = session.host.symbols().template(name).unwrap().0;
        let entities: Vec<_> = packet
            .entities
            .iter()
            .filter(|entity| entity.template_id == template)
            .collect();
        assert_eq!(entities.len(), 4);
        for entity in entities {
            let sprites: Vec<_> = visuals
                .sprites
                .instances
                .iter()
                .filter(|sprite| sprite.entity == entity.handle)
                .collect();
            assert_eq!(sprites.len(), 2, "one body and one shadow for each source");
            assert_eq!(sprites.iter().filter(|sprite| sprite.primary).count(), 1);
            assert!(
                sprites
                    .iter()
                    .all(|sprite| !sprite.pickable && sprite.pick_through)
            );
            if adjacent_pick_checked {
                continue;
            }
            let body = sprites.iter().find(|sprite| sprite.primary).unwrap();
            let origin = (
                body.position[0].floor() as i32,
                body.position[1].floor() as i32,
            );
            let projected = project(body.position[0], body.position[1], body.position[2]);
            let camera = Camera {
                center: projected,
                zoom: 1.0,
                size: [400.0, 400.0],
            };
            let mut control = (*body).clone();
            control.pickable = true;
            control.pick_through = false;
            let control_scene = sprite::SpriteScene {
                instances: vec![control],
            };
            let actual_scene = sprite::SpriteScene {
                instances: vec![(*body).clone()],
            };
            for (index, pixel) in body.frame.rgba().as_chunks::<4>().0.iter().enumerate() {
                if pixel[3] == 0 {
                    continue;
                }
                let x = index % body.frame.width as usize;
                let y = index / body.frame.width as usize;
                let screen = camera.screen([
                    projected[0] + body.frame.offset_x as f32 + x as f32 + 0.5,
                    projected[1] + body.frame.offset_y as f32 + y as f32 + 0.5,
                ]);
                let Some(cell) = terrain.pick_cell(&camera, screen) else {
                    continue;
                };
                if cell == origin || cell.0.abs_diff(origin.0) > 1 || cell.1.abs_diff(origin.1) > 1
                {
                    continue;
                }
                if sprite::pick(&camera, &terrain, &control_scene, screen) != Some(entity.handle) {
                    continue;
                }
                assert_eq!(sprite::pick(&camera, &terrain, &actual_scene, screen), None);
                adjacent_pick_checked = true;
                break;
            }
        }
    }
    assert!(
        adjacent_pick_checked,
        "an opaque mineral-source pixel overlapping an adjacent cell must be pick-through"
    );
}

fn assert_flat_terrain_has_no_seam_holes(
    camera: &Camera,
    index: &TerrainIndex,
    rgba: &[u8],
    anchor: CellCoord,
    height: i16,
) {
    let width = camera.size[0] as usize;
    let mut holes = 0;
    let mut covered_on_cpu = 0;
    for (offset, pixel) in rgba.as_chunks::<4>().0.iter().enumerate() {
        if *pixel != [53, 60, 66, 255] {
            continue;
        }
        let screen = [(offset % width) as f32 + 0.5, (offset / width) as f32 + 0.5];
        let [world_x, world_y] = camera.world(screen);
        let sum = (world_y + f32::from(height) * HEIGHT_STEP) / HALF_HEIGHT;
        let difference = world_x / HALF_WIDTH;
        let [x, y] = [(sum + difference) * 0.5, (sum - difference) * 0.5];
        if (x - anchor.x as f32 - 0.5).abs() < 3.0 && (y - anchor.y as f32 - 0.5).abs() < 3.0 {
            holes += 1;
            covered_on_cpu += usize::from(index.pick_cell(camera, screen).is_some());
        }
    }
    println!(
        "zoom={} flat_ground_seam_holes={holes} cpu_still_picks={covered_on_cpu}",
        camera.zoom
    );
    assert_eq!(
        holes, 0,
        "the hardware render exposes the clear color inside a fully tiled plateau"
    );
}

#[test]
#[ignore = "requires existing retail YR assets and a GPU adapter"]
fn retail_units_render_in_anytown() {
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let (loaded, art) =
        retail::load_retail_map_with_art(&root, "multimd.mix", "XMP03T4.MAP").unwrap();
    let compiled = compile_ini("retail-units.ini", RULES).unwrap();
    let nominated = [
        ("Scout", 0, -3, 0),
        ("Tank", 1, 0, 0),
        ("Plant", 0, 2, -3),
        ("Plan", 0, -4, 3),
    ];
    let (anchor, plateau) = loaded
        .map
        .cells()
        .filter(|(cell, surface)| {
            (-4..=4).all(|dx| {
                (-4..=4).all(|dy| {
                    loaded
                        .map
                        .cell(CellCoord {
                            x: cell.x + dx,
                            y: cell.y + dy,
                        })
                        .is_some_and(|other| !other.blocked && other.height == surface.height)
                })
            })
        })
        .min_by_key(|(cell, _)| (cell.x.abs_diff(88) + cell.y.abs_diff(91), cell.x, cell.y))
        .unwrap();
    let height = plateau.height;
    let setup = nominated.map(|(name, house, x, y)| Command::Spawn {
        template: compiled.symbols.template(name).unwrap(),
        house: HouseId(house),
        position: center(CellCoord {
            x: anchor.x + x,
            y: anchor.y + y,
        }),
    });
    let houses = vec![
        HouseSetup {
            side: 0,
            alliance: 0,
        },
        HouseSetup {
            side: 1,
            alliance: 1,
        },
    ];
    let mut host = SessionHost::new(loaded.map, compiled, houses, Vec::new()).unwrap();
    host.enable_presentation();
    host.step(&setup).unwrap();
    let packet = host.snapshot();
    assert_eq!(packet.entities.len(), 4);
    assert_eq!(packet.meters.len(), 1);
    assert!(
        packet
            .entities
            .iter()
            .any(|e| e.health.is_some_and(|g| g.current == 180))
    );
    assert!(
        packet
            .transient_fx
            .cues
            .iter()
            .any(|cue| matches!(cue.kind, CueKind::DamageApplied { .. }))
    );

    let config =
        VisualConfig::compile("retail-visuals.ini", VISUALS, host.rules(), host.symbols()).unwrap();
    let shield_slot = packet.meters[0].slot as usize;
    assert_eq!(config.meter_colors()[shield_slot], [0.2, 0.55, 1.0]);
    let mut visuals = SceneVisuals::load(config, art.source(), host.map().bounds()).unwrap();
    assert_eq!(
        visuals
            .update(&packet, &packet.transient_fx.cues, &[])
            .unwrap(),
        0
    );
    assert_eq!(visuals.sprites.instances.len(), 4);
    assert_eq!(visuals.authored_sprites, 4);
    assert!(
        visuals.sprites.instances.iter().all(|s| s
            .frame
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[3] > 0))
    );
    assert!(
        visuals
            .sprites
            .instances
            .iter()
            .any(|s| (s.opacity - 0.35).abs() < 0.0001)
    );
    assert!(
        visuals
            .effects()
            .iter()
            .any(|effect| matches!(effect.shape, Shape::Beam { from, to } if from != to))
    );

    let terrain = host.terrain();
    let index = TerrainIndex::with_art(terrain, &art.terrain).unwrap();
    let stats = CacheStats::default();
    let cached = StaticGeometry::with_art(terrain, &art.terrain, &stats).unwrap();
    let camera = Camera {
        center: project_cell(anchor.x, anchor.y, height),
        zoom: 1.5,
        size: [900.0, 560.0],
    };
    let selected = BTreeSet::from([packet.entities[0].handle]);
    let mut draws = geometry::build_with_sprites(
        &camera,
        &index,
        &cached,
        (&packet, &[], &visuals.sprites),
        &selected,
        None,
        &[],
    );
    let mut all_visible = true;
    for item in &visuals.sprites.instances {
        let [x, y, z] = item.position;
        let [left, top] = project(x, y, z);
        let depth_at_anchor = index.visible_depth(&camera, camera.screen([left, top]));
        let tile = terrain
            .cells
            .iter()
            .position(|cell| cell.x == x.floor() as i32 && cell.y == y.floor() as i32)
            .unwrap();
        let art_tile = &art.terrain.tiles[art.terrain.cells[tile] as usize];
        let local_depth = art_tile
            .depth
            .iter()
            .zip(art_tile.rgba.as_chunks::<4>().0)
            .filter_map(|(d, pixel)| (pixel[3] > 0).then_some(*d));
        let mut visible = 0;
        let mut solid = 0;
        let mut below_anchor = 0;
        for (i, pixel) in item.frame.rgba().as_chunks::<4>().0.iter().enumerate() {
            if pixel[3] == 0 {
                continue;
            }
            solid += 1;
            let width = item.frame.width as usize;
            below_anchor += usize::from(item.frame.offset_y + (i / width) as i32 >= 0);
            let sample = camera.screen([
                left + item.frame.offset_x as f32 + (i % width) as f32 + 0.5,
                top + item.frame.offset_y as f32 + (i / width) as f32 + 0.5,
            ]);
            if sprite::pick(&camera, &index, &visuals.sprites, sample) == Some(item.entity) {
                visible += 1;
            }
        }
        println!(
            "sprite={:016x} at=({x},{y},{z}) terrain_level={height} visible_pixels={visible}/{solid} below_anchor={below_anchor} frame={}x{} offset=({}, {}) actor_depth={} ground_depth={depth_at_anchor:?} tmp_depth={:?}..{:?}",
            item.entity.0,
            item.frame.width,
            item.frame.height,
            item.frame.offset_x,
            item.frame.offset_y,
            draws.depth_at(item.position),
            local_depth.clone().min(),
            local_depth.max()
        );
        all_visible &= visible * 4 >= solid * 3;
    }
    assert!(
        all_visible,
        "flat terrain obscured a sprite in an open position"
    );
    super::append_effects(&mut draws, &camera, &index, &visuals, packet.frame);
    let bars = super::append_meters(
        &mut draws,
        &camera,
        &packet,
        &visuals.sprites,
        &super::meter_colors(visuals.config()),
        (&selected, None),
    );
    assert_eq!(bars, 3);
    let rgba = pollster::block_on(render_offscreen(&camera, &cached, &draws)).unwrap();
    let empty = geometry::build(
        &camera,
        &index,
        &cached,
        (&RenderFramePacket::default(), &[]),
        &BTreeSet::new(),
        None,
        &[],
    );
    let without_units = pollster::block_on(render_offscreen(&camera, &cached, &empty)).unwrap();
    assert_flat_terrain_has_no_seam_holes(&camera, &index, &without_units, anchor, height);
    let changed = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(without_units.as_chunks::<4>().0)
        .filter(|(world, terrain)| world != terrain)
        .count();
    assert!(
        changed > 500,
        "only {changed} pixels affected by actual entity/effect draws"
    );
    if let Some(directory) = std::env::var_os("VERA_TEST_ARTIFACT_DIR") {
        std::fs::create_dir_all(&directory).unwrap();
        let path = std::path::Path::new(&directory).join("retail-entity.ppm");
        let mut file = BufWriter::new(std::fs::File::create(path).unwrap());
        writeln!(file, "P6\n900 560\n255").unwrap();
        for pixel in rgba.as_chunks::<4>().0 {
            file.write_all(&pixel[..3]).unwrap();
        }
        file.flush().unwrap();
    }
    println!(
        "map={:016x} sprites={} bars={bars} contextual_effects={} changed_pixels={changed}",
        host.scenario_fingerprints().1,
        visuals.sprites.instances.len(),
        visuals.effects().len()
    );
}

#[test]
#[ignore = "requires existing retail YR assets and a GPU adapter"]
fn retail_skirmish_map_gpu_depth_agrees_with_sprite_picking() {
    use crate::app::{
        scenario::{SceneFile, load_scenario_map_with_art},
        session::{RuleLayerFile, ScenarioSession},
    };

    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let scene = SceneFile::read(&dir.join("scene.ini")).unwrap();
    let rules = RuleLayerFile::read(&dir.join("rules.ini")).unwrap();
    let (loaded, art) =
        load_scenario_map_with_art(&dir.join("scenario.map"), &root, &scene).unwrap();
    let mut session =
        ScenarioSession::from_map_with_scene(loaded.map, Some(&rules), &scene).unwrap();
    let host = &session.host;
    let frame = host.snapshot();
    let config = VisualConfig::compile(
        "visuals.ini",
        &VisualConfig::read(dir.join("visuals.ini")).unwrap(),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let mut visuals = SceneVisuals::load(config, art.source(), host.map().bounds()).unwrap();
    visuals
        .update(&frame, &[], &Vec::<Option<i64>>::new())
        .unwrap();
    let tank = host.symbols().template("HTNK").unwrap().0;
    let handle = frame
        .entities
        .iter()
        .find(|item| item.template_id == tank)
        .unwrap()
        .handle;
    let item = visuals
        .sprites
        .instances
        .iter()
        .find(|item| item.entity == handle && item.primary && item.pickable)
        .unwrap()
        .clone();
    let sprites = sprite::SpriteScene {
        instances: vec![item.clone()],
    };
    let index = TerrainIndex::with_art(host.terrain(), &art.terrain).unwrap();
    let cached =
        StaticGeometry::with_art(host.terrain(), &art.terrain, &CacheStats::default()).unwrap();
    let camera = Camera {
        center: project(item.position[0], item.position[1], item.position[2]),
        zoom: 1.0,
        size: [400.0, 300.0],
    };
    let mut draw = geometry::build_with_sprites(
        &camera,
        &index,
        &cached,
        (&frame, &[], &sprites),
        &BTreeSet::new(),
        None,
        &[],
    );
    let terrain = geometry::build(
        &camera,
        &index,
        &cached,
        (&RenderFramePacket::default(), &[]),
        &BTreeSet::new(),
        None,
        &[],
    );
    // FXAA changes colours near an edge, not the material that won depth.
    // Test filtered edges and exact palette agreement with the unfiltered default.
    let renderer = crate::gpu::TestRenderer::new();
    assert!(!draw.vxl_fxaa);
    draw.vxl_fxaa = true;
    let filtered = renderer.render(&camera, &cached, &draw);
    draw.vxl_fxaa = false;
    let rendered = renderer.render(&camera, &cached, &draw);
    let size = camera.size.map(|v| v as u32);
    super::capture::png("fxaa", "tank-off", size, &rendered);
    super::capture::png("fxaa", "tank-on", size, &filtered);
    let ground = renderer.render(&camera, &cached, &terrain);
    let mut changed = 0;
    for (i, (a, b)) in filtered
        .as_chunks::<4>()
        .0
        .iter()
        .zip(rendered.as_chunks::<4>().0)
        .enumerate()
    {
        if a != b {
            let point = [(i % 400) as f32 + 0.5, (i / 400) as f32 + 0.5];
            assert_eq!(
                sprite::pick(&camera, &index, &sprites, point),
                Some(handle),
                "FXAA reached unowned pixel {point:?}"
            );
            changed += 1;
        }
    }
    assert!(changed > 0, "FXAA did not reach the visible tank");
    let origin = camera.screen(project(
        item.position[0],
        item.position[1],
        item.position[2],
    ));
    let width = item.frame.width as usize;
    let mut picked_and_drawn = 0;
    let mut pickable = 0;
    for (i, color) in item.frame.rgba().as_chunks::<4>().0.iter().enumerate() {
        if color[3] != 255 {
            continue;
        }
        let x = (origin[0] + (item.frame.offset_x + (i % width) as i32) as f32).round() as i32;
        let y = (origin[1] + (item.frame.offset_y + (i / width) as i32) as f32).round() as i32;
        if !(0..400).contains(&x) || !(0..300).contains(&y) {
            continue;
        }
        let screen = [x as f32 + 0.5, y as f32 + 0.5];
        let pixel = (y as usize * 400 + x as usize) * 4;
        let gpu = &rendered[pixel..pixel + 3];
        let background = &ground[pixel..pixel + 3];
        if sprite::pick(&camera, &index, &sprites, screen) != Some(handle) {
            continue;
        }
        pickable += 1;
        if gpu
            .iter()
            .zip(&color[..3])
            .all(|(a, b)| a.abs_diff(*b) <= 1)
            && gpu != background
        {
            picked_and_drawn += 1;
        }
    }
    println!("skirmish depth: visible={pickable} matching={picked_and_drawn} filtered={changed}");
    assert!(
        pickable >= 50,
        "not enough opaque pickable tank pixels: {pickable}"
    );
    assert!(
        picked_and_drawn * 10 >= pickable * 9,
        "GPU/CPU disagreement on skirmish terrain: {picked_and_drawn}/{pickable}"
    );

    // A power marker must be a visible, non-pickable layer, even when the
    // building already has independent activity, shadow and damage sheets.
    use crate::app::skirmish::pack::{entity, place_at, request};
    let host = &mut session.host;
    host.step(&[request(host, entity(host, "AMCV"), "AMCV_Deploy")])
        .unwrap();
    place_at(host, "GAPOWR", 8, 1);
    let radar = place_at(host, "AMRADR", 11, 1);
    for _ in 0..60 {
        host.step(&[]).unwrap();
    }
    let observe = |host: &SessionHost, visuals: &mut SceneVisuals| {
        let frame = host.snapshot_for(HouseId(0), None);
        visuals
            .update_with_terrain(&frame, &[], &[], Some(&index), Some(host))
            .unwrap();
        let found = frame
            .entities
            .iter()
            .find(|e| e.handle.0 == radar.to_wire())
            .unwrap();
        let (cfg, assets) = visuals.assets.as_mut().unwrap();
        let layer = cfg
            .layers(found.template_id)
            .iter()
            .position(|l| l.name == "Layer_PowerIcon")
            .unwrap();
        let frames: Vec<_> = (0..7)
            .map(|index| {
                assets
                    .resolve_layer(
                        cfg,
                        found,
                        layer,
                        crate::visuals::VisualPose::Frame { index },
                    )
                    .unwrap()
                    .frame
            })
            .collect();
        let marker = visuals
            .sprites
            .instances
            .iter()
            .find(|item| {
                item.entity == found.handle && frames.iter().any(|f| f.rgba() == item.frame.rgba())
            })
            .cloned();
        (frame, marker)
    };
    assert!(observe(host, &mut visuals).1.is_none());
    let toggle = request(host, radar, "Structure_TogglePower");
    host.step(std::slice::from_ref(&toggle)).unwrap();
    host.step(&[]).unwrap();
    let (after, marker) = observe(host, &mut visuals);
    let marker = marker.expect("disabled radar must show its power indicator");
    assert!(!marker.pickable);
    let indicator = sprite::SpriteScene {
        instances: vec![marker.clone()],
    };
    let camera = Camera {
        center: project(marker.position[0], marker.position[1], marker.position[2]),
        zoom: 1.0,
        size: [400.0, 300.0],
    };
    let marker_geometry = geometry::build_with_sprites(
        &camera,
        &index,
        &cached,
        (&after, &[], &indicator),
        &BTreeSet::new(),
        None,
        &[],
    );
    let empty_geometry = geometry::build(
        &camera,
        &index,
        &cached,
        (&RenderFramePacket::default(), &[]),
        &BTreeSet::new(),
        None,
        &[],
    );
    let visible = renderer.render(&camera, &cached, &marker_geometry);
    let empty = renderer.render(&camera, &cached, &empty_geometry);
    assert!(
        visible != empty,
        "indicator must produce visible GPU pixels"
    );
    host.step(&[toggle]).unwrap();
    host.step(&[]).unwrap();
    assert!(observe(host, &mut visuals).1.is_none());
}
