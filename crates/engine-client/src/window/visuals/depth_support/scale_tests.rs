// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Explicit cold-cache CPU measurement for densely occupied slope support.
use super::*;
use crate::{sprite::SpriteFrame, visuals::VisualConfig};
use engine_render_proto::{
    Cell, TerrainPacket,
    terrain_art::{TerrainArt, TileImage},
};
use std::time::Instant;

#[test]
#[ignore = "measures 20,000 cold slope-support calculations"]
fn gpu_twenty_thousand_cold_slope_support_cpu() {
    const COUNT: usize = 20_000;
    let tile = |ramp| TileImage {
        indices: None,
        ramp: Some(crate::app::retail::tile_ramp(ramp)),
        width: 60,
        height: 30,
        offset_x: 0,
        offset_y: 0,
        rgba: vec![255; 60 * 30 * 4],
        depth: vec![15; 60 * 30],
    };
    let mut terrain = TerrainPacket::default();
    let mut art = TerrainArt {
        palette: None,
        tiles: vec![tile(0), tile(2)],
        cells: Vec::new(),
    };
    for y in -1..=3 {
        for x in -2..=202 {
            terrain.cells.push(Cell {
                x,
                y,
                height: i16::from(y >= 2),
                blocked: false,
            });
            art.cells.push(u32::from(y == 1));
        }
    }
    let index = TerrainIndex::with_art(&terrain, &art).unwrap();
    let compiled = engine_schema::compile_ini(
        "rules.ini",
        "[Locomotor:Move]\nMode=Ground\nSpeedPerTick=0.015625\n[Entity:Unit]\nLocomotor=Move\n",
    )
    .unwrap();
    let config = VisualConfig::compile(
        "visuals.ini",
        "[Visual:Unit]\nKind=SHP\nImage=x\nPalette=y\n",
        &compiled.rules,
        &compiled.symbols,
    )
    .unwrap();
    let template = compiled.symbols.template("Unit").unwrap().0;
    let width = 40_usize;
    let depth = (0..width * width)
        .map(|p| crate::sprite::depth::vertical((p / width) as f32 - 20.0, 19.0))
        .collect();
    let image = Arc::new(
        SpriteFrame::new(40, 40, -20, -20, vec![255; width * width * 4], depth)
            .with_world_depth(true, false),
    );
    let unit = 1_i64 << 32;
    for spread in [false, true] {
        let mut packet = RenderFramePacket::default();
        let mut scene = SpriteScene::default();
        for id in 0..COUNT {
            let cell = if spread { id % 200 } else { 1 };
            let step = if spread { id / 200 } else { id };
            let steps = if spread { COUNT / 200 } else { COUNT };
            let x = cell as i64 * unit + ((step as i64 * unit) / steps as i64);
            let entity = crate::window::visuals::runtime_tests::entity(
                id as u64 + 1,
                template,
                x,
                unit + unit / 2,
            );
            packet.entities.push(entity);
            scene.instances.push(SpriteInstance {
                entity: entity.handle,
                frame: Arc::clone(&image),
                position: [(x as f64 / unit as f64) as f32, 1.5, 0.2],
                opacity: 1.0,
                tint: [1.0; 3],
                lighting: [1.0; 4],
                primary: true,
                pickable: true,
                pick_through: false,
                band: Default::default(),
                depth_offset: 1.0,
                color_mask: [0; 3],
                ignore_fog: false,
            });
        }
        let mut cache = Cache::default();
        let start = Instant::now();
        apply(&mut cache, &mut scene, &packet, &config, &index, None);
        let elapsed = start.elapsed();
        assert_eq!(scene.instances.len(), COUNT);
        assert!(
            scene
                .instances
                .iter()
                .all(|item| item.depth_offset.is_finite())
        );
        println!(
            "cold_slope_support spread_cells={} entities={COUNT} frame=40x40 hits={} misses={} interval_queries={} elapsed_ms={:.3}",
            if spread { 200 } else { 1 },
            cache.hits,
            cache.misses,
            cache.interval_queries,
            elapsed.as_secs_f64() * 1000.0
        );
    }
}
