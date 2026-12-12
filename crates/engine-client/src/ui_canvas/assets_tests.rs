// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::cell::Cell;

struct Source {
    reads: Cell<usize>,
}
impl CanvasAssetSource for Source {
    fn read(
        &self,
        archives: Option<&str>,
        name: &str,
        _: usize,
    ) -> Result<Option<SharedBytes>, AssetError> {
        self.reads.set(self.reads.get() + 1);
        if archives != Some("first.mix,second.mix") {
            return Ok(None);
        }
        let bytes = match name {
            "test.pal" => vec![63; 768],
            "test.shp" => {
                let mut bytes = Vec::new();
                for v in [0u16, 3, 3, 1, 0, 0, 3, 3] {
                    bytes.extend_from_slice(&v.to_le_bytes());
                }
                bytes.extend_from_slice(&[0; 12]);
                bytes.extend_from_slice(&32u32.to_le_bytes());
                bytes.extend_from_slice(&[1, 1, 1, 1, 0, 1, 1, 1, 1]);
                bytes
            }
            _ => return Ok(None),
        };
        Ok(Some(SharedBytes::from(Arc::<[u8]>::from(bytes))))
    }
}

fn spec(mode: ImageMode) -> ImageSpec {
    ImageSpec {
        archive: Some("first.mix,second.mix".into()),
        image: Some("test.shp".into()),
        palette: Some("test.pal".into()),
        frame: 0,
        mode,
        insets: [1; 4],
        fallback_color: Some([7, 8, 9, 255]),
        tint: None,
    }
}

#[test]
fn authored_multiple_tiled_nodes_share_one_frame_budget() {
    use crate::ui_canvas::{CanvasConfig, Widget, budget::HudBudget, layout::CanvasLayout};
    let mut ini = String::from(
        "[UiLayouts]\nDefault=Test\n[UiLayout:Test]\nWidth=800\nHeight=600\nRoots=Root\n[UiContainer:Root]\nW=Fill\nH=Fill\nChildren=A,B,C\n[UiImage:Art]\nArchive=first.mix,second.mix\nImage=test.shp\nPalette=test.pal\nMode=TileY\n",
    );
    for name in ["A", "B", "C"] {
        ini.push_str(&format!(
            "[UiWidget:{name}]\nType=Image\nImageRef=Art\nW=20\nH=600\n"
        ));
    }
    let symbols = engine_schema::compile_ini("rules.ini", "[Entity:Unit]\n")
        .unwrap()
        .symbols;
    let config = CanvasConfig::compile("bounded.ini", &ini, &symbols).unwrap();
    let layout = CanvasLayout::resolve(&config, [800, 600], 0).unwrap();
    let mut assets = CanvasAssets::preload(
        &config,
        &Source {
            reads: Cell::new(0),
        },
    );
    let mut budget = HudBudget::new(450);
    let mut emitted = 0;
    for placed in &layout.nodes {
        let node = config.node(placed.id).unwrap();
        if let Widget::Image(image) = &node.widget {
            budget.enter(node.id);
            emitted += assets
                .draw_budgeted(
                    image,
                    None,
                    placed.rect,
                    placed.clip,
                    layout.scale,
                    &mut budget,
                )
                .len();
        }
    }
    assert_eq!(emitted, 450);
    let node = config
        .node(budget.exceeded().expect("aggregate budget diagnosed"))
        .unwrap();
    assert_eq!(node.name, "C");
    assert_eq!(config.source, "bounded.ini");
    assert_eq!(config.location(node.id).unwrap().section, "UiWidget:C");
}

#[test]
fn source_frames_are_cached_and_missing_state_falls_back_to_normal() {
    let source = Source {
        reads: Cell::new(0),
    };
    let mut cache = CanvasAssets::default();
    cache.preload_image(&source, &spec(ImageMode::Image));
    assert_eq!(cache.frame_count(&spec(ImageMode::Image)), 1);
    let area = [0.0, 0.0, 12.0, 12.0];
    let one = cache.draw(&spec(ImageMode::Image), Some(99), area, area, 1.0);
    let two = cache.draw(&spec(ImageMode::Image), None, area, area, 1.0);
    let (SidebarDraw::Texture { image: a, .. }, SidebarDraw::Texture { image: b, .. }) =
        (&one[0], &two[0])
    else {
        panic!("expected texture")
    };
    assert!(Arc::ptr_eq(a, b));
    assert_eq!(a.rgba()[4 * 4 + 3], 0);
    assert_eq!(source.reads.get(), 2);
}

