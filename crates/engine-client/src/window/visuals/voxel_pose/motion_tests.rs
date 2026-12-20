// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::tests::{PoseSource, actor};
use super::*;
use crate::window::visuals::SceneVisuals;
use engine_render_proto::{
    Layer,
    fx::{Point, Pose},
};
use std::sync::Arc;

#[test]
fn moving_visual_reacts_to_acceleration_and_braking_only_when_enabled() {
    let rules = engine_schema::compile_ini("rules", "[Entity:Tank]\n").unwrap();
    let base = "[Visual:Tank]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\n";
    for enabled in [false, true] {
        let ini = if enabled {
            format!("{base}HullRockScale=1\nHullRockDamping=0\n")
        } else {
            base.to_owned()
        };
        let config = VisualConfig::compile("v", &ini, &rules.rules, &rules.symbols).unwrap();
        let mut visuals = SceneVisuals::load(config, &PoseSource, None).unwrap();
        let mut tank = actor(1, rules.symbols.template("Tank").unwrap().0, 0, 0, 0, 0);
        tank.layer = Layer::Ground;
        let packet = |frame, entity| RenderFramePacket {
            frame,
            entities: vec![entity],
            ..Default::default()
        };
        visuals.update(&packet(1, tank), &[], &[]).unwrap();
        let flat = Arc::clone(&visuals.sprites.instances[0].frame);
        tank.x += 1_i64 << 28;
        visuals.update(&packet(2, tank), &[], &[]).unwrap();
        let accelerated = Arc::clone(&visuals.sprites.instances[0].frame);
        assert_eq!(*flat != *accelerated, enabled);
        tank.x += 1_i64 << 28;
        visuals.update(&packet(3, tank), &[], &[]).unwrap();
        assert!(Arc::ptr_eq(&flat, &visuals.sprites.instances[0].frame));
        visuals.update(&packet(4, tank), &[], &[]).unwrap();
        let braked = &visuals.sprites.instances[0].frame;
        assert_eq!(**braked != *flat, enabled);
        if enabled {
            assert_ne!(accelerated, *braked);
        }
    }
}

#[test]
fn live_direction_and_shot_cannot_override_a_simulation_axis() {
    use engine_render_proto::{AimIntent, AimTarget};
    let rules = engine_schema::compile_ini("rules", "[Entity:Tank]\n").unwrap();
    let ini = "[Visual:Tank]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\n[Layer:Tank:Turret]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nFacing=Turret\n";
    let config = VisualConfig::compile("v", ini, &rules.rules, &rules.symbols).unwrap();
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
    let mut frame = RenderFramePacket {
        frame: 1,
        entities: vec![tank],
        ..Default::default()
    };
    visuals.update(&frame, &[], &[]).unwrap();
    frame.frame = 2;
    frame.entities[0].turret_facing = Some(16384);
    frame.aim_intents = vec![AimIntent {
        source: tank.handle,
        target: AimTarget::Cell { x: 2, y: 0 },
    }]
    .into();
    visuals.update(&frame, &[], &[]).unwrap();
    let turret = |visuals: &SceneVisuals| {
        visuals
            .body_samples
            .iter()
            .find(|sample| sample.turret && !sample.shadow)
            .unwrap()
            .entity
            .turret_facing
    };
    assert_eq!(turret(&visuals), Some(16384));
    frame.aim_intents = Default::default();
    frame.frame = 3;
    visuals.update(&frame, &[], &[]).unwrap();
    frame.frame = 4;
    frame.entities[0].turret_facing = Some(12288);
    visuals.update(&frame, &[], &[]).unwrap();
    assert_eq!(turret(&visuals), Some(12288));
    frame.frame = 5;
    frame.entities[0].turret_facing = Some(32768);
    frame.aim_intents = vec![AimIntent {
        source: tank.handle,
        target: AimTarget::Cell { x: -2, y: 0 },
    }]
    .into();
    visuals.update(&frame, &[], &[]).unwrap();
    assert_eq!(turret(&visuals), Some(32768));
}

