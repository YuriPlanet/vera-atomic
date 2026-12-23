// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Reproducible captures through the regular sandbox visual and GPU pipeline.
#[path = "fog_demo_capture.rs"]
mod fog_demo;
#[path = "sandbox_capture/metrics.rs"]
mod metrics;
#[path = "sandbox_capture/motion.rs"]
mod motion;
use super::{SceneLighting, SceneVisuals, append_effects};
use crate::{
    Camera,
    app::{
        scenario::{SceneFile, load_scenario_map_with_art},
        session::{RuleLayerFile, ScenarioSession},
    },
    geometry::{self, CacheStats, StaticGeometry},
    gpu::profile_offscreen,
    project,
    session::SessionHost,
    terrain::TerrainIndex,
    visuals::VisualConfig,
};
use engine_render_proto::{Handle, RenderFramePacket, fx::CueKind};
use engine_sim::{Command, EntityId, HouseId, Position};
use metrics::{assert_animation_material, changed_pixels, record_roi};
use std::{collections::BTreeSet, io::Write, path::PathBuf};

fn find(host: &SessionHost, name: &str) -> EntityId {
    let template = host.symbols().template(name).unwrap();
    host.sim()
        .entities()
        .find(|&id| {
            host.sim().template(id) == Some(template) && host.sim().owner(id) == Some(HouseId(0))
        })
        .unwrap()
}

fn advance(
    host: &mut SessionHost,
    visuals: &mut SceneVisuals,
    index: &TerrainIndex,
    commands: &[Command],
) -> RenderFramePacket {
    host.step(commands).unwrap();
    let frame = host.snapshot();
    assert_eq!(
        visuals
            .update_with_terrain(
                &frame,
                &frame.transient_fx.cues,
                &Vec::<Option<i64>>::new(),
                Some(index),
                Some(host)
            )
            .unwrap(),
        0
    );
    visuals.observe_cloak(&frame, host);
    frame
}

fn request(host: &SessionHost, caster: EntityId, name: &str) -> Command {
    Command::RequestAbility {
        house: HouseId(0),
        caster: caster.into(),
        ability: host.symbols().ability(name).unwrap(),
    }
}

fn camera_at(frame: &RenderFramePacket, entity: EntityId) -> Camera {
    let e = frame
        .entities
        .iter()
        .find(|e| e.handle == Handle(entity.to_wire()))
        .unwrap();
    let [x, y, z] = [e.x, e.y, e.z].map(|v| (v as f64 / 4_294_967_296.0) as f32);
    Camera {
        center: project(x, y, z),
        zoom: 1.0,
        size: [960.0, 640.0],
    }
}

fn capture(
    host: &SessionHost,
    frame: &RenderFramePacket,
    visuals: &SceneVisuals,
    index: &TerrainIndex,
    terrain: &mut StaticGeometry,
    camera: &Camera,
    name: &str,
) -> Vec<u8> {
    capture_variant(
        host, frame, visuals, index, terrain, camera, name, None, true, None, 0,
    )
}