#[test]
fn image_contain_preserves_aspect_and_centers_in_a_wide_rect() {
    let source = Source {
        reads: Cell::new(0),
    };
    let mut cache = CanvasAssets::default();
    cache.preload_image(&source, &spec(ImageMode::Image));
    let area = [0.0, 0.0, 12.0, 6.0];
    let draws = cache.draw(&spec(ImageMode::Image), None, area, area, 1.0);
    assert!(
        matches!(&draws[..], [SidebarDraw::Texture { rect, .. }] if *rect == [3.0, 0.0, 9.0, 6.0])
    );
    let exact = [5.0, 6.0, 8.0, 9.0];
    let draws = cache.draw(&spec(ImageMode::Image), None, exact, exact, 1.0);
    assert!(matches!(&draws[..], [SidebarDraw::Texture { rect, .. }] if *rect == exact));
}

#[test]
fn vertical_tiles_clip_last_row_without_resizing_it() {
    let source = Source {
        reads: Cell::new(0),
    };
    let mut cache = CanvasAssets::default();
    cache.preload_image(&source, &spec(ImageMode::TileY));
    let area = [0.0, 0.0, 6.0, 8.0];
    let draws = cache.draw(&spec(ImageMode::TileY), None, area, area, 1.0);
    assert_eq!(draws.len(), 3);
    assert!(
        matches!(&draws[2], SidebarDraw::Texture { rect, clip, .. } if *rect == [1.5, 6.0, 4.5, 9.0] && *clip == area)
    );
}

#[test]
fn horizontal_tiles_keep_native_scale_and_clip_last_piece() {
    let source = Source {
        reads: Cell::new(0),
    };
    let mut cache = CanvasAssets::default();
    let spec = spec(ImageMode::TileX);
    cache.preload_image(&source, &spec);
    let area = [0.0, 0.0, 8.0, 6.0];
    let draws = cache.draw(&spec, None, area, area, 1.0);
    assert_eq!(draws.len(), 3);
    assert!(matches!(&draws[2], SidebarDraw::Texture { rect, clip, .. }
        if *rect == [6.0, 1.5, 9.0, 4.5] && *clip == area));
}

#[test]
fn split_stretch_keeps_left_pixels_and_stretches_only_the_right_half() {
    let source = Source {
        reads: Cell::new(0),
    };
    let mut cache = CanvasAssets::default();
    let mut spec = spec(ImageMode::SplitStretchX);
    spec.insets = [1, 0, 1, 0];
    cache.preload_image(&source, &spec);
    let wide = [0.0, 0.0, 6.0, 3.0];
    let draws = cache.draw(&spec, None, wide, wide, 1.0);
    assert!(
        matches!(&draws[..], [SidebarDraw::Texture { rect: a, clip, .. }, SidebarDraw::Texture { rect: b, .. }] if *a == [0.0, 0.0, 1.0, 3.0] && *b == [1.0, 0.0, 5.0, 3.0] && *clip == [0.0, 0.0, 5.0, 3.0])
    );
    let small = [0.0, 0.0, 4.0, 3.0];
    let draws = cache.draw(&spec, None, small, small, 1.0);
    assert!(
        matches!(&draws[..], [SidebarDraw::Texture { rect, clip, .. }] if *rect == [0.0, 0.0, 3.0, 3.0] && *clip == [0.0, 0.0, 3.0, 3.0])
    );
}

#[test]
fn inset_tiling_clips_its_last_piece_before_the_end_cap() {
    let source = Source {
        reads: Cell::new(0),
    };
    let mut cache = CanvasAssets::default();
    let mut spec = spec(ImageMode::TileXInset);
    spec.insets = [0, 0, 1, 0];
    cache.preload_image(&source, &spec);
    let area = [0.0, 0.0, 8.0, 3.0];
    let draws = cache.draw(&spec, None, area, area, 1.0);
    assert_eq!(draws.len(), 3);
    assert!(
        matches!(&draws[2], SidebarDraw::Texture { rect, clip, .. } if *rect == [6.0, 0.0, 9.0, 3.0] && *clip == [0.0, 0.0, 7.0, 3.0])
    );
}

