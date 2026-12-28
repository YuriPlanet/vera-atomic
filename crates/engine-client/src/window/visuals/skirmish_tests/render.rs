// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    Camera,
    geometry::{self, CacheStats, StaticGeometry},
    gpu::profile_offscreen,
    project, project_cell,
    sidebar_render::{append_footprint, append_sidebar},
    sprite,
    visuals::VisualConfig,
};
use crate::{
    app::retail,
    window::{
        outcome,
        visuals::{SceneVisuals, append_effects, append_meters, meter_colors},
    },
};
use std::{
    io::{BufWriter, Write},
    path::Path,
};

mod alamo;
mod canvas_capture;
mod canvas_capture_ink;
mod canvas_world;
mod classic_canvas_capture;
mod pack_world;
mod rail_capture;

fn write_ppm(path: &Path, rgba: &[u8]) {
    let [width, height] = SCREEN;
    let mut file = BufWriter::new(std::fs::File::create(path).unwrap());
    writeln!(file, "P6\n{width} {height}\n255").unwrap();
    for color in rgba.as_chunks::<4>().0 {
        file.write_all(&color[..3]).unwrap();
    }
    file.flush().unwrap();
}

fn artifact_dir(name: &str) -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os("VERA_TEST_ARTIFACT_DIR")?).join(name);
    std::fs::create_dir_all(&path).unwrap();
    Some(path)
}

fn assert_building_front(
    capture: &Checkpoint,
    camera: &Camera,
    terrain: &TerrainIndex,
    scene: &sprite::SpriteScene,
    rgba: &[u8],
) {
    let enemy_yard = capture
        .frame
        .entities
        .iter()
        .find(|entity| {
            entity.identity.known_house() == Some(OPPONENT.0)
                && entity.x >> 32 == 120
                && entity.y >> 32 == 91
        })
        .unwrap();
    let item = scene
        .instances
        .iter()
        .find(|item| item.primary && item.entity == enemy_yard.handle)
        .unwrap();
    let (matches, _) =
        sampled_sprite_pixels(camera, item, rgba, capture.tactical, |[dx, dy], screen| {
            (-32..=32).contains(&dx)
                && (16..=40).contains(&dy)
                && sprite::pick(camera, terrain, scene, screen) == Some(item.entity)
        });
    println!("retail_yard_footprint_pixels_drawn_and_pickable={matches}");
    assert!(
        matches >= 80,
        "flat terrain clipped the lower face of the building"
    );
}

fn assert_retail_aprons(
    host: &SessionHost,
    capture: &Checkpoint,
    camera: &Camera,
    scene: &sprite::SpriteScene,
    rgba: &[u8],
) {
    for name in ["Refinery", "WarFactory"] {
        let template = host.symbols().template(name).unwrap();
        let handle = capture
            .frame
            .entities
            .iter()
            .find(|entity| {
                entity.identity.known_house() == Some(PLAYER.0)
                    && entity.template_id == template.0
                    && !entity.blueprint_pending
            })
            .unwrap()
            .handle;
        let apron = scene
            .instances
            .iter()
            .find(|item| item.entity == handle && !item.primary && !item.pickable)
            .unwrap();
        // The old constant depth of 62 clipped the forward rows of these pads.
        let (matches, sampled) =
            sampled_sprite_pixels(camera, apron, rgba, capture.tactical, |[_, dy], _| dy > 62);
        println!("retail_apron={name} forward_pixels_drawn={matches}/{sampled}");
        assert!(
            sampled >= 400 && matches * 10 >= sampled * 9,
            "{name} apron is clipped"
        );
    }
}

fn sampled_sprite_pixels(
    camera: &Camera,
    item: &sprite::SpriteInstance,
    rgba: &[u8],
    tactical: [f32; 4],
    include: impl Fn([i32; 2], [f32; 2]) -> bool,
) -> (usize, usize) {
    let [x, y, z] = item.position;
    let [left, top] = camera.screen(project(x, y, z));
    let width = item.frame.width as usize;
    let pixels = rgba.as_chunks::<4>().0;
    let mut matches = 0;
    let mut sampled = 0;
    for (index, color) in item.frame.rgba().as_chunks::<4>().0.iter().enumerate() {
        let dx = item.frame.offset_x + (index % width) as i32;
        let dy = item.frame.offset_y + (index / width) as i32;
        if color[3] != 255 {
            continue;
        }
        let sx = (left + dx as f32).round() as i32;
        let sy = (top + dy as f32).round() as i32;
        if !crate::sidebar::hud_layout::HudLayout::contains(tactical, [sx as f32, sy as f32])
            || !include([dx, dy], [sx as f32 + 0.5, sy as f32 + 0.5])
        {
            continue;
        }
        sampled += 1;
        let actual = pixels[sy as usize * SCREEN[0] as usize + sx as usize];
        if actual[..3]
            .iter()
            .zip(&color[..3])
            .all(|(a, b)| a.abs_diff(*b) <= 1)
        {
            matches += 1;
        }
    }
    (matches, sampled)
}

