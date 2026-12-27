// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::visuals::VisualConfig;
use crate::{
    Camera,
    geometry::{self, CacheStats, FogRender, StaticGeometry},
    gpu::TestRenderer,
    sprite::SpriteScene,
};
use engine_render_proto::{
    TerrainPacket,
    fog::{FogMode, FogView},
};

fn preset(keys: &str) -> Result<BeamStyle, crate::ini::IniError> {
    let rules = engine_schema::compile_ini("rules.ini", "[Entity:Unit]\n").unwrap();
    let ini = format!("[BeamVisual:Ray]\n{keys}\n");
    let config = VisualConfig::compile("visuals.ini", &ini, &rules.rules, &rules.symbols)?;
    Ok(config.beam_styles["ray"])
}

const RAY: &str = "Kind=Refraction\nWidth=20\nCycles=2\nAmplitude=6\nTicks=15";
#[test]
fn wave_polygons_obey_ini_boundaries_and_budget() {
    for keys in [
        "Kind=Refraction\nWidth=129",
        "Kind=Refraction\nAmplitude=0",
        "Kind=Refraction\nCycles=33",
        "Kind=Refraction\nSegments=1",
        "Kind=Laser\nTint=100",
        "Kind=Laser\nHouseColor=yes\nInnerColor=00FF00",
        "Kind=Electric\nSupportedWidth=6",
        "Kind=Laser\nTargetMuzzle=Missing",
        "Kind=Laser\nTargetHeight=50\nTargetMuzzle=Missing",
    ] {
        assert!(preset(keys).is_err(), "{keys}");
    }
    let waves = preset(&format!("{RAY}\nTapered=yes\nTint=30\nColor=C8E0FF")).unwrap();
    let sprites = SpriteScene::default();
    let mut g = Geometry::empty(&sprites);
    for _ in 0..130 {
        draw(&mut g, [0.; 3], [8., 0., 0.], waves, 0, 0, 1.);
    }
    assert_eq!(g.waves.len(), geometry::wave::MAX_VERTICES);
    assert_eq!(g.dropped_waves, 2);
    assert_eq!(g.world_effect_vertices, g.waves.len());
    assert_eq!(g.waves[0].pos[3], 0.);
}

#[test]
#[ignore = "requires a GPU adapter"]
fn gpu_refraction_samples_visible_world_only_and_respects_depth() {
    use crate::sprite::{SpriteFrame, SpriteInstance};
    use std::sync::Arc;
    let style = preset(RAY).unwrap();
    let gpu = TestRenderer::new();
    let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
    let camera = Camera {
        center: [0., 60.],
        size: [160., 80.],
        zoom: 1.,
    };
    // Striped backdrop. A raised wall occupies the left third.
    let rgba: Vec<_> = (0..160 * 80)
        .flat_map(|i| [9, ((i / 160) * 3) as u8, 175, 255])
        .collect();
    let depth = (0..160 * 80)
        .map(|i| if i % 160 < 60 { 15. } else { -15. })
        .collect();
    let sprites = SpriteScene {
        instances: vec![SpriteInstance {
            entity: engine_render_proto::Handle(7),
            position: [2., 2., 0.],
            opacity: 1.,
            tint: [1.; 3],
            lighting: [1.; 4],
            primary: true,
            pickable: true,
            pick_through: false,
            band: Default::default(),
            depth_offset: 0.,
            color_mask: [0; 3],
            ignore_fog: false,
            frame: Arc::new(SpriteFrame::new(160, 80, -80, -40, rgba, depth)),
        }],
    };
    let render = |sample: Option<u64>, fog: bool| {
        let mut g = Geometry::empty(&sprites);
        if fog {
            g.set_fog(Some(FogRender::new(
                FogView {
                    observer: 0,
                    allied_houses: 1,
                    mode: FogMode::ShroudAndFog,
                    min: [0, 0],
                    width: 4,
                    height: 4,
                    cells: vec![1; 16].into(),
                },
                [0; 3],
                0.5,
            )));
        }
        if let Some(age) = sample {
            draw(&mut g, [1., 3., 0.], [3., 1., 0.], style, 1, age, 1.)
        }
        g.set_world_clip([0., 0., 128., 80.]);
        gpu.render(&camera, &terrain, &g)
    };
    let base = render(None, false);
    let now = render(Some(0), false);
    let later = render(Some(3), false);
    assert_eq!(
        render(None, true),
        render(Some(0), true),
        "cannot move remembered pixels"
    );
    let mut changed = 0;
    for (i, (a, b)) in base
        .as_chunks::<4>()
        .0
        .iter()
        .zip(now.as_chunks::<4>().0.iter())
        .enumerate()
    {
        if a != b {
            assert!(
                (60..128).contains(&(i % 160)) && (30..50).contains(&(i / 160)),
                "unexpected refraction {i} {a:?} {b:?}"
            );
            assert_eq!([a[0], a[2], a[3]], [b[0], b[2], b[3]]);
            assert!(a[1].abs_diff(b[1]) <= 18);
            changed += 1;
        }
    }
    assert!(changed > 400, "wave displaced only {changed} pixels");
    assert_ne!(
        now.get(4 * (40 * 160 + 80) + 1),
        later.get(4 * (40 * 160 + 80) + 1)
    );
}