#[allow(clippy::too_many_arguments)]
fn capture_variant(
    host: &SessionHost,
    frame: &RenderFramePacket,
    visuals: &SceneVisuals,
    index: &TerrainIndex,
    terrain: &mut StaticGeometry,
    camera: &Camera,
    name: &str,
    hidden_layer: Option<Handle>,
    styled: bool,
    hidden_material: Option<&std::sync::Arc<crate::sprite::SpriteFrame>>,
    omit_last: usize,
) -> Vec<u8> {
    let mut lighting = SceneLighting::new(visuals.config().unwrap().lighting());
    lighting.update(frame, visuals.config());
    lighting.relight(terrain, host.terrain());
    let mut sprites = visuals.sprites.clone();
    sprites.instances.truncate(
        sprites
            .instances
            .len()
            .checked_sub(omit_last)
            .expect("enough appended sprites"),
    );
    if let Some(entity) = hidden_layer {
        sprites
            .instances
            .retain(|sprite| sprite.entity != entity || sprite.primary);
    }
    if let Some(material) = hidden_material {
        sprites
            .instances
            .retain(|sprite| !std::sync::Arc::ptr_eq(&sprite.frame, material));
    }
    lighting.apply(index, &mut sprites);
    if styled {
        visuals.apply_cloak(&mut sprites, frame.frame, 1.0);
    }
    let observations = ["HTNK", "VisualTank", "GACNST"]
        .into_iter()
        .flat_map(|name| {
            let template = host.symbols().template(name).map(|value| value.0);
            frame
                .entities
                .iter()
                .filter(move |entity| Some(entity.template_id) == template && entity.house == 0)
                .filter_map(|entity| {
                    let sprite = sprites
                        .instances
                        .iter()
                        .find(|sprite| sprite.entity == entity.handle && sprite.primary)?;
                    Some(format!(
                        "{name} handle={:?} facing={} light={:?} tint={:?}",
                        entity.handle, entity.facing, sprite.lighting, sprite.tint
                    ))
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut geometry = geometry::build_with_sprites(
        camera,
        index,
        terrain,
        (frame, &Vec::<Option<i64>>::new(), &sprites),
        &BTreeSet::new(),
        None,
        &[],
    );
    append_effects(&mut geometry, camera, index, visuals, frame.frame);
    let result = pollster::block_on(profile_offscreen(camera, terrain, &geometry, 1)).unwrap();
    assert!(result.draw_calls.terrain > 0 && result.sprite_counts.opaque > 0);
    if let Some(root) = std::env::var_os("VERA_TEST_ARTIFACT_DIR") {
        let root = PathBuf::from(root);
        std::fs::create_dir_all(&root).unwrap();
        let mut out = std::io::BufWriter::new(
            std::fs::File::create(root.join(format!("{name}.ppm"))).unwrap(),
        );
        write!(out, "P6\n960 640\n255\n").unwrap();
        for pixel in result.rgba.as_chunks::<4>().0 {
            out.write_all(&pixel[..3]).unwrap();
        }
        let report = format!(
            "capture={name}\nframe={}\nentities={}\nresources={}\ncamera={:?}\nzoom={}\nresolution=960x640\nadapter={}\nbackend={}\nsprites={:?}\ndraws={:?}\n{}\n",
            frame.frame,
            frame.entities.len(),
            frame.resources.len(),
            camera.center,
            camera.zoom,
            result.adapter_name,
            result.backend,
            result.sprite_counts,
            result.draw_calls,
            observations
        );
        print!("{report}");
        std::fs::write(root.join(format!("{name}.txt")), report).unwrap();
    }
    result.rgba
}

#[test]
#[ignore = "requires installed retail YR assets and a GPU adapter"]
fn retail_sandbox_fixed_camera_visual_states() {
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/yr-sandbox");
    let scene = SceneFile::read(&dir.join("scene.ini")).unwrap();
    let rules = RuleLayerFile::read(&dir.join("rules.ini")).unwrap();
    let (loaded, art) =
        load_scenario_map_with_art(&dir.join("yrsandbox.map"), &root, &scene).unwrap();
    let mut session =
        ScenarioSession::from_map_with_scene(loaded.map, Some(&rules), &scene).unwrap();
    let host = &mut session.host;
    host.enable_presentation();
    let config = VisualConfig::compile(
        "visuals.ini",
        &std::fs::read_to_string(dir.join("visuals.ini")).unwrap(),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let mut visuals = SceneVisuals::load(config, art.source(), host.map().bounds()).unwrap();
    let index = TerrainIndex::with_art(host.terrain(), &art.terrain).unwrap();
    let mut terrain =
        StaticGeometry::with_art(host.terrain(), &art.terrain, &CacheStats::default()).unwrap();
    let frame = advance(host, &mut visuals, &index, &[]);
    let amcv = find(host, "AMCV");
    let htnk = find(host, "HTNK");
    let visual_tank = find(host, "VisualTank");
    let building_camera = camera_at(&frame, amcv);
    let tank_handle = Handle(htnk.to_wire());
    assert!(
        visuals
            .sprites
            .instances
            .iter()
            .any(|sprite| sprite.entity == tank_handle && sprite.frame.darken())
    );
    let mut light = SceneLighting::new(visuals.config().unwrap().lighting());
    light.update(&frame, visuals.config());
    let mut lit = visuals.sprites.clone();
    light.apply(&index, &mut lit);
    let tank_light = lit
        .instances
        .iter()
        .find(|sprite| sprite.entity == tank_handle && sprite.primary)
        .unwrap()
        .lighting;
    assert!(
        tank_light[3] > 0.90 && tank_light[0] > tank_light[2],
        "configured local HTNK light: {tank_light:?}"
    );
    let amcv_shadow = visuals
        .sprites
        .instances
        .iter()
        .find(|sprite| sprite.entity == Handle(amcv.to_wire()) && sprite.frame.darken())
        .expect("AMCV must have its real voxel shadow")
        .clone();
    let amcv_image = capture(
        host,
        &frame,
        &visuals,
        &index,
        &mut terrain,
        &building_camera,
        "sandbox-baseline-light-and-shadow",
    );
    let amcv_no_shadow = capture_variant(
        host,
        &frame,
        &visuals,
        &index,
        &mut terrain,
        &building_camera,
        "sandbox-amcv-shadow-control",
        Some(Handle(amcv.to_wire())),
        true,
        None,
        0,
    );
    let amcv_changed = changed_pixels(&amcv_image, &amcv_no_shadow, &building_camera, &amcv_shadow);
    record_roi("amcv-shadow", amcv_changed);
    let amcv_body = visuals
        .sprites
        .instances
        .iter()
        .find(|sprite| sprite.entity == Handle(amcv.to_wire()) && sprite.primary)
        .unwrap()
        .frame
        .clone();
    let isolated = capture_variant(
        host,
        &frame,
        &visuals,
        &index,
        &mut terrain,
        &building_camera,
        "sandbox-amcv-shadow-isolated",
        None,
        true,
        Some(&amcv_body),
        0,
    );
    let isolated_control = capture_variant(
        host,
        &frame,
        &visuals,
        &index,
        &mut terrain,
        &building_camera,
        "sandbox-amcv-shadow-isolated-control",
        Some(Handle(amcv.to_wire())),
        true,
        Some(&amcv_body),
        0,
    );
    let isolated_changed =
        changed_pixels(&isolated, &isolated_control, &building_camera, &amcv_shadow);
    record_roi("amcv-shadow-isolated", isolated_changed);
    assert!(
        isolated_changed > 0,
        "AMCV shadow must darken actual terrain pixels"
    );
    let deploy = request(host, amcv, "RetailDeploy");
    advance(host, &mut visuals, &index, &[deploy]);
    let mut frame = advance(host, &mut visuals, &index, &[]);
    let yard = find(host, "GACNST");
    let yard_handle = Handle(yard.to_wire());
    let build_start = visuals
        .sprites
        .instances
        .iter()
        .find(|sprite| sprite.entity == yard_handle && sprite.primary)
        .expect("new yard has a pickable buildup body")
        .clone();
    assert!(build_start.pickable);
    assert!(
        visuals
            .sprites
            .instances
            .iter()
            .any(|sprite| sprite.entity == yard_handle && sprite.frame.darken())
    );
    let start_image = capture(
        host,
        &frame,
        &visuals,
        &index,
        &mut terrain,
        &building_camera,
        "sandbox-yard-buildup-start",
    );
    let start_control = capture_variant(
        host,
        &frame,
        &visuals,
        &index,
        &mut terrain,
        &building_camera,
        "sandbox-yard-buildup-start-control",
        None,
        true,
        Some(&build_start.frame),
        0,
    );
    let start_pixels = changed_pixels(&start_image, &start_control, &building_camera, &build_start);
    assert!(start_pixels > 0, "initial buildup must draw actual pixels");
    record_roi("yard-buildup-start", start_pixels);
    for _ in 0..14 {
        frame = advance(host, &mut visuals, &index, &[]);
    }
    let build_mid = visuals
        .sprites
        .instances
        .iter()
        .find(|sprite| sprite.entity == yard_handle && sprite.primary)
        .unwrap()
        .clone();
    assert!(!std::sync::Arc::ptr_eq(
        &build_start.frame,
        &build_mid.frame
    ));
    let mid_image = capture(
        host,
        &frame,
        &visuals,
        &index,
        &mut terrain,
        &building_camera,
        "sandbox-yard-buildup-middle",
    );
    let mid_control = capture_variant(
        host,
        &frame,
        &visuals,
        &index,
        &mut terrain,
        &building_camera,
        "sandbox-yard-buildup-middle-control",
        None,
        true,
        Some(&build_mid.frame),
        0,
    );
    let mid_pixels = changed_pixels(&mid_image, &mid_control, &building_camera, &build_mid);
    assert!(
        mid_pixels > 0 && start_image != mid_image,
        "middle buildup must advance and draw actual pixels"
    );
    record_roi("yard-buildup-middle", mid_pixels);
    for _ in 0..13 {
        frame = advance(host, &mut visuals, &index, &[]);
    }
    let last_buildup = visuals
        .sprites
        .instances
        .iter()
        .find(|sprite| sprite.entity == yard_handle && sprite.primary)
        .unwrap()
        .clone();
    let last_image = capture(
        host,
        &frame,
        &visuals,
        &index,
        &mut terrain,
        &building_camera,
        "sandbox-yard-buildup-last",
    );
    frame = advance(host, &mut visuals, &index, &[]);
    let settled = visuals
        .sprites
        .instances
        .iter()
        .find(|sprite| sprite.entity == yard_handle && sprite.primary)
        .unwrap()
        .clone();
    assert!(settled.pickable && !std::sync::Arc::ptr_eq(&settled.frame, &build_mid.frame));
    let yard_entity = frame
        .entities
        .iter()
        .find(|entity| entity.handle == yard_handle)
        .unwrap();
    let (config, assets) = visuals.assets.as_mut().unwrap();
    let normal = assets
        .resolve_frame(
            config,
            yard_entity,
            crate::visuals::VisualPose::Idle { elapsed_frames: 0 },
        )
        .unwrap();
    assert!(
        std::sync::Arc::ptr_eq(&settled.frame, &normal.frame),
        "buildup must return to the normal body"
    );
    let end_image = capture(
        host,
        &frame,
        &visuals,
        &index,
        &mut terrain,
        &building_camera,
        "sandbox-yard-buildup-complete",
    );
    let transition = changed_pixels(&last_image, &end_image, &building_camera, &last_buildup);
    assert_eq!(
        (last_buildup.frame.offset_x, last_buildup.frame.offset_y),
        (settled.frame.offset_x, settled.frame.offset_y),
        "stock last buildup and normal body must share their anchor"
    );
    println!(
        "yard terminal transition changed={transition} last_offset=({}, {}) normal_offset=({}, {})",
        last_buildup.frame.offset_x,
        last_buildup.frame.offset_y,
        settled.frame.offset_x,
        settled.frame.offset_y
    );
    record_roi("yard-buildup-transition", transition);
    assert_ne!(end_image, mid_image);
    let console = find(host, "SandboxConsole");
    let before = capture(
        host,
        &frame,
        &visuals,
        &index,
        &mut terrain,
        &building_camera,
        "sandbox-yard-powered",
    );
    let toggle = request(host, console, "ConsolePower");
    advance(host, &mut visuals, &index, &[toggle]);
    for _ in 0..3 {
        frame = advance(host, &mut visuals, &index, &[]);
    }
    assert!(
        visuals
            .sprites
            .instances
            .iter()
            .any(|sprite| sprite.entity == Handle(yard.to_wire())
                && !sprite.primary
                && !sprite.pickable)
    );
    let after = capture(
        host,
        &frame,
        &visuals,
        &index,
        &mut terrain,
        &building_camera,
        "sandbox-yard-low-power",
    );
    assert_ne!(before, after);
    let yard_handle = Handle(yard.to_wire());
    let marker = visuals
        .sprites
        .instances
        .iter()
        .find(|sprite| sprite.entity == yard_handle && !sprite.primary)
        .unwrap();
    let no_marker = capture_variant(
        host,
        &frame,
        &visuals,
        &index,
        &mut terrain,
        &building_camera,
        "sandbox-yard-low-power-control",
        Some(yard_handle),
        true,
        None,
        0,
    );
    let changed = changed_pixels(&after, &no_marker, &building_camera, marker);
    assert!(
        changed > 0,
        "marker must change its own same-frame GPU region"
    );
    record_roi("marker", changed);
    let toggle = request(host, console, "ConsolePower");
    advance(host, &mut visuals, &index, &[toggle]);
    for _ in 0..3 {
        frame = advance(host, &mut visuals, &index, &[]);
    }
    let visual_camera = camera_at(&frame, visual_tank);
    let mut untinted = visuals.sprites.clone();
    visuals.apply_cloak(&mut untinted, frame.frame, 1.0);
    let before_tint = untinted
        .instances
        .iter()
        .find(|sprite| sprite.entity == Handle(visual_tank.to_wire()) && sprite.primary)
        .unwrap()
        .tint;
    let baseline = capture(
        host,
        &frame,
        &visuals,
        &index,
        &mut terrain,
        &visual_camera,
        "sandbox-tint-before-shield",
    );
    let shield = request(host, console, "ConsoleShield");
    advance(host, &mut visuals, &index, &[shield]);
    for _ in 0..3 {
        frame = advance(host, &mut visuals, &index, &[]);
    }
    let mut tinted = visuals.sprites.clone();
    visuals.apply_cloak(&mut tinted, frame.frame, 1.0);
    let after_tint = tinted
        .instances
        .iter()
        .find(|sprite| sprite.entity == Handle(visual_tank.to_wire()) && sprite.primary)
        .unwrap()
        .tint;
    assert_ne!(
        before_tint, after_tint,
        "shield status must affect the actual primary sprite"
    );
    let shielded = capture(
        host,
        &frame,
        &visuals,
        &index,
        &mut terrain,
        &visual_camera,
        "sandbox-tint-shield",
    );
    assert_ne!(baseline, shielded);
    let no_tint = capture_variant(
        host,
        &frame,
        &visuals,
        &index,
        &mut terrain,
        &visual_camera,
        "sandbox-tint-shield-control",
        None,
        false,
        None,
        0,
    );
    let tank_sprite = visuals
        .sprites
        .instances
        .iter()
        .find(|sprite| sprite.entity == Handle(visual_tank.to_wire()) && sprite.primary)
        .unwrap();
    let changed = changed_pixels(&shielded, &no_tint, &visual_camera, tank_sprite);
    assert!(
        changed > 0,
        "shield tint must change the same-frame tank GPU region"
    );
    record_roi("shield", changed);

    let target_template = host.symbols().template("TargetVehicle").unwrap();
    let target = host
        .sim()
        .entities()
        .find(|&id| host.sim().template(id) == Some(target_template))
        .unwrap();
    let target_cell = host.sim().position(target).unwrap().cell_floor();
    let combat_camera = camera_at(&frame, target);
    let occupied: BTreeSet<_> = host
        .sim()
        .entities()
        .filter_map(|id| host.sim().position(id).map(|p| p.cell_floor()))
        .collect();
    let spawn_cell = (-5_i32..=5)
        .flat_map(|dx| (-5_i32..=5).map(move |dy| (dx, dy)))
        .filter(|(dx, dy)| (2..=4).contains(&(dx.abs() + dy.abs())))
        .map(|(dx, dy)| engine_map::CellCoord {
            x: target_cell.x + dx,
            y: target_cell.y + dy,
        })
        .find(|cell| {
            !occupied.contains(cell)
                && host
                    .map()
                    .cell(*cell)
                    .is_some_and(|terrain| !terrain.blocked)
        })
        .expect("free nearby firing cell");
    let spawn = Command::Spawn {
        template: host.symbols().template("HTNK").unwrap(),
        house: HouseId(0),
        position: Position {
            x: engine_math::SimFixed::from_bits((i64::from(spawn_cell.x) << 32) + (1 << 31)),
            y: engine_math::SimFixed::from_bits((i64::from(spawn_cell.y) << 32) + (1 << 31)),
        },
    };
    frame = advance(host, &mut visuals, &index, &[spawn]);
    let shooter = host
        .sim()
        .entities()
        .find(|&id| id != htnk && host.sim().template(id) == host.symbols().template("HTNK"))
        .expect("spawned tank");
    let shell = host.symbols().template("Retail120mmShell").unwrap().0;
    let mut fired = false;
    let mut hit = false;
    let mut destroyed = false;
    let mut projectiles = BTreeSet::new();
    for _ in 0..650 {
        for cue in &frame.transient_fx.cues {
            if let CueKind::ProjectileLaunched {
                projectile,
                source,
                template,
                ..
            } = cue.kind
                && source == Handle(shooter.to_wire())
                && template == shell
            {
                projectiles.insert(projectile);
            }
        }
        if !fired && frame.transient_fx.cues.iter().any(|cue| matches!(cue.kind, CueKind::WeaponFired { source, .. } if source == Handle(shooter.to_wire()))) {
            let sprite = assert_animation_material(&mut visuals, "SandboxMuzzleMarker");
            let image = capture(host, &frame, &visuals, &index, &mut terrain, &combat_camera, "sandbox-real-muzzle");
            let control = capture_variant(host, &frame, &visuals, &index, &mut terrain, &combat_camera, "sandbox-real-muzzle-control", None, true, Some(&sprite.frame), 0);
            let changed = changed_pixels(&image, &control, &combat_camera, &sprite);
            assert!(changed > 0, "authored muzzle must change GPU pixels");
            record_roi("muzzle", changed);
            fired = true;
        }
        if !hit && frame.transient_fx.cues.iter().any(|cue| matches!(cue.kind, CueKind::ProjectileArrived { projectile, template, .. } if template == shell && projectiles.contains(&projectile))) {
            let sprite = assert_animation_material(&mut visuals, "SandboxImpact");
            let image = capture(host, &frame, &visuals, &index, &mut terrain, &combat_camera, "sandbox-real-impact");
            let control = capture_variant(host, &frame, &visuals, &index, &mut terrain, &combat_camera, "sandbox-real-impact-control", None, true, Some(&sprite.frame), 0);
            let changed = changed_pixels(&image, &control, &combat_camera, &sprite);
            assert!(changed > 0, "authored impact must change GPU pixels");
            record_roi("impact", changed);
            hit = true;
        }
        if frame.transient_fx.cues.iter().any(|cue| matches!(cue.kind, CueKind::EntityDestroyed { entity, .. } if entity == Handle(target.to_wire()))) {
            assert!(visuals.debris.count() > 0);
            for _ in 0..4 { frame = advance(host, &mut visuals, &index, &[]); }
            let count = visuals.debris.count();
            let fragments = visuals.sprites.instances[visuals.sprites.instances.len()-count..].to_vec();
            assert!(fragments.iter().all(|sprite| sprite.entity == Handle(u64::MAX)));
            let image = capture(host, &frame, &visuals, &index, &mut terrain, &combat_camera, "sandbox-real-voxel-debris");
            let control = capture_variant(host, &frame, &visuals, &index, &mut terrain, &combat_camera, "sandbox-real-voxel-debris-control", None, true, None, count);
            let changed: usize = fragments.iter().map(|sprite| changed_pixels(&image, &control, &combat_camera, sprite)).sum();
            record_roi("debris-flight", changed);
            for _ in 0..50 { advance(host, &mut visuals, &index, &[]); }
            let settled = visuals.sprites.instances[visuals.sprites.instances.len()-count..].iter().map(|sprite| sprite.position).collect::<Vec<_>>();
            frame = advance(host, &mut visuals, &index, &[]);
            let next = visuals.sprites.instances[visuals.sprites.instances.len()-count..].iter().map(|sprite| sprite.position).collect::<Vec<_>>();
            assert_eq!(settled, next, "settled fragments must remain stationary");
            let settled_image = capture(host, &frame, &visuals, &index, &mut terrain, &combat_camera, "sandbox-real-voxel-settled");
            let settled_control = capture_variant(host, &frame, &visuals, &index, &mut terrain, &combat_camera, "sandbox-real-voxel-settled-control", None, true, None, count);
            let fragments = &visuals.sprites.instances[visuals.sprites.instances.len()-count..];
            let changed: usize = fragments.iter().map(|sprite| changed_pixels(&settled_image, &settled_control, &combat_camera, sprite)).sum();
            assert!(changed > 0, "settled voxel debris must change GPU pixels");
            record_roi("debris-settled", changed);
            destroyed = true;
            break;
        }
        frame = advance(host, &mut visuals, &index, &[]);
    }
    assert!(
        fired && hit && destroyed,
        "expected real shot, impact, and debris: fired={fired} hit={hit} destroyed={destroyed}"
    );
    motion::assert_moving_amcv_shadow(&root, &dir);
}