fn assert_retail_layers(
    host: &SessionHost,
    frame: &RenderFramePacket,
    scene: &sprite::SpriteScene,
) {
    let expected = [
        ("Yard", 2),
        ("PowerPlant", 2),
        ("Refinery", 5),
        ("Barracks", 2),
        ("WarFactory", 5),
        ("Tank", 3),
    ];
    for (name, count) in expected {
        let template = host.symbols().template(name).unwrap();
        for entity in frame
            .entities
            .iter()
            .filter(|entity| entity.template_id == template.0)
        {
            let items: Vec<_> = scene
                .instances
                .iter()
                .filter(|item| item.entity == entity.handle)
                .collect();
            assert_eq!(
                items.len(),
                if entity.blueprint_pending { 1 } else { count },
                "{name}"
            );
            assert_eq!(
                items.iter().filter(|item| item.primary).count(),
                1,
                "{name}"
            );
            if name == "Tank" {
                assert!(
                    items.iter().all(|item| item
                        .frame
                        .rgba()
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|pixel| pixel[3] != 0)),
                    "{name} has an undrawn part"
                );
            }
        }
    }
}

fn assert_retail_voxel_lighting(
    host: &SessionHost,
    initial: &RenderFramePacket,
    visuals: &mut SceneVisuals,
    source: &impl engine_assets::ArchiveSource,
    visual_ini: &str,
) {
    let without_vpl: String = visual_ini
        .lines()
        .filter(|line| !line.starts_with("VPL="))
        .collect::<Vec<_>>()
        .join("\n");
    let unlit_config = VisualConfig::compile(
        "anytown/unlit-compare.ini",
        &without_vpl,
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let mut unlit = SceneVisuals::load(unlit_config, source, host.map().bounds()).unwrap();
    let opacity = Vec::<Option<i64>>::new();
    for scene in [&mut *visuals, &mut unlit] {
        scene.update(initial, &[], &opacity).unwrap();
    }
    for name in ["MCV", "Harvester", "Tank"] {
        let template = host.symbols().template(name).unwrap();
        let handle = initial
            .entities
            .iter()
            .find(|entity| entity.template_id == template.0)
            .unwrap()
            .handle;
        let mut changed = 0;
        let lit = visuals
            .sprites
            .instances
            .iter()
            .filter(|item| item.entity == handle);
        let raw = unlit
            .sprites
            .instances
            .iter()
            .filter(|item| item.entity == handle);
        assert_eq!(lit.clone().count(), raw.clone().count());
        for (lit, raw) in lit.zip(raw) {
            assert_eq!(
                (lit.frame.width, lit.frame.height),
                (raw.frame.width, raw.frame.height)
            );
            changed += lit
                .frame
                .rgba()
                .as_chunks::<4>()
                .0
                .iter()
                .zip(raw.frame.rgba().as_chunks::<4>().0)
                .filter(|(lit, raw)| lit != raw)
                .count();
        }
        println!("vpl_voxel={name} changed_pixels={changed}");
        assert!(changed > 20, "{name} should display VPL palette changes");
    }
}

fn draw(
    host: &SessionHost,
    name: &str,
    capture: &Checkpoint,
    index: &TerrainIndex,
    terrain: &StaticGeometry,
    visuals: &mut SceneVisuals,
    log_dir: Option<&Path>,
) {
    let mut center = project_cell(116, 96, index.height(116, 96));
    center[0] += if name == "placement" { 65.0 } else { 185.0 };
    let camera = Camera {
        center,
        zoom: 1.0,
        size: SCREEN.map(|v| v as f32),
    };
    let sample = std::time::Instant::now();
    let colors = meter_colors(visuals.config());
    visuals
        .update(
            &capture.frame,
            &capture.frame.transient_fx.cues,
            &Vec::<Option<i64>>::new(),
        )
        .unwrap();
    let mut geometry = geometry::build_with_sprites(
        &camera,
        index,
        terrain,
        (&capture.frame, &[], &visuals.sprites),
        &capture.selection,
        None,
        &[],
    );
    append_effects(&mut geometry, &camera, index, visuals, capture.frame.frame);
    let meters = append_meters(
        &mut geometry,
        &camera,
        &capture.frame,
        &visuals.sprites,
        &colors,
        (&capture.selection, None),
    );
    append_footprint(&mut geometry, &capture.preview);
    append_sidebar(&mut geometry, &camera, &capture.sidebar);
    if let Some(result) = capture.outcome {
        let caption = outcome::result_draws(
            result,
            None,
            &mut Default::default(),
            [0., 0., camera.size[0], camera.size[1]],
            1.,
            1.,
        );
        append_sidebar(&mut geometry, &camera, &caption);
    }
    let prepare_ms = sample.elapsed().as_secs_f64() * 1000.0;
    let mut profile =
        pollster::block_on(profile_offscreen(&camera, terrain, &geometry, 30)).unwrap();
    assert!(profile.draw_calls.terrain > 0);
    assert!(profile.draw_calls.opaque_sprites > 0);
    assert!(profile.draw_calls.dynamic > 0);
    if name == "placement" {
        assert!(profile.draw_calls.transparent_sprites > 0);
        if visuals.authored_sprites != 0 {
            assert_building_front(capture, &camera, index, &visuals.sprites, &profile.rgba);
        }
    }
    if name == "battle" {
        assert!(profile.draw_calls.effects > 0);
        assert_retail_aprons(host, capture, &camera, &visuals.sprites, &profile.rgba);
    }
    profile.frame_times.sort_unstable();
    let millis = |index: usize| profile.frame_times[index].as_secs_f64() * 1000.0;
    println!(
        "capture={name} frame={} adapter={} backend={} sprites={} meters={meters} draws={:?} prepare_cold_ms={prepare_ms:.3} complete_ms_median={:.3} complete_ms_p95={:.3} complete_ms_max={:.3}",
        capture.frame.frame,
        profile.adapter_name,
        profile.backend,
        visuals.sprites.instances.len(),
        profile.draw_calls,
        millis(15),
        millis(28),
        millis(29)
    );
    if let Some(directory) = log_dir {
        write_ppm(&directory.join(format!("{name}.ppm")), &profile.rgba);
    }
}

#[test]
#[ignore = "requires the local, existing retail YR assets and a GPU adapter"]
fn retail_anytown_complete_match_with_gpu_profile() {
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT"));
    let log_dir = artifact_dir("retail-anytown-skirmish");
    let (loaded, art) =
        retail::load_retail_map_with_art(&root, "multimd.mix", "XMP03T4.MAP").unwrap();
    assert_eq!(loaded.map.fingerprint(), retail::fixtures::ANYTOWN_MAP);
    let Match {
        host,
        replay,
        initial,
        placement,
        battle,
        victory,
    } = play(loaded.map);
    if let Some(directory) = &log_dir {
        replay
            .write_file(directory.join("anytown.vareplay"))
            .unwrap();
    }
    let visual_ini = std::fs::read_to_string(fixture("visuals.ini")).unwrap();
    let config = VisualConfig::compile(
        "anytown/visuals.ini",
        &visual_ini,
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let mut visuals = SceneVisuals::load(config, art.source(), host.map().bounds()).unwrap();
    assert_retail_voxel_lighting(&host, &initial, &mut visuals, art.source(), &visual_ini);
    let stats = CacheStats::default();
    let terrain = StaticGeometry::with_art(host.terrain(), &art.terrain, &stats).unwrap();
    let index = TerrainIndex::with_art(host.terrain(), &art.terrain).unwrap();
    for (name, checkpoint) in [
        ("placement", &placement),
        ("battle", &battle),
        ("victory", &victory),
    ] {
        draw(
            &host,
            name,
            checkpoint,
            &index,
            &terrain,
            &mut visuals,
            log_dir.as_deref(),
        );
        assert_eq!(visuals.authored_sprites, checkpoint.frame.entities.len());
        assert_retail_layers(&host, &checkpoint.frame, &visuals.sprites);
    }
    assert_eq!(stats.builds(), 1);
}

#[test]
#[ignore = "captures the installed retail scenario with an offscreen GPU adapter"]
fn retail_classic_skirmish_effect_image() {
    use crate::session::ai::AiPlan;
    use crate::sidebar::StringTable;

    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT"));
    let output = artifact_dir("retail-classic-skirmish");
    let classic = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/classic-rules");
    let scene = SceneFile::read(&classic.join("retail-scene.ini")).unwrap();
    let rules = RuleLayerFile::read(&classic.join("retail-rules.ini")).unwrap();
    let (loaded, art) = retail::load_retail_scene_map_with_art(
        &root,
        "multimd.mix",
        "XMP03T4.MAP",
        &scene.retail().unwrap().projection(),
    )
    .unwrap();
    let mut host = ScenarioSession::from_retail_scene(loaded, Some(&rules), &scene)
        .unwrap()
        .host;
    let imported_resources: BTreeSet<_> = host
        .snapshot_for(PLAYER, None)
        .resources
        .iter()
        .map(|cell| (cell.x, cell.y, cell.resource))
        .collect();
    host.enable_presentation();
    let ai = std::fs::read_to_string(classic.join("ai.ini")).unwrap();
    host.configure_ai(Some(
        AiPlan::compile(
            "classic-ai/ai.ini",
            &ai,
            host.rules(),
            host.symbols(),
            host.houses().len(),
        )
        .unwrap(),
    ))
    .unwrap();
    for _ in 0..240 {
        host.step(&[]).unwrap();
    }
    let strings = std::fs::read_to_string(classic.join("strings.ini")).unwrap();
    let strings = StringTable::compile(None, Some(("classic-ai/strings.ini", &strings))).unwrap();
    let sidebar_path = classic.join("sidebar.ini");
    let sidebar_ini = crate::ini::read_bundle(&sidebar_path, 1024 * 1024).unwrap();
    let mut sidebar = WindowSidebar::compile_with_strings(
        &sidebar_path.to_string_lossy(),
        &sidebar_ini,
        host.rules(),
        host.symbols(),
        None,
        &strings,
    )
    .unwrap();
    sidebar.enable_minimap();
    sidebar.load_cameos(&art.cameo_source().unwrap());
    assert!(sidebar.select_tactical_tab(TacticalTab::Structure));
    let yard = collect(&host, PLAYER, "Yard");
    assert!(
        !yard.is_empty(),
        "the classic AI should deploy the base before the capture"
    );
    let frame = host.snapshot_for(PLAYER, None);
    let live_resources = frame.resources.iter().filter(|cell| cell.amount > 0);
    assert!(live_resources.clone().count() > 0);
    assert!(
        live_resources
            .clone()
            .all(|cell| imported_resources.contains(&(cell.x, cell.y, cell.resource)))
    );
    println!(
        "original_resource_cells={} live_resource_cells={}",
        imported_resources.len(),
        live_resources.count()
    );
    sidebar
        .refresh(&host, &frame, &selection(&yard), SCREEN)
        .unwrap();

    let visual_ini = std::fs::read_to_string(classic.join("visuals.ini")).unwrap();
    let config = VisualConfig::compile(
        "classic-ai/visuals.ini",
        &visual_ini,
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let mut visuals = SceneVisuals::load(config, art.source(), host.map().bounds()).unwrap();
    visuals
        .update(&frame, &frame.transient_fx.cues, &Vec::<Option<i64>>::new())
        .unwrap();
    for (name, dimensions) in [("Wall", [42, 43]), ("Defense", [48, 29])] {
        let template = host.symbols().template(name).unwrap();
        let entities: Vec<_> = frame
            .entities
            .iter()
            .filter(|entity| entity.template_id == template.0 && !entity.blueprint_pending)
            .collect();
        assert!(!entities.is_empty(), "capture must contain {name}");
        for entity in entities {
            let item = visuals
                .sprites
                .instances
                .iter()
                .find(|item| item.entity == entity.handle && item.primary)
                .expect("placed object has a primary sprite");
            assert_eq!([item.frame.width, item.frame.height], dimensions, "{name}");
            assert!(
                item.frame
                    .rgba()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| pixel[3] != 0)
            );
        }
    }
    let index = TerrainIndex::with_art(host.terrain(), &art.terrain).unwrap();
    let terrain =
        StaticGeometry::with_art(host.terrain(), &art.terrain, &CacheStats::default()).unwrap();
    let mut center = project_cell(112, 101, index.height(112, 101));
    center[0] += 105.0;
    let camera = Camera {
        center,
        zoom: 1.0,
        size: SCREEN.map(|value| value as f32),
    };
    let selected = selection(&yard);
    let mut minimap = crate::window::minimap::Minimap::new(host.terrain());
    minimap.set_rules(host.rules());
    minimap.set_house_colors(visuals.config());
    minimap.set_terrain_art(host.terrain(), &art.terrain, &art.radar);
    if let Some(directory) = output.as_ref() {
        let canvas_dir = directory.join("canvas");
        std::fs::create_dir_all(&canvas_dir).unwrap();
        classic_canvas_capture::capture(
            &canvas_dir,
            &host,
            &frame,
            &camera,
            &index,
            &terrain,
            &visuals,
            &selected,
            &mut sidebar,
            &mut minimap,
            art.source(),
        );
    }
    let hud = sidebar.hud_layout(SCREEN);
    let mut geometry = geometry::build_with_sprites(
        &camera,
        &index,
        &terrain,
        (&frame, &[], &visuals.sprites),
        &selected,
        None,
        &[],
    );
    append_effects(&mut geometry, &camera, &index, &visuals, frame.frame);
    append_meters(
        &mut geometry,
        &camera,
        &frame,
        &visuals.sprites,
        &meter_colors(visuals.config()),
        (&selected, None),
    );
    append_sidebar(
        &mut geometry,
        &camera,
        &sidebar.layout.as_ref().unwrap().draws,
    );
    if let (Some(outer), Some(inner)) = (hud.radar_outer, hud.radar_inner) {
        append_sidebar(
            &mut geometry,
            &camera,
            &minimap.draws(outer, inner, hud.tactical, &camera, &frame),
        );
    }
    let capture = pollster::block_on(profile_offscreen(&camera, &terrain, &geometry, 1)).unwrap();
    assert!(capture.draw_calls.terrain > 0 && capture.draw_calls.opaque_sprites > 0);
    for name in ["Refinery", "Barracks", "WarFactory"] {
        let template = host.symbols().template(name).unwrap();
        let building = frame
            .entities
            .iter()
            .find(|building| {
                building.identity.known_house() == Some(PLAYER.0)
                    && building.template_id == template.0
                    && !building.blueprint_pending
            })
            .unwrap();
        let item = visuals
            .sprites
            .instances
            .iter()
            .find(|item| item.primary && item.entity == building.handle)
            .unwrap();
        let mut depths = item
            .frame
            .depth()
            .iter()
            .copied()
            .filter(|value| value.is_finite());
        let first_depth = depths.next().unwrap();
        assert!(
            depths.any(|depth| depth != first_depth),
            "{name} body depth is flat"
        );
        let (drawn, _) =
            sampled_sprite_pixels(&camera, item, &capture.rgba, hud.tactical, |_, screen| {
                sprite::pick(&camera, &index, &visuals.sprites, screen) == Some(building.handle)
            });
        println!("{name} visible and pickable sprite pixels={drawn}");
        assert!(
            drawn >= 80,
            "{name} should have visible and pickable body pixels"
        );
    }
    println!(
        "classic preview frame={} adapter={} draws={:?}",
        frame.frame, capture.adapter_name, capture.draw_calls
    );
    if let Some(output) = output {
        write_ppm(&output.join("classic-skirmish.ppm"), &capture.rgba);
    }
}

#[test]
#[ignore = "requires a GPU adapter for repository-owned illustrative geometry"]
fn gpu_anytown_synthetic_effect_image() {
    let Match {
        host, placement, ..
    } = play(flat_map());
    let log_dir = artifact_dir("synthetic-skirmish");
    let terrain = StaticGeometry::new(host.terrain(), &CacheStats::default());
    let index = TerrainIndex::new(host.terrain());
    let mut visuals = SceneVisuals::new(host.map().bounds());
    draw(
        &host,
        "placement",
        &placement,
        &index,
        &terrain,
        &mut visuals,
        log_dir.as_deref(),
    );
}
