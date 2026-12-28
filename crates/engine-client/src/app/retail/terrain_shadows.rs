// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Opt-in tile shadows using imported topology and Atomic visual configuration.
use crate::{
    ini::diagnostic as error,
    sprite::{SpriteFrame, SpriteInstance, SpriteScene},
    visuals::{VisualConfig, VisualError},
};
use engine_assets::{ArchiveSource, shp_file::ShpFile};
use engine_map::{CellCoord, StaticMap, retail::TerrainVisualCell};
use engine_render_proto::Handle;
use std::{collections::BTreeMap, sync::Arc};

/// Immutable map-lifetime chunks; only visible chunks contribute sprites per frame.
#[derive(Default)]
pub struct TerrainShadows {
    cells: Arc<[TerrainVisualCell]>,
    chunks: Vec<Chunk>,
}
struct Chunk {
    min: [f32; 2],
    max: [f32; 2],
    items: Vec<SpriteInstance>,
}

impl TerrainShadows {
    pub(crate) fn from_cells(cells: &[TerrainVisualCell]) -> Self {
        Self {
            cells: Arc::from(cells),
            chunks: Vec::new(),
        }
    }

    pub fn append_visible(&self, camera: &crate::Camera, scene: &mut SpriteScene) {
        for chunk in &self.chunks {
            let min = camera.screen(chunk.min);
            let max = camera.screen(chunk.max);
            if max[0] < 0.0 || max[1] < 0.0 || min[0] > camera.size[0] || min[1] > camera.size[1] {
                continue;
            }
            scene.instances.extend(chunk.items.iter().cloned());
        }
    }
    pub fn rebuild(
        &self,
        map: &StaticMap,
        config: Option<&VisualConfig>,
        source: &impl ArchiveSource,
    ) -> Result<TerrainShadows, VisualError> {
        let Some(config) = config else {
            return Ok(TerrainShadows {
                cells: Arc::clone(&self.cells),
                chunks: Vec::new(),
            });
        };
        let mappings = &config.terrain_shadows;
        if mappings.is_empty() {
            return Ok(TerrainShadows {
                cells: Arc::clone(&self.cells),
                chunks: Vec::new(),
            });
        }
        let mut images = BTreeMap::<(String, u16), Arc<SpriteFrame>>::new();
        let mut remaining_pixels = 16 * 1024 * 1024_usize;
        let mut items = Vec::new();
        for cell in self.cells.iter() {
            let Some(mapping) = mappings.get(&cell.tile_index) else {
                continue;
            };
            let Some(x) = cell.coord.x.checked_add(mapping.offset[0]) else {
                continue;
            };
            let Some(y) = cell.coord.y.checked_add(mapping.offset[1]) else {
                continue;
            };
            let Some(receiver) = map.cell(CellCoord { x, y }) else {
                continue;
            };
            let key = (mapping.image.to_ascii_lowercase(), mapping.frame);
            let image = if let Some(image) = images.get(&key) {
                Arc::clone(image)
            } else {
                let invalid = |line, detail: String| {
                    error(
                        &mapping.source,
                        &mapping.section,
                        line,
                        format!("{}: {detail}", mapping.image),
                    )
                };
                let bytes = source
                    .read(&mapping.image, 16 * 1024 * 1024)
                    .map_err(|e| invalid(mapping.image_line, e.to_string()))?
                    .ok_or_else(|| invalid(mapping.image_line, "asset not found".into()))?;
                let shp = ShpFile::from_bytes_bounded(&bytes, 4 * 1024 * 1024)
                    .map_err(|e| invalid(mapping.image_line, e.to_string()))?;
                let part = shp
                    .frames
                    .get(usize::from(mapping.frame))
                    .ok_or_else(|| invalid(mapping.frame_line, "frame out of range".into()))?;
                remaining_pixels =
                    remaining_pixels
                        .checked_sub(part.pixels.len())
                        .ok_or_else(|| {
                            invalid(mapping.image_line, "shadow image budget exhausted".into())
                        })?;
                let rgba = part
                    .pixels
                    .iter()
                    .flat_map(|&p| [0, 0, 0, if p == 0 { 0 } else { 255 }])
                    .collect();
                let image = Arc::new(
                    SpriteFrame::new(
                        u32::from(part.frame_width),
                        u32::from(part.frame_height),
                        i32::from(part.frame_x) - i32::from(shp.width) / 2,
                        i32::from(part.frame_y) - i32::from(shp.height) / 2,
                        rgba,
                        // TMP local depth is 15 - byte, so +16 is just beyond
                        // the closest pixel of this receiver's own tile. A nearer
                        // neighboring tile or opaque sprite can still occlude it.
                        vec![16.0; part.pixels.len()],
                    )
                    .with_terrain_darken(),
                );
                if !image.valid() {
                    return Err(invalid(mapping.frame_line, "invalid frame".into()));
                }
                images.insert(key, Arc::clone(&image));
                image
            };
            items.push(SpriteInstance {
                entity: Handle(u64::MAX),
                frame: image,
                position: [
                    x as f32 + 0.5,
                    y as f32 + 0.5,
                    f32::from(receiver.height) * (13.0 / 32.0),
                ],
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
            });
        }
        let chunks = items
            .chunks(128)
            .map(|items| {
                let mut min = [f32::INFINITY; 2];
                let mut max = [f32::NEG_INFINITY; 2];
                for item in items {
                    let p = crate::project(item.position[0], item.position[1], item.position[2]);
                    let start = [
                        p[0] + item.frame.offset_x as f32,
                        p[1] + item.frame.offset_y as f32,
                    ];
                    for axis in 0..2 {
                        min[axis] = min[axis].min(start[axis]);
                        max[axis] = max[axis]
                            .max(start[axis] + [item.frame.width, item.frame.height][axis] as f32);
                    }
                }
                Chunk {
                    min,
                    max,
                    items: items.to_vec(),
                }
            })
            .collect();
        Ok(TerrainShadows {
            cells: Arc::clone(&self.cells),
            chunks,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_assets::{AssetError, SharedBytes};
    use engine_map::{StaticMap, TerrainCell};
    use std::sync::Mutex;

    const CONFIG: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/terrain-shadow.ini"
    ));

    #[derive(Default)]
    struct Source {
        files: BTreeMap<String, Arc<[u8]>>,
        reads: Mutex<Vec<String>>,
    }
    impl ArchiveSource for Source {
        fn read(&self, name: &str, max: usize) -> Result<Option<SharedBytes>, AssetError> {
            self.reads.lock().unwrap().push(name.into());
            Ok(self
                .files
                .get(&name.to_ascii_lowercase())
                .filter(|bytes| bytes.len() <= max)
                .cloned()
                .map(SharedBytes::from))
        }
    }
    fn config(text: &str) -> Result<VisualConfig, VisualError> {
        let rules = engine_schema::compile_ini("rules.ini", "[Entity:Dummy]\n").unwrap();
        VisualConfig::compile("visuals.ini", text, &rules.rules, &rules.symbols)
    }
    fn fixture() -> (StaticMap, TerrainShadows, Source, VisualConfig) {
        let mut shp = Vec::new();
        for value in [0_u16, 1, 1, 1, 0, 0, 1, 1] {
            shp.extend_from_slice(&value.to_le_bytes());
        }
        shp.extend_from_slice(&[0; 12]);
        shp.extend_from_slice(&32_u32.to_le_bytes());
        shp.push(7);
        let coords = [CellCoord { x: 0, y: 0 }, CellCoord { x: 1, y: 0 }];
        let cell = TerrainCell {
            ramp: 0,
            height: 0,
            blocked: false,
            edges: 0,
            land_type: 0,
        };
        let map =
            StaticMap::from_cells(coords.into_iter().map(|coord| (coord, cell)).collect()).unwrap();
        let topology = TerrainShadows::from_cells(&[TerrainVisualCell {
            coord: coords[0],
            tile_index: 7,
            subtile: 0,
            ramp: Some(0),
        }]);
        let source = Source {
            files: BTreeMap::from([("mask.shp".into(), Arc::from(shp))]),
            reads: Mutex::new(Vec::new()),
        };
        (map, topology, source, config(CONFIG).unwrap())
    }

    #[test]
    fn terrain_shadow_visual_ini_reports_exact_errors_and_semantic_equality() {
        let duplicate = format!(
            "{CONFIG}\n[TerrainShadow:Other]\nTileIndex=7\nImage=mask.shp\nFrame=0\nOffset=1,0\n"
        );
        let error = config(&duplicate).unwrap_err();
        assert_eq!(
            (error.source.as_str(), error.section.as_str(), error.line),
            ("visuals.ini", "TerrainShadow:Other", 8)
        );
        assert!(error.message.contains("duplicate TileIndex"));
        for (text, line) in [
            (CONFIG.replace("Frame=0", "Frame=bad"), 4),
            (CONFIG.replace("Offset=1,0", "Offset=bad"), 5),
            (CONFIG.replace("Image=mask.shp", "Image=../mask.shp"), 3),
            (format!("{CONFIG}Unknown=yes\n"), 6),
            (format!("{CONFIG}Frame=0\n"), 6),
        ] {
            assert_eq!(config(&text).unwrap_err().line, line, "{text}");
        }
        let shifted = format!("; comment\n{CONFIG}");
        assert_eq!(config(CONFIG).unwrap(), config(&shifted).unwrap());
        assert_eq!(
            config(&format!("{CONFIG}\n[TerrainShadow:Cliff]\n"))
                .unwrap_err()
                .line,
            7
        );
    }

    #[test]
    fn tile_shadow_uses_receiving_cell_and_culls_distant_chunks() {
        let (map, topology, source, config) = fixture();
        let shadows = topology.rebuild(&map, Some(&config), &source).unwrap();
        let mut scene = SpriteScene::default();
        let camera = crate::Camera {
            center: [30.0, 30.0],
            zoom: 1.0,
            size: [20.0; 2],
        };
        shadows.append_visible(&camera, &mut scene);
        assert_eq!(scene.instances.len(), 1);
        assert_eq!(scene.instances[0].position, [1.5, 0.5, 0.0]);
        #[cfg(feature = "window")]
        assert!(scene.instances[0].frame.darken());
        let mut offscreen = SpriteScene::default();
        shadows.append_visible(
            &crate::Camera {
                center: [1000.0; 2],
                ..camera
            },
            &mut offscreen,
        );
        assert!(offscreen.instances.is_empty());
        assert!(
            topology
                .rebuild(&map, None, &source)
                .unwrap()
                .chunks
                .is_empty()
        );
        assert_eq!(*source.reads.lock().unwrap(), ["mask.shp"]);
        let missing = Source::default();
        let error = topology
            .rebuild(&map, Some(&config), &missing)
            .err()
            .unwrap();
        assert_eq!(
            (error.source.as_str(), error.section.as_str(), error.line),
            ("visuals.ini", "TerrainShadow:Cliff", 3)
        );
        let invalid_frame = self::config(&CONFIG.replace("Frame=0", "Frame=1")).unwrap();
        let error = topology
            .rebuild(&map, Some(&invalid_frame), &source)
            .err()
            .unwrap();
        assert_eq!(
            (error.source.as_str(), error.section.as_str(), error.line),
            ("visuals.ini", "TerrainShadow:Cliff", 4)
        );
    }

    #[cfg(feature = "window")]
    #[test]
    #[ignore = "requires a working hardware or software GPU adapter"]
    fn gpu_authored_tile_shadow_darkens_receiving_terrain_on_gpu() {
        use crate::{
            geometry::{self, CacheStats, StaticGeometry},
            terrain::TerrainIndex,
        };
        use engine_render_proto::{
            Cell, RenderFramePacket, TerrainPacket,
            terrain_art::{TerrainArt, TileImage},
        };
        let (map, topology, source, config) = fixture();
        let shadows = topology.rebuild(&map, Some(&config), &source).unwrap();
        let camera = crate::Camera {
            center: [30.0, 30.0],
            zoom: 1.0,
            size: [20.0; 2],
        };
        let mut scene = SpriteScene::default();
        shadows.append_visible(&camera, &mut scene);
        let packet = TerrainPacket {
            cells: vec![Cell {
                x: 1,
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
                width: 60,
                height: 30,
                offset_x: 0,
                offset_y: 0,
                rgba: [200, 120, 40, 255].repeat(1800),
                depth: vec![15; 1800],
                ramp: Some(crate::app::retail::tile_ramp(0)),
            }],
        };
        let index = TerrainIndex::with_art(&packet, &art).unwrap();
        let static_geometry =
            StaticGeometry::with_art(&packet, &art, &CacheStats::default()).unwrap();
        let frame = RenderFramePacket::default();
        let draws = geometry::build_with_sprites(
            &camera,
            &index,
            &static_geometry,
            (&frame, &[], &scene),
            &Default::default(),
            None,
            &[],
        );
        let pixels = pollster::block_on(crate::gpu::render_offscreen(
            &camera,
            &static_geometry,
            &draws,
        ))
        .unwrap();
        let pixel = |x: usize| &pixels[(10 * 20 + x) * 4..(10 * 20 + x + 1) * 4];
        assert!(
            pixel(10)[0] < pixel(11)[0],
            "shadow {:?}, clear {:?}",
            pixel(10),
            pixel(11)
        );

        // A closer sprite on the same receiving cell stays in front of its shadow.
        let mut occupant = scene.instances[0].clone();
        occupant.frame = Arc::new(SpriteFrame::new(
            1,
            1,
            0,
            0,
            vec![0, 220, 0, 255],
            vec![8.0],
        ));
        occupant.pick_through = false;
        scene.instances.push(occupant);
        let draws = geometry::build_with_sprites(
            &camera,
            &index,
            &static_geometry,
            (&frame, &[], &scene),
            &Default::default(),
            None,
            &[],
        );
        let pixels = pollster::block_on(crate::gpu::render_offscreen(
            &camera,
            &static_geometry,
            &draws,
        ))
        .unwrap();
        assert_eq!(
            &pixels[(10 * 20 + 10) * 4..(10 * 20 + 11) * 4],
            &[0, 220, 0, 255]
        );

        // A closer neighboring cliff pixel also wins the depth test.
        scene.instances.pop();
        let packet = TerrainPacket {
            cells: vec![
                packet.cells[0],
                Cell {
                    x: 1,
                    y: 1,
                    height: 0,
                    blocked: false,
                },
            ],
        };
        let mut cliff = art.tiles[0].clone();
        cliff.offset_x = 30;
        cliff.offset_y = -15;
        cliff.rgba.fill(0);
        cliff.rgba[(15 * 60 + 30) * 4..(15 * 60 + 31) * 4].copy_from_slice(&[0, 200, 0, 255]);
        cliff.depth.fill(0);
        let art = TerrainArt {
            palette: None,
            cells: vec![0, 1],
            tiles: vec![art.tiles[0].clone(), cliff],
        };
        let index = TerrainIndex::with_art(&packet, &art).unwrap();
        let static_geometry =
            StaticGeometry::with_art(&packet, &art, &CacheStats::default()).unwrap();
        let draws = geometry::build_with_sprites(
            &camera,
            &index,
            &static_geometry,
            (&frame, &[], &scene),
            &Default::default(),
            None,
            &[],
        );
        let pixels = pollster::block_on(crate::gpu::render_offscreen(
            &camera,
            &static_geometry,
            &draws,
        ))
        .unwrap();
        assert_eq!(
            &pixels[(10 * 20 + 10) * 4..(10 * 20 + 11) * 4],
            &[0, 200, 0, 255]
        );
    }
}
