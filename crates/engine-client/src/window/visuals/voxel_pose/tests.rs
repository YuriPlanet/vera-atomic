// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_assets::{ArchiveSource, AssetError, SharedBytes};
use engine_render_proto::{
    Layer,
    fx::{Point, Pose},
};
use std::sync::Arc;

pub(super) struct PoseSource;
impl ArchiveSource for PoseSource {
    fn read(&self, name: &str, _: usize) -> Result<Option<SharedBytes>, AssetError> {
        let bytes = match name {
            "body.vxl" => voxel_bytes(),
            "body.hva" => voxel_hva(),
            "unit.pal" => vec![32; 768],
            _ => return Ok(None),
        };
        Ok(Some(Arc::<[u8]>::from(bytes).into()))
    }
}

pub(super) fn actor(handle: u64, template: u32, x: i64, y: i64, z: i64, house: u32) -> Entity {
    Entity {
        handle: Handle(handle),
        x,
        y,
        z,
        layer: Layer::Air,
        surface_id: 0,
        facing: 0,
        identity: engine_render_proto::Identity::trusted(house),
        template_id: template,
        blueprint_pending: false,
        health: None,
        turret_facing: None,
        teleport_seq: Some(0),
    }
}

#[test]
fn observations_do_not_infer_across_gaps_reuse_or_teleports() {
    let c = engine_schema::compile_ini("rules", "[Entity:Shot]\n").unwrap();
    let template = c.symbols.template("Shot").unwrap().0;
    let config = VisualConfig::compile("visual", "[Visual:Shot]\nKind=VXL\nImage=shot.vxl\nHVA=shot.hva\nPalette=unit.pal\nVoxelVelocity=yes\nVoxelSlerp=yes\n", &c.rules, &c.symbols).unwrap();
    let mut tracker = VoxelTracker::default();
    let mut shot = actor(3, template, 0, 0, 0, 0);
    let frame = |n, e| RenderFramePacket {
        frame: n,
        entities: vec![e],
        ..Default::default()
    };
    tracker.observe(&config, &frame(1, shot), &[]);
    assert_eq!(tracker.orientation(shot.handle, 1.0), None);
    shot.x = 1 << 32;
    tracker.observe(&config, &frame(2, shot), &[]);
    assert_eq!(tracker.orientation(shot.handle, 1.0), Some((0, 0, 0)));
    shot.y = 1 << 32;
    shot.z = 1 << 32;
    tracker.observe(&config, &frame(3, shot), &[]);
    let middle = tracker.orientation(shot.handle, 0.5).unwrap();
    assert!(middle.0 > 0 && middle.0 < 16384 && middle.1 > 0);
    let moving = tracker.orientation(shot.handle, 1.0);
    tracker.observe(&config, &frame(4, shot), &[]);
    assert_eq!(tracker.orientation(shot.handle, 1.0), moving);
    tracker.observe(&config, &frame(6, shot), &[]);
    assert_eq!(tracker.orientation(shot.handle, 1.0), None);
    shot.teleport_seq = Some(1);
    shot.x += 1 << 32;
    tracker.observe(&config, &frame(7, shot), &[]);
    assert_eq!(tracker.orientation(shot.handle, 1.0), None);
    shot.handle = Handle((1_u64 << 32) | 3);
    tracker.observe(&config, &frame(8, shot), &[]);
    assert_eq!(tracker.orientation(shot.handle, 1.0), None);
}

#[test]
fn reload_without_tracking_keeps_same_frame_observation_then_expires_it() {
    let c = engine_schema::compile_ini("rules", "[Entity:Shot]\n").unwrap();
    let tracked = VisualConfig::compile("visual", "[Visual:Shot]\nKind=VXL\nImage=shot.vxl\nHVA=shot.hva\nPalette=unit.pal\nVoxelVelocity=yes\n", &c.rules, &c.symbols).unwrap();
    let disabled = VisualConfig::compile(
        "visual",
        "[Visual:Shot]\nKind=VXL\nImage=shot.vxl\nHVA=shot.hva\nPalette=unit.pal\n",
        &c.rules,
        &c.symbols,
    )
    .unwrap();
    let shot = actor(3, c.symbols.template("Shot").unwrap().0, 0, 0, 0, 0);
    let frame = |n| RenderFramePacket {
        frame: n,
        entities: vec![shot],
        ..Default::default()
    };
    let mut before = VoxelTracker::default();
    before.observe(&tracked, &frame(1), &[]);
    assert!(before.entries.contains_key(&shot.handle));
    let mut reloaded = before.clone();
    reloaded.observe(&disabled, &frame(1), &[]);
    assert!(reloaded.entries.contains_key(&shot.handle));
    reloaded.observe(&disabled, &frame(2), &[]);
    assert!(reloaded.entries.is_empty());
}

