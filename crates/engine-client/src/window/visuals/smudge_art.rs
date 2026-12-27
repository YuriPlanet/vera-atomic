// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Project a bounded composite decal onto its configured terrain footprint.
use crate::{project_cell, sprite::SpriteFrame, terrain::TerrainIndex};
use std::{
    collections::BTreeMap,
    hash::{Hash, Hasher},
    sync::{Arc, Weak},
};

/// Weak entries let equal surface projections share one GPU material without
/// retaining pixels after their last cell expires.
#[derive(Default)]
pub(super) struct Materials(BTreeMap<u64, Vec<Weak<SpriteFrame>>>);

impl Materials {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn retain_live(&mut self) {
        self.0.retain(|_, values| {
            values.retain(|value| value.strong_count() != 0);
            !values.is_empty()
        });
    }

    pub fn intern(&mut self, frame: Arc<SpriteFrame>) -> Arc<SpriteFrame> {
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        frame.width.hash(&mut hash);
        frame.height.hash(&mut hash);
        frame.offset_x.hash(&mut hash);
        frame.offset_y.hash(&mut hash);
        frame.rgba().hash(&mut hash);
        for value in frame.depth() {
            value.to_bits().hash(&mut hash);
        }
        let entries = self.0.entry(hash.finish()).or_default();
        if let Some(existing) = entries
            .iter()
            .filter_map(Weak::upgrade)
            .find(|other| **other == *frame)
        {
            return existing;
        }
        entries.push(Arc::downgrade(&frame));
        frame
    }
}

pub(super) fn position(terrain: &TerrainIndex, x: i32, y: i32) -> [f32; 3] {
    let z = (engine_math::terrain_level_z(terrain.height(x, y)).to_bits() as f64 / 4_294_967_296.0)
        as f32;
    [x as f32 + 0.5, y as f32 + 0.5, z]
}

