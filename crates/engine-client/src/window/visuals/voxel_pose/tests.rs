// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_assets::{ArchiveSource, AssetError, SharedBytes};
use engine_render_proto::{
    Layer,
    fx::{Point, Pose},
};
use std::sync::Arc;

struct PoseSource;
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

fn actor(handle: u64, template: u32, x: i64, y: i64, z: i64, house: u32) -> Entity {
    Entity {
        handle: Handle(handle),
        x,
        y,
        z,
        layer: Layer::Air,
        surface_id: 0,
        facing: 0,
        house,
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
                firer: None,
            },
        )
        .unwrap();
    assert!(Arc::ptr_eq(&both.instances[1].frame, &expected.frame));
}

#[test]
#[ignore = "requires a working hardware or software GPU adapter"]
fn projectile_velocity_pose_changes_drawn_pixels_offscreen() {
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