#[test]
fn firer_palette_uses_only_matching_visible_launch_source() {
    let c = engine_schema::compile_ini("rules", "[Entity:Shooter]\n[Entity:Shot]\n").unwrap();
    let shooter = c.symbols.template("Shooter").unwrap().0;
    let shot = c.symbols.template("Shot").unwrap().0;
    let config = VisualConfig::compile("visual", "[Visual:Shot]\nKind=VXL\nImage=shot.vxl\nHVA=shot.hva\nPalette=unit.pal\nFirersPalette=yes\n", &c.rules, &c.symbols).unwrap();
    let source = actor(2, shooter, 0, 0, 0, 4);
    let projectile = actor(3, shot, 0, 0, 0, 1);
    let pose = Pose {
        position: Point { x: 0, y: 0, z: 0 },
        layer: Layer::Air,
        surface_id: 0,
    };
    let cue = Cue {
        frame: 1,
        sequence: 0,
        kind: CueKind::ProjectileLaunched {
            projectile: projectile.handle,
            template: shot,
            source: source.handle,
            source_pose: pose,
            source_facing: 0,
            target: None,
            pose,
            aim: pose.position,
        },
    };
    let mut tracker = VoxelTracker::default();
    let frame = RenderFramePacket {
        frame: 1,
        entities: vec![source, projectile],
        ..Default::default()
    };
    tracker.observe(&config, &frame, &[cue]);
    assert_eq!(
        tracker.firer(projectile.handle),
        Some(Firer {
            template: shooter,
            house: 4
        })
    );
    let mut missed = VoxelTracker::default();
    missed.observe(
        &config,
        &RenderFramePacket {
            entities: vec![projectile],
            ..frame
        },
        &[cue],
    );
    assert_eq!(missed.firer(projectile.handle), None);
}