pub(super) fn on_surface(
    source: &SpriteFrame,
    terrain: &TerrainIndex,
    (x, y): (i32, i32),
    (width, height): (u8, u8),
) -> Arc<SpriteFrame> {
    let center = project_cell(x, y, terrain.height(x, y));
    let position = position(terrain, x, y);
    let base = terrain.depth_mode().at(position);
    let mut rgba = source.rgba().to_vec();
    let mut depth = vec![0.0; source.depth().len()];
    for (index, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if pixel[3] == 0 {
            continue;
        }
        let point = [
            center[0] + source.offset_x as f32 + (index % source.width as usize) as f32 + 0.5,
            center[1] + source.offset_y as f32 + (index / source.width as usize) as f32 + 0.5,
        ];
        let mut top: Option<f32> = None;
        for dy in 0..i32::from(height) {
            for dx in 0..i32::from(width) {
                let Some(cx) = x.checked_add(dx) else {
                    continue;
                };
                let Some(cy) = y.checked_add(dy) else {
                    continue;
                };
                if let Some(value) = terrain.depth_on_cell(cx, cy, point) {
                    top = Some(top.map_or(value, |old| old.max(value)));
                }
            }
        }
        if let Some(value) = top {
            depth[index] = value - base + 0.05;
        } else {
            pixel[3] = 0;
        }
    }
    Arc::new(
        SpriteFrame::new(
            source.width,
            source.height,
            source.offset_x,
            source.offset_y,
            rgba,
            depth,
        )
        .with_terrain_color(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Camera,
        geometry::{self, CacheStats, StaticGeometry},
        gpu::render_offscreen,
        sprite::{SpriteInstance, SpriteScene},
    };
    use engine_render_proto::{Cell, Handle, RenderFramePacket, TerrainPacket};
    use std::collections::BTreeSet;

    #[test]
    fn ini_smudge_cues_upgrade_saturate_cache_and_expire() {
        use super::super::{
            SceneVisuals,
            runtime_tests::{Practice, packet},
        };
        use crate::visuals::VisualConfig;
        use engine_assets::{ArchiveSource, AssetError, SharedBytes};
        use engine_map::{CellCoord, StaticMap, TerrainCell};
        use engine_render_proto::{
            Layer,
            fx::{Cue, CueKind, Point, Pose},
        };
        struct Stages;
        impl ArchiveSource for Stages {
            fn read(&self, name: &str, max: usize) -> Result<Option<SharedBytes>, AssetError> {
                if name != "deep.shp" {
                    return Practice.read(name, max);
                }
                let mut data = Practice.read("practice.shp", max)?.unwrap().to_vec();
                let offset = 8 + 24 * 23;
                data.copy_within(offset + 121..offset + 242, offset);
                Ok(Some(Arc::<[u8]>::from(data).into()))
            }
        }
        let compiled =
            engine_schema::compile_ini("rules.ini", "[Entity:Tank]\n[Entity:Other]\n").unwrap();
        let ini = "[Visual:Tank]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nSmudge.Trigger=EntityDestroyed\nSmudge.Ticks=5\nSmudge.Art=Crater\n[Visual:Other]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nSmudge.Trigger=EntityDestroyed\nSmudge.Ticks=5\nSmudge.Art=Crater\n[SmudgeVisual:Crater]\nImages=practice.shp,deep.shp\nPalette=practice.pal\nAnchor=5,5\n";
        let config =
            VisualConfig::compile("visuals.ini", ini, &compiled.rules, &compiled.symbols).unwrap();
        let map = StaticMap::from_cells(vec![(
            CellCoord { x: 0, y: 0 },
            TerrainCell {
                ramp: 0,
                land_type: 0,
                height: 0,
                blocked: false,
                edges: 15,
            },
        )])
        .unwrap();
        let mut scene = SceneVisuals::load(config, &Stages, map.bounds()).unwrap();
        let terrain = TerrainIndex::new(&TerrainPacket {
            cells: vec![Cell {
                x: 0,
                y: 0,
                height: 0,
                blocked: false,
            }],
        });
        let cue = |sequence, template| Cue {
            frame: 1,
            sequence,
            kind: CueKind::EntityDestroyed {
                contact_source: None,
                ability: None,
                entity: Handle(sequence as u64),
                template,
                pose: Some(Pose {
                    position: Point { x: 0, y: 0, z: 0 },
                    layer: Layer::Ground,
                    surface_id: 0,
                }),
                warhead: None,
            },
        };
        let observe = |scene: &mut SceneVisuals, frame, cues: &[Cue]| {
            scene
                .update_with_terrain(&packet(frame, &[]), cues, &[], Some(&terrain), None)
                .unwrap();
        };
        let tank = compiled.symbols.template("Tank").unwrap().0;
        let other = compiled.symbols.template("Other").unwrap().0;
        observe(&mut scene, 1, &[cue(0, tank)]);
        let first = scene.sprites.instances[0].frame.clone();
        // Adding an earlier sorted table shifts numeric indices during F5.
        let changed =
            format!("{ini}[SmudgeVisual:Added]\nImages=practice.shp\nPalette=practice.pal\n");
        let config =
            VisualConfig::compile("visuals.ini", &changed, &compiled.rules, &compiled.symbols)
                .unwrap();
        let mut reload = SceneVisuals::load(config, &Stages, map.bounds()).unwrap();
        reload.copy_transients(&scene);
        scene = reload;
        observe(&mut scene, 1, &[cue(1, other)]);
        let second = scene.sprites.instances[0].frame.clone();
        assert_ne!(first.rgba(), second.rgba());
        observe(&mut scene, 1, &[cue(1, other)]);
        assert!(Arc::ptr_eq(&second, &scene.sprites.instances[0].frame));
        observe(&mut scene, 1, &[cue(2, tank)]);
        assert!(Arc::ptr_eq(&second, &scene.sprites.instances[0].frame));
        // Rebinding the old template resets its transient stage on reload.
        let rebound = format!(
            "{}[SmudgeVisual:New]\nImages=practice.shp,deep.shp\nPalette=practice.pal\nAnchor=5,5\n",
            ini.replace("Smudge.Art=Crater", "Smudge.Art=New")
        );
        let config =
            VisualConfig::compile("visuals.ini", &rebound, &compiled.rules, &compiled.symbols)
                .unwrap();
        let mut reload = SceneVisuals::load(config, &Stages, map.bounds()).unwrap();
        reload.copy_transients(&scene);
        scene = reload;
        observe(&mut scene, 1, &[]);
        assert_eq!(first.rgba(), scene.sprites.instances[0].frame.rgba());
        let mut hidden = packet(1, &[]);
        hidden.fog = Some(engine_render_proto::fog::FogView {
            observer: 0,
            allied_houses: 1,
            mode: engine_render_proto::fog::FogMode::ShroudAndFog,
            min: [0, 0],
            width: 1,
            height: 1,
            cells: vec![0].into(),
        });
        scene
            .update_with_terrain(&hidden, &[], &[], Some(&terrain), None)
            .unwrap();
        assert!(scene.sprites.instances.is_empty());
        hidden.fog.as_mut().unwrap().cells = vec![2].into();
        scene
            .update_with_terrain(&hidden, &[], &[], Some(&terrain), None)
            .unwrap();
        assert_eq!(first.rgba(), scene.sprites.instances[0].frame.rgba());
        observe(&mut scene, 6, &[]);
        assert!(scene.sprites.instances.is_empty());
    }

    #[test]
    fn equal_ground_projections_share_material_until_expired() {
        let packet = TerrainPacket {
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
        let terrain = TerrainIndex::new(&packet);
        let source = SpriteFrame::new(4, 4, -2, -2, [0, 255, 0, 255].repeat(16), vec![0.0; 16]);
        let mut materials = Materials::default();
        let first = materials.intern(on_surface(&source, &terrain, (0, 0), (1, 1)));
        let second = materials.intern(on_surface(&source, &terrain, (1, 0), (1, 1)));
        assert!(Arc::ptr_eq(&first, &second));
        drop(first);
        drop(second);
        materials.retain_live();
        assert!(materials.0.is_empty());
    }

    #[test]
    #[ignore = "requires a working hardware or software GPU adapter"]
    fn gpu_smudge_follows_ramp_depth_and_later_terrain_covers_it() {
        use engine_render_proto::terrain_art::{TerrainArt, TileImage};
        let tile = |offset_x, offset_y, color: [u8; 4], ramp: Option<u8>| TileImage {
            ramp: ramp.map(crate::app::retail::tile_ramp),
            width: 4,
            height: 4,
            offset_x,
            offset_y,
            rgba: color.repeat(16),
            depth: (0..16).map(|i| if i % 4 < 2 { 15 } else { 14 }).collect(),
            indices: None,
        };
        let cell = |x| Cell {
            x,
            y: 0,
            height: 0,
            blocked: false,
        };
        let source = SpriteFrame::new(4, 4, -2, -2, [0, 255, 0, 255].repeat(16), vec![0.0; 16]);
        let camera = Camera {
            center: project_cell(0, 0, 0),
            zoom: 1.0,
            size: [40.0; 2],
        };
        let render = |cover: bool, mark: bool| {
            let packet = TerrainPacket {
                cells: if cover {
                    vec![cell(0), cell(1)]
                } else {
                    vec![cell(0)]
                },
            };
            let art = TerrainArt {
                cells: if cover { vec![0, 1] } else { vec![0] },
                tiles: vec![
                    tile(28, 13, [60, 60, 60, 255], Some(1)),
                    tile(-2, -2, [0, 0, 255, 255], None),
                ],
                palette: None,
            };
            let index = TerrainIndex::with_art(&packet, &art).unwrap();
            let terrain = StaticGeometry::with_art(&packet, &art, &CacheStats::default()).unwrap();
            let decal = on_surface(&source, &index, (0, 0), (1, 1));
            assert!((decal.depth()[2] - decal.depth()[0] - 1.0).abs() < 0.001);
            let scene = SpriteScene {
                instances: if mark {
                    vec![SpriteInstance {
                        entity: Handle(u64::MAX),
                        frame: decal,
                        position: [0.5, 0.5, 0.0],
                        opacity: 1.0,
                        tint: [1.0; 3],
                        lighting: [1.0; 4],
                        primary: false,
                        pickable: false,
                        pick_through: true,
                        band: Default::default(),
                        depth_offset: 0.0,
                        color_mask: [0; 3],
                        ignore_fog: false,
                    }]
                } else {
                    Vec::new()
                },
            };
            let frame = RenderFramePacket::default();
            let geo = geometry::build_with_sprites(
                &camera,
                &index,
                &terrain,
                (&frame, &[], &scene),
                &BTreeSet::new(),
                None,
                &[],
            );
            pollster::block_on(render_offscreen(&camera, &terrain, &geo)).unwrap()
        };
        let pixel = |bytes: &[u8]| -> [u8; 4] {
            bytes[(20 * 40 + 19) * 4..(20 * 40 + 19) * 4 + 4]
                .try_into()
                .unwrap()
        };
        assert_eq!(pixel(&render(false, true)), [0, 255, 0, 255]);
        assert_eq!(pixel(&render(true, true)), pixel(&render(true, false)));
        assert_eq!(pixel(&render(true, true)), [0, 0, 255, 255]);
    }

    #[test]
    #[ignore = "requires a working hardware or software GPU adapter"]
    fn gpu_smudge_ground_batch_shows_stage_and_stays_below_units() {
        let packet = TerrainPacket {
            cells: vec![Cell {
                x: 0,
                y: 0,
                height: 0,
                blocked: false,
            }],
        };
        let index = TerrainIndex::new(&packet);
        let terrain = StaticGeometry::new(&packet, &CacheStats::default());
        let camera = Camera {
            center: project_cell(0, 0, 0),
            zoom: 1.0,
            size: [40.0; 2],
        };
        let render = |color: [u8; 4], unit: bool| {
            let source = SpriteFrame::new(4, 4, -2, -2, color.repeat(16), vec![0.0; 16]);
            let mark = on_surface(&source, &index, (0, 0), (1, 1));
            let instance = |frame| SpriteInstance {
                entity: Handle(u64::MAX),
                frame,
                position: [0.5, 0.5, 0.0],
                opacity: 1.0,
                tint: [1.0; 3],
                lighting: [1.0; 4],
                primary: false,
                pickable: false,
                pick_through: true,
                band: Default::default(),
                depth_offset: 0.0,
                color_mask: [0; 3],
                ignore_fog: false,
            };
            let mut scene = SpriteScene {
                instances: vec![instance(mark)],
            };
            if unit {
                scene.instances.push(instance(Arc::new(SpriteFrame::new(
                    1,
                    1,
                    0,
                    0,
                    vec![255, 0, 0, 255],
                    vec![10.0],
                ))));
            }
            let frame = RenderFramePacket::default();
            let geo = geometry::build_with_sprites(
                &camera,
                &index,
                &terrain,
                (&frame, &[], &scene),
                &BTreeSet::new(),
                None,
                &[],
            );
            pollster::block_on(render_offscreen(&camera, &terrain, &geo)).unwrap()
        };
        let pixel = |pixels: &[u8], x: usize, y: usize| -> [u8; 4] {
            pixels[(y * 40 + x) * 4..(y * 40 + x) * 4 + 4]
                .try_into()
                .unwrap()
        };
        let green = render([0, 255, 0, 255], false);
        let blue = render([0, 0, 255, 255], false);
        assert_eq!(pixel(&green, 19, 20), [0, 255, 0, 255]);
        assert_eq!(pixel(&blue, 19, 20), [0, 0, 255, 255]);
        let covered = render([0, 255, 0, 255], true);
        assert_eq!(pixel(&covered, 20, 20), [255, 0, 0, 255]);
    }
}