#[test]
fn vehicle_recoil_and_stateless_unmounted_aim_use_the_committed_event() {
    let rules = engine_schema::compile_ini("rules", "[Entity:Tank]\n").unwrap();
    let ini = "[Visual:Tank]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nHullRecoil=1024\nHullRockDamping=0\n[Layer:Tank:Turret]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nFacing=Turret\n";
    let config = VisualConfig::compile("v", ini, &rules.rules, &rules.symbols).unwrap();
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
    let frame = |frame| RenderFramePacket {
        frame,
        entities: vec![tank],
        ..Default::default()
    };
    visuals.update(&frame(1), &[], &[]).unwrap();
    let baseline = Arc::clone(&visuals.sprites.instances[0].frame);
    let location = Pose {
        position: Point {
            x: tank.x,
            y: tank.y,
            z: 0,
        },
        layer: Layer::Ground,
        surface_id: 0,
    };
    let fire = |frame, x, y| Cue {
        frame,
        sequence: 0,
        kind: CueKind::WeaponFired {
            port: None,
            source: tank.handle,
            source_template: tank.template_id,
            ability: 0,
            source_pose: location,
            facing: tank.facing,
            target: None,
            aim: Pose {
                position: Point { x, y, z: 0 },
                ..location
            },
        },
    };
    visuals
        .update(&frame(2), &[fire(2, tank.x, tank.y + (2_i64 << 32))], &[])
        .unwrap();
    assert_ne!(
        &*baseline, &*visuals.sprites.instances[0].frame,
        "fire must change the rendered hull"
    );
    let turret = |visuals: &SceneVisuals| {
        visuals
            .body_samples
            .iter()
            .find(|sample| sample.turret && !sample.shadow)
            .unwrap()
            .entity
            .turret_facing
    };
    assert_eq!(turret(&visuals), Some(16384));
    visuals.update(&frame(3), &[], &[]).unwrap();
    assert!(
        Arc::ptr_eq(&baseline, &visuals.sprites.instances[0].frame),
        "zero damping settles on the next idle frame"
    );
    assert_eq!(turret(&visuals), Some(tank.facing));
    visuals.update(&frame(4), &[], &[]).unwrap();
    assert!(!visuals.body_samples.iter().any(|sample| sample.turret));
    visuals
        .update(&frame(5), &[fire(5, tank.x - (2_i64 << 32), tank.y)], &[])
        .unwrap();
    assert_eq!(
        turret(&visuals),
        Some(32768),
        "an attachment without an axis follows the committed bearing"
    );
    let mut colocated = fire(6, tank.x, tank.y);
    if let CueKind::WeaponFired { ref mut facing, .. } = colocated.kind {
        *facing = 8192;
    }
    visuals.update(&frame(6), &[colocated], &[]).unwrap();
    assert_eq!(
        turret(&visuals),
        Some(8192),
        "a zero-length aim uses the committed shot facing"
    );
    assert_eq!(
        frame(5).entities[0],
        tank,
        "render-only state never mutates the input snapshot"
    );
}

#[test]
fn enabled_vehicle_presentation_leaves_simulation_hash_unchanged() {
    use crate::{session::SessionHost, terrain::TerrainIndex};
    use engine_map::{CellCoord, StaticMap, TerrainCell};
    use engine_math::SimFixed;
    use engine_sim::{Command, HouseId, HouseSetup, Position};
    let rules = engine_schema::compile_ini("rules", "[Entity:Tank]\n").unwrap();
    let template = rules.symbols.template("Tank").unwrap();
    let config = VisualConfig::compile("v", "[Visual:Tank]\nKind=VXL\nImage=body.vxl\nHVA=body.hva\nPalette=unit.pal\nHullRockScale=1\nHullRecoil=1024\nHullRockDamping=0.5\n", &rules.rules, &rules.symbols).unwrap();
    let map = StaticMap::from_cells(vec![(
        CellCoord { x: 0, y: 0 },
        TerrainCell {
            ramp: 0,
            height: 0,
            blocked: false,
            edges: 15,
            land_type: 0,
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
        vec![Command::Spawn {
            template,
            house: HouseId(0),
            position: Position {
                x: SimFixed::from_bits(1 << 31),
                y: SimFixed::from_bits(1 << 31),
            },
        }],
    )
    .unwrap();
    let mut visuals = SceneVisuals::load(config, &PoseSource, None).unwrap();
    let index = TerrainIndex::new(host.terrain());
    let initial_hash = host.sim().state_hash();
    let mut frame = host.snapshot();
    visuals
        .update_with_terrain(&frame, &[], &[], Some(&index), Some(&host))
        .unwrap();
    let mut entities = frame.entities.to_vec();
    entities[0].x += 1_i64 << 28;
    frame.frame += 1;
    frame.entities = entities;
    visuals
        .update_with_terrain(&frame, &[], &[], Some(&index), Some(&host))
        .unwrap();
    assert_eq!(host.sim().state_hash(), initial_hash);
}