#[test]
fn steady_turret_offset_tracks_interpolated_chassis_heading() {
    use crate::window::visuals::SceneVisuals;
    let c = engine_schema::compile_ini("rules", "[Entity:Tank]\n").unwrap();
    let text = "[Visual:Tank]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nBodyTurnPerTick=0\n[Layer:Tank:Turret]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nFacing=Turret\nTurretOffset3D=4,0,0\nVoxelSlerp=yes\n";
    let config = VisualConfig::compile("v", text, &c.rules, &c.symbols).unwrap();
    let mut visuals = SceneVisuals::load(config, &PoseSource, None).unwrap();
    let mut tank = actor(1, c.symbols.template("Tank").unwrap().0, 0, 0, 0, 0);
    tank.turret_facing = Some(0);
    let packet = |frame, entity| RenderFramePacket {
        frame,
        entities: vec![entity],
        ..Default::default()
    };
    visuals.update(&packet(1, tank), &[], &[]).unwrap();
    tank.facing = 16384;
    visuals.update(&packet(2, tank), &[], &[]).unwrap();
    let sample = visuals
        .body_samples
        .iter()
        .find(|sample| sample.turret && sample.layer == Some(0))
        .unwrap();
    assert_eq!(sample.previous, 0);
    assert_eq!(sample.previous_body, Some(0));
    let (mut start, mut middle, mut end) = (
        visuals.sprites.clone(),
        visuals.sprites.clone(),
        visuals.sprites.clone(),
    );
    visuals.interpolate_facing(&mut start, 0.0).unwrap();
    visuals.interpolate_facing(&mut middle, 0.5).unwrap();
    visuals.interpolate_facing(&mut end, 1.0).unwrap();
    let frames = [
        &start.instances[1].frame,
        &middle.instances[1].frame,
        &end.instances[1].frame,
    ];
    assert!(!Arc::ptr_eq(frames[0], frames[1]));
    assert!(!Arc::ptr_eq(frames[1], frames[2]));
    assert_ne!(
        (frames[0].offset_x, frames[0].offset_y),
        (frames[2].offset_x, frames[2].offset_y)
    );

    tank.facing = 32768;
    tank.turret_facing = Some(16384);
    visuals.update(&packet(3, tank), &[], &[]).unwrap();
    let sample = visuals
        .body_samples
        .iter()
        .find(|sample| sample.turret && sample.layer == Some(0))
        .unwrap();
    assert_eq!((sample.previous, sample.previous_body), (0, Some(16384)));
    let mut both = visuals.sprites.clone();
    visuals.interpolate_facing(&mut both, 0.5).unwrap();
    tank.facing = 24576;
    tank.turret_facing = Some(8192);
    let (config, assets) = visuals.assets.as_mut().unwrap();
    let expected = assets
        .resolve_layer_with_voxel(
            config,
            &tank,
            0,
            crate::visuals::VisualPose::Idle { elapsed_frames: 0 },
            None,
            VoxelOverrides {
                orientation: Some((8192, 0, 0)),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(Arc::ptr_eq(&both.instances[1].frame, &expected.frame));
}

#[test]
fn ground_vehicle_suspension_smooths_on_normal_tick_updates() {
    use crate::{terrain::TerrainIndex, window::visuals::SceneVisuals};
    use engine_render_proto::{
        Cell, TerrainPacket,
        terrain_art::{TerrainArt, TileImage},
    };
    let rules = engine_schema::compile_ini("rules", "[Entity:Tank]\n").unwrap();
    let config = VisualConfig::compile(
        "v",
        "[Visual:Tank]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nShadow=yes\n",
        &rules.rules,
        &rules.symbols,
    )
    .unwrap();
    let terrain = TerrainPacket {
        cells: vec![
            Cell {
                x: 0,
                y: 0,
                height: 0,
                blocked: false,
            },
            Cell {
                x: 1,
                y: 0,
                height: 0,
                blocked: false,
            },
        ],
    };
    let tile = |ramp| TileImage {
        indices: None,
        ramp: Some(crate::app::retail::tile_ramp(ramp)),
        width: 1,
        height: 1,
        offset_x: 0,
        offset_y: 0,
        rgba: vec![255; 4],
        depth: vec![0],
    };
    let index = TerrainIndex::with_art(
        &terrain,
        &TerrainArt {
            palette: None,
            cells: vec![0, 1],
            tiles: vec![tile(0), tile(1)],
        },
    )
    .unwrap();
    let mut visuals = SceneVisuals::load(config, &PoseSource, None).unwrap();
    let mut tank = actor(
        1,
        rules.symbols.template("Tank").unwrap().0,
        1_i64 << 31,
        1_i64 << 31,
        0,
        0,
    );
    tank.layer = Layer::Ground;
    let packet = |frame, entity| RenderFramePacket {
        frame,
        entities: vec![entity],
        ..Default::default()
    };
    visuals
        .update_with_terrain(&packet(1, tank), &[], &[], Some(&index), None)
        .unwrap();
    tank.x += 1_i64 << 32;
    visuals
        .update_with_terrain(&packet(2, tank), &[], &[], Some(&index), None)
        .unwrap();
    let first = Arc::clone(&visuals.sprites.instances.last().unwrap().frame);
    visuals
        .update_with_terrain(&packet(3, tank), &[], &[], Some(&index), None)
        .unwrap();
    let second = Arc::clone(&visuals.sprites.instances.last().unwrap().frame);
    let (config, assets) = visuals.assets.as_mut().unwrap();
    let target = crate::visuals::voxel::pose::ground_gradient(1, tank.x, tank.y).unwrap();
    let final_pose = assets
        .resolve_frame_with_voxel(
            config,
            &tank,
            crate::visuals::VisualPose::Idle { elapsed_frames: 0 },
            Some(1),
            false,
            VoxelOverrides {
                ground_gradient: Some(target),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(!Arc::ptr_eq(&first, &second));
    assert!(
        !Arc::ptr_eq(&second, &final_pose.frame),
        "normal tick presentation should approach the slope over time"
    );
}

#[test]
fn effective_map_ramp_overrides_visual_art_ramp_for_ground_vehicle() {
    use crate::{session::SessionHost, terrain::TerrainIndex, window::visuals::SceneVisuals};
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_render_proto::{
        Cell, TerrainPacket,
        terrain_art::{TerrainArt, TileImage},
    };
    use engine_sim::HouseSetup;
    let rules = engine_schema::compile_ini("rules", "[Entity:Tank]\n").unwrap();
    let config = VisualConfig::compile(
        "v",
        "[Visual:Tank]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nShadow=yes\n",
        &rules.rules,
        &rules.symbols,
    )
    .unwrap();
    let template = rules.symbols.template("Tank").unwrap().0;
    let map = StaticMap::from_cells(vec![(
        CellCoord { x: 0, y: 0 },
        TerrainCell {
            height: 0,
            blocked: false,
            edges: 15,
            land_type: 0,
            ramp: 1,
        },
    )])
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
    let terrain = TerrainPacket {
        cells: vec![Cell {
            x: 0,
            y: 0,
            height: 0,
            blocked: false,
        }],
    };
    let art = TerrainArt {
        palette: None,
        cells: vec![0],
        tiles: vec![TileImage {
            indices: None,
            ramp: Some(crate::app::retail::tile_ramp(2)),
            width: 1,
            height: 1,
            offset_x: 0,
            offset_y: 0,
            rgba: vec![255; 4],
            depth: vec![0],
        }],
    };
    let index = TerrainIndex::with_art(&terrain, &art).unwrap();
    let mut visuals = SceneVisuals::load(config, &PoseSource, None).unwrap();
    let mut tank = actor(1, template, 1_i64 << 31, 1_i64 << 31, 0, 0);
    tank.layer = Layer::Ground;
    let packet = RenderFramePacket {
        frame: 1,
        entities: vec![tank],
        ..Default::default()
    };
    visuals
        .update_with_terrain(&packet, &[], &[], Some(&index), Some(&host))
        .unwrap();
    let actual = Arc::clone(&visuals.sprites.instances.last().unwrap().frame);
    let (config, assets) = visuals.assets.as_mut().unwrap();
    let config = &*config;
    let pose = crate::visuals::VisualPose::Idle { elapsed_frames: 0 };
    let resolve = |assets: &mut crate::visuals::VisualAssets, ramp| {
        assets
            .resolve_frame_with_voxel(
                config,
                &tank,
                pose,
                Some(ramp),
                false,
                VoxelOverrides {
                    ground_gradient: crate::visuals::voxel::pose::ground_gradient(
                        ramp, tank.x, tank.y,
                    ),
                    ..Default::default()
                },
            )
            .unwrap()
            .frame
    };
    assert!(Arc::ptr_eq(&actual, &resolve(assets, 1)));
    assert!(!Arc::ptr_eq(&actual, &resolve(assets, 2)));
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn gpu_projectile_velocity_pose_changes_drawn_pixels_offscreen() {
    use crate::{
        Camera,
        geometry::{self, CacheStats, StaticGeometry},
        terrain::TerrainIndex,
        window::visuals::SceneVisuals,
    };
    use engine_render_proto::{Cell, TerrainPacket};
    use std::collections::BTreeSet;
    let c = engine_schema::compile_ini("rules", "[Entity:Shot]\n").unwrap();
    let text = "[Visual:Shot]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nVoxelVelocity=yes\nVoxelSlerp=yes\n";
    let config = VisualConfig::compile("v", text, &c.rules, &c.symbols).unwrap();
    let mut visuals = SceneVisuals::load(config, &PoseSource, None).unwrap();
    let mut shot = actor(1, c.symbols.template("Shot").unwrap().0, 0, 0, 0, 0);
    let packet = |frame, entity| RenderFramePacket {
        frame,
        entities: vec![entity],
        ..Default::default()
    };
    visuals.update(&packet(1, shot), &[], &[]).unwrap();
    let mut first = visuals.sprites.clone();
    shot.y = 1 << 32;
    shot.z = 1 << 32;
    visuals.update(&packet(2, shot), &[], &[]).unwrap();
    let mut moved = visuals.sprites.clone();
    first.instances[0].position = [0.5, 0.5, 0.25];
    moved.instances[0].position = first.instances[0].position;
    let terrain = TerrainPacket {
        cells: vec![Cell {
            x: 0,
            y: 0,
            height: 0,
            blocked: false,
        }],
    };
    let index = TerrainIndex::new(&terrain);
    let cached = StaticGeometry::new(&terrain, &CacheStats::default());
    let camera = Camera {
        center: [0.0, 15.0],
        zoom: 2.0,
        size: [96.0; 2],
    };
    let empty = RenderFramePacket::default();
    let render = |scene| {
        let geometry = geometry::build_with_sprites(
            &camera,
            &index,
            &cached,
            (&empty, &[], scene),
            &BTreeSet::new(),
            None,
            &[],
        );
        pollster::block_on(crate::gpu::render_offscreen(&camera, &cached, &geometry)).unwrap()
    };
    let before = render(&first);
    let after = render(&moved);
    assert_ne!(
        before, after,
        "observed projectile velocity changes the drawn voxel pose"
    );
}

#[test]
fn configured_tumbling_debris_settles_and_expires() {
    use crate::{terrain::TerrainIndex, window::visuals::SceneVisuals};
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_render_proto::{Cell, TerrainPacket};
    let c = engine_schema::compile_ini("rules", "[Entity:Tree]\n[Entity:Part]\n[Entity:Wreck]\n")
        .unwrap();
    let text = "[VisualEffects:Tree]\nDebris.Trigger=EntityDestroyed\nDebris.Visual=Part\nDebris.Count=1\nDebris.Motion=Spin\nDebris.Tumble=yes\nDebris.SettleTicks=40\nDebris.SettleVisual=Wreck\n[FragmentMotion:Spin]\nSpread=Radial\nHorizontal=16\nVertical=19.84,35.84\nGravity=7.68\nTicks=45\n[Visual:Part]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\n[Visual:Wreck]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\n";
    let config = VisualConfig::compile("v", text, &c.rules, &c.symbols).unwrap();
    let cells: Vec<_> = (-8..=8)
        .flat_map(|x| {
            (-8..=8).map(move |y| Cell {
                x,
                y,
                height: 0,
                blocked: false,
            })
        })
        .collect();
    let bounds = StaticMap::from_cells(
        cells
            .iter()
            .map(|c| {
                (
                    CellCoord { x: c.x, y: c.y },
                    TerrainCell {
                        ramp: 0,
                        land_type: 0,
                        height: 0,
                        blocked: false,
                        edges: 15,
                    },
                )
            })
            .collect(),
    )
    .unwrap()
    .bounds();
    let terrain = TerrainIndex::new(&TerrainPacket { cells });
    let mut visuals = SceneVisuals::load(config, &PoseSource, bounds).unwrap();
    let pose = Pose {
        position: Point {
            x: 1 << 31,
            y: 1 << 31,
            z: 0,
        },
        layer: Layer::Ground,
        surface_id: 0,
    };
    let cue = Cue {
        frame: 1,
        sequence: 0,
        kind: CueKind::EntityDestroyed {
            contact_source: None,
            ability: None,
            entity: Handle(11),
            template: c.symbols.template("Tree").unwrap().0,
            pose: Some(pose),
            warhead: None,
        },
    };
    let packet = |frame| RenderFramePacket {
        frame,
        ..Default::default()
    };
    visuals
        .update_with_terrain(&packet(1), &[cue], &[], Some(&terrain), None)
        .unwrap();
    assert_eq!(visuals.sprites.instances.len(), 1);
    let start = visuals.sprites.instances[0].frame.clone();
    visuals
        .update_with_terrain(&packet(4), &[], &[], Some(&terrain), None)
        .unwrap();
    assert!(!Arc::ptr_eq(&start, &visuals.sprites.instances[0].frame));
    assert!(visuals.sprites.instances[0].position[2] > 0.);
    visuals
        .update_with_terrain(&packet(20), &[], &[], Some(&terrain), None)
        .unwrap();
    let landed = visuals.sprites.instances[0].clone();
    assert_eq!(landed.position[2], 0.);
    visuals
        .update_with_terrain(&packet(21), &[], &[], Some(&terrain), None)
        .unwrap();
    assert_eq!(visuals.sprites.instances[0].position, landed.position);
    assert!(Arc::ptr_eq(
        &visuals.sprites.instances[0].frame,
        &landed.frame
    ));
    // A staged visual reload can remove the old optional/referenced definition.
    // The retained piece then keeps its settled pose using its flight material.
    let reloaded = VisualConfig::compile(
        "reload",
        "[Visual:Part]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\n",
        &c.rules,
        &c.symbols,
    )
    .unwrap();
    let mut reload = SceneVisuals::load(reloaded, &PoseSource, bounds).unwrap();
    reload.copy_transients(&visuals);
    reload
        .update_with_terrain(&packet(21), &[], &[], Some(&terrain), None)
        .unwrap();
    assert_eq!(reload.sprites.instances[0].position, landed.position);
    assert_eq!(
        reload.sprites.instances[0].frame.rgba(),
        landed.frame.rgba()
    );
    visuals
        .update_with_terrain(&packet(80), &[], &[], Some(&terrain), None)
        .unwrap();
    assert!(visuals.sprites.instances.is_empty());
}

fn voxel_bytes() -> Vec<u8> {
    let mut bytes = b"Voxel Animation\0".to_vec();
    for value in [0_u32, 1, 1, 28] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    let mut name = [0_u8; 16];
    name[..4].copy_from_slice(b"body");
    bytes.extend_from_slice(&name);
    bytes.extend_from_slice(&[0; 12]);
    for value in [0_i32, 7, 0, 0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&[0, 2, 10, 0, 0, 0, 2, 1, 1, 50, 0, 1]);
    for value in [0_u32, 8, 16] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&1.0_f32.to_le_bytes());
    for value in [
        1.0_f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0,
    ] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    for value in [-4.0_f32, -4.0, 0.0, 4.0, 4.0, 8.0] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&[2, 1, 2, 4]);
    bytes
}

fn voxel_hva() -> Vec<u8> {
    let mut bytes = vec![0_u8; 16];
    bytes.extend_from_slice(&1_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u32.to_le_bytes());
    let mut name = [0_u8; 16];
    name[..4].copy_from_slice(b"body");
    bytes.extend_from_slice(&name);
    for value in [
        1.0_f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0,
    ] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

#[test]
fn flight_tilt_uses_strict_speed_heading_wrap_and_contiguous_observations() {
    let c = engine_schema::compile_ini("rules", "[Entity:Plane]\n").unwrap();
    let id = c.symbols.template("Plane").unwrap().0;
    let compile = |options: &str| {
        VisualConfig::compile(
            "visual",
            &format!(
                "[Visual:Plane]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nVoxelSlerp=yes\n{options}"
            ),
            &c.rules,
            &c.symbols,
        )
    };
    for bad in [
        "FlightRoll=95",
        "FlightPitch=1\nFlightTiltSpeed=NaN",
        "FlightPitch=4\nVoxelVelocity=yes",
    ] {
        assert!(compile(bad).is_err());
    }
    let config = compile("FlightTiltSpeed=8\nFlightPitch=10\nFlightRoll=30").unwrap();
    let mut tracker = VoxelTracker::default();
    let mut unit = actor(1, id, 0, 0, 0, 0);
    let mut step = |frame: u64, x: i64, facing: u16, layer: Layer| {
        unit.x = x;
        unit.facing = facing;
        unit.layer = layer;
        tracker.observe(
            &config,
            &RenderFramePacket {
                frame,
                entities: vec![unit],
                ..Default::default()
            },
            &[],
        );
        let (_, pitch, roll) = tracker.orientation(unit.handle, 1.).unwrap();
        (pitch, roll)
    };
    let d = 1_i64 << 29;
    assert_eq!(step(1, 0, 64000, Layer::Air), (0, 0));
    assert_eq!(step(2, d, 65000, Layer::Air), (0, 0));
    let (pitch, roll) = step(3, 3 * d, 100, Layer::Air);
    assert!(pitch > 0 && roll > 0);
    assert_eq!(step(4, 5 * d, 65000, Layer::Air), (pitch, -roll));
    assert_eq!(step(5, 7 * d, 0, Layer::Ground), (0, 0));
    assert_eq!(step(7, 9 * d, 1000, Layer::Air), (0, 0));
}