#[test]
fn tint_preserves_transparency_and_caches_a_distinct_mask() {
    let source = Source {
        reads: Cell::new(0),
    };
    let mut cache = CanvasAssets::default();
    let normal = spec(ImageMode::Image);
    let mut mask = normal.clone();
    mask.tint = Some([0, 0, 0, 144]);
    cache.preload_image(&source, &normal);
    cache.preload_image(&source, &mask);
    let rect = [0.0, 0.0, 3.0, 3.0];
    let original = cache.draw(&normal, None, rect, rect, 1.0);
    let shaded = cache.draw(&mask, None, rect, rect, 1.0);
    let (SidebarDraw::Texture { image: a, .. }, SidebarDraw::Texture { image: b, .. }) =
        (&original[0], &shaded[0])
    else {
        panic!("expected textures")
    };
    assert!(!Arc::ptr_eq(a, b));
    assert_eq!(&b.rgba()[..4], &[0, 0, 0, 144]);
    assert_eq!(b.rgba()[4 * 4 + 3], 0);
    assert_eq!(a.rgba()[3], 255);
}

#[cfg(feature = "window")]
#[test]
#[ignore = "requires a graphics adapter"]
fn gpu_translucent_mask_darkens_the_icon_without_replacing_its_color() {
    use crate::{
        Camera,
        geometry::{CacheStats, Geometry, StaticGeometry},
        gpu::render_offscreen,
        sidebar_render::append_sidebar,
        sprite::SpriteScene,
    };
    use engine_render_proto::TerrainPacket;
    let source = Source {
        reads: Cell::new(0),
    };
    let mut cache = CanvasAssets::default();
    let mut mask = spec(ImageMode::Image);
    mask.tint = Some([0, 0, 0, 144]);
    cache.preload_image(&source, &mask);
    let camera = Camera {
        center: [0.0, 0.0],
        zoom: 1.0,
        size: [12.0, 12.0],
    };
    let terrain = StaticGeometry::new(&TerrainPacket::default(), &CacheStats::default());
    let scene = SpriteScene::default();
    let mut geometry = Geometry::empty(&scene);
    let rect = [0.0, 0.0, 12.0, 12.0];
    let mut draws = vec![SidebarDraw::Rect {
        rect,
        color: [1.0, 0.0, 0.0, 1.0],
    }];
    draws.extend(cache.draw(&mask, None, rect, rect, 1.0));
    append_sidebar(&mut geometry, &camera, &draws);
    let pixels = pollster::block_on(render_offscreen(&camera, &terrain, &geometry)).unwrap();
    let color = |x: usize, y: usize| &pixels[(y * 12 + x) * 4..(y * 12 + x + 1) * 4];
    assert!(color(1, 1)[0] > 0 && color(1, 1)[0] < 255);
    assert_eq!(color(1, 1)[1], 0);
    assert_eq!(color(6, 6), [255, 0, 0, 255]);
}

#[test]
fn nine_slice_keeps_corners_and_reuses_cached_subframes() {
    let source = Source {
        reads: Cell::new(0),
    };
    let mut cache = CanvasAssets::default();
    cache.preload_image(&source, &spec(ImageMode::NineSlice));
    let area = [0.0, 0.0, 7.0, 7.0];
    let first = cache.draw(&spec(ImageMode::NineSlice), None, area, area, 1.0);
    assert_eq!(first.len(), 49);
    assert!(
        matches!(&first[0], SidebarDraw::Texture { rect, .. } if *rect == [0.0, 0.0, 1.0, 1.0])
    );
    let prior = cache.bytes;
    let second = cache.draw(&spec(ImageMode::NineSlice), None, area, area, 1.0);
    assert_eq!(second.len(), first.len());
    assert_eq!(cache.bytes, prior);
    assert_eq!(source.reads.get(), 2);
}

#[test]
fn invalid_or_missing_art_is_a_clipped_color_fallback() {
    let source = Source {
        reads: Cell::new(0),
    };
    let mut cache = CanvasAssets::default();
    let mut missing = spec(ImageMode::Image);
    missing.image = None;
    let draws = cache.draw(
        &missing,
        None,
        [0.0, 0.0, 10.0, 10.0],
        [2.0, 3.0, 5.0, 6.0],
        1.0,
    );
    assert!(
        matches!(&draws[..], [SidebarDraw::Rect { rect, .. }] if *rect == [2.0, 3.0, 5.0, 6.0])
    );
    let mut invalid = spec(ImageMode::NineSlice);
    invalid.insets = [2; 4];
    cache.preload_image(&source, &invalid);
    let draws = cache.draw(
        &invalid,
        None,
        [0.0, 0.0, 10.0, 10.0],
        [0.0, 0.0, 10.0, 10.0],
        1.0,
    );
    assert!(matches!(&draws[..], [SidebarDraw::Rect { .. }]));
}
