// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Opt-in, authored tile shadows. Stock theater files do not enable this route.
use super::{err, need};
use crate::sprite::{SpriteFrame, SpriteInstance, SpriteScene};
use engine_assets::{ArchiveSource, shp_file::ShpFile};
use engine_map::{CellCoord, MapError, retail::LoadedMap};
use engine_render_proto::Handle;
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone)]
struct Mapping {
    image: String,
    frame: usize,
    offset: [i32; 2],
}

#[derive(Default)]
struct Section {
    count: Option<i32>,
    caster: bool,
    shadow_tiles: i32,
    image: Option<String>,
    frame: Option<usize>,
    offset: Option<[i32; 2]>,
}

fn mappings(text: &str) -> Result<Vec<Option<Arc<Mapping>>>, String> {
    let mut sections = BTreeMap::<u32, Section>::new();
    let mut selected = None;
    for line in engine_schema::ini_text::lines(text) {
        if let Some(name) = line.section() {
            let name = name.trim().to_ascii_lowercase();
            selected = name
                .strip_prefix("tileset")
                .and_then(|n| n.parse::<u32>().ok())
                .filter(|id| *id <= 65535 && name == format!("tileset{id:04}"));
        } else if let (Some(id), Some((key, value))) = (selected, line.pair()) {
            let section = sections.entry(id).or_default();
            let value = value.trim();
            match key.trim().to_ascii_lowercase().as_str() {
                "tilesinset" => section.count = value.parse().ok(),
                "shadowcaster" => {
                    section.caster =
                        matches!(value.to_ascii_lowercase().as_str(), "yes" | "true" | "1")
                }
                "shadowtiles" => section.shadow_tiles = value.parse().unwrap_or(0),
                "atomicshadowimage" => {
                    if value.is_empty()
                        || value.len() > 255
                        || !value
                            .bytes()
                            .all(|b| b.is_ascii_graphic() && !matches!(b, b'/' | b'\\' | b':'))
                    {
                        return Err(format!("invalid AtomicShadowImage on line {}", line.number));
                    }
                    section.image = Some(value.to_owned());
                }
                "atomicshadowframe" => {
                    section.frame = Some(value.parse().map_err(|_| {
                        format!("invalid AtomicShadowFrame on line {}", line.number)
                    })?)
                }
                "atomicshadowoffset" => {
                    section.offset = Some(
                        value
                            .split_once(',')
                            .and_then(|(x, y)| {
                                Some([x.trim().parse().ok()?, y.trim().parse().ok()?])
                            })
                            .ok_or_else(|| {
                                format!("invalid AtomicShadowOffset on line {}", line.number)
                            })?,
                    );
                }
                _ => {}
            }
        }
    }
    let mut result = Vec::new();
    for ordinal in 0..=65535 {
        let Some(section) = sections.remove(&ordinal) else {
            break;
        };
        let Some(count) = section.count else { break };
        if count == -1 {
            break;
        }
        let mapping = if section.caster && section.shadow_tiles != 0 {
            match (section.image, section.frame, section.offset) {
                (None, None, None) => None,
                (Some(image), Some(frame), Some(offset)) => Some(Arc::new(Mapping {
                    image,
                    frame,
                    offset,
                })),
                _ => {
                    return Err(format!(
                        "TileSet{ordinal:04} requires AtomicShadowImage, AtomicShadowFrame and AtomicShadowOffset together"
                    ));
                }
            }
        } else {
            None
        };
        let count = usize::try_from(count).unwrap_or(0);
        if result.len().saturating_add(count) > 65535 {
            return Err("too many tiles".into());
        }
        result.extend(std::iter::repeat_n(mapping, count));
    }
    Ok(result)
}

/// Immutable map-lifetime chunks; only visible chunks contribute sprites per frame.
#[derive(Default)]
pub struct TerrainShadows {
    chunks: Vec<Chunk>,
}
struct Chunk {
    min: [f32; 2],
    max: [f32; 2],
    items: Vec<SpriteInstance>,
}

impl TerrainShadows {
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
}

pub(super) fn load(
    map: &LoadedMap,
    source: &impl ArchiveSource,
) -> Result<TerrainShadows, MapError> {
    let control = match map
        .visuals
        .theater
        .extension()
        .to_ascii_lowercase()
        .as_str()
    {
        "tem" => "temperat",
        "sno" => "snow",
        "urb" => "urban",
        "ubn" => "urbann",
        "des" => "desert",
        "lun" => "lunar",
        _ => return Ok(TerrainShadows::default()),
    };
    let modern = format!("{control}md.ini");
    let fallback = format!("{control}.ini");
    let (name, bytes) = match source
        .read(&modern, 16 * 1024 * 1024)
        .map_err(|e| err(&modern, "source", e.to_string()))?
    {
        Some(bytes) => (modern, bytes),
        None => (fallback.clone(), need(source, &fallback, 16 * 1024 * 1024)?),
    };
    let mappings =
        mappings(&String::from_utf8_lossy(&bytes)).map_err(|e| err(&name, "tile shadows", e))?;
    let mut images = BTreeMap::<(String, usize), Arc<SpriteFrame>>::new();
    let mut remaining_pixels = 16 * 1024 * 1024_usize;
    let mut items = Vec::new();
    for cell in &map.visuals.cells {
        let Some(Some(mapping)) = mappings.get(cell.tile_index as usize) else {
            continue;
        };
        let Some(x) = cell.coord.x.checked_add(mapping.offset[0]) else {
            continue;
        };
        let Some(y) = cell.coord.y.checked_add(mapping.offset[1]) else {
            continue;
        };
        let Some(receiver) = map.map.cell(CellCoord { x, y }) else {
            continue;
        };
        let key = (mapping.image.to_ascii_lowercase(), mapping.frame);
        let image = if let Some(image) = images.get(&key) {
            Arc::clone(image)
        } else {
            let bytes = need(source, &mapping.image, 16 * 1024 * 1024)?;
            let shp = ShpFile::from_bytes_bounded(&bytes, 4 * 1024 * 1024)
                .map_err(|e| err(&mapping.image, "tile shadow", e.to_string()))?;
            let part = shp
                .frames
                .get(mapping.frame)
                .ok_or_else(|| err(&mapping.image, "tile shadow", "frame out of range"))?;
            remaining_pixels =
                remaining_pixels
                    .checked_sub(part.pixels.len())
                    .ok_or_else(|| {
                        err(
                            &mapping.image,
                            "tile shadow",
                            "shadow image budget exhausted",
                        )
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
                return Err(err(&mapping.image, "tile shadow", "invalid frame"));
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
    Ok(TerrainShadows { chunks })
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_assets::{AssetError, SharedBytes};
    use engine_map::{
        StaticMap, TerrainCell,
        native::MapHeader,
        retail::{RetailObjects, TerrainVisualCell, TerrainVisuals},
        theater::Theater,
    };

    struct Source(BTreeMap<String, Arc<[u8]>>);
    impl ArchiveSource for Source {
        fn read(&self, name: &str, max: usize) -> Result<Option<SharedBytes>, AssetError> {
            Ok(self
                .0
                .get(&name.to_ascii_lowercase())
                .filter(|bytes| bytes.len() <= max)
                .cloned()
                .map(SharedBytes::from))
        }
    }

    fn fixture(enabled: bool) -> (LoadedMap, Source) {
        let ini = format!(
            "[TileSet0000]\nTilesInSet=1\nFileName=cliff\nShadowCaster=yes\nShadowTiles={}\nAtomicShadowImage=mask.shp\nAtomicShadowFrame=0\nAtomicShadowOffset=1,0\n",
            u8::from(enabled)
        );
        let theater = Theater::from_ini("theater.ini", ini.as_bytes(), "tem").unwrap();
        let mut shp = Vec::new();
        for value in [0_u16, 1, 1, 1, 0, 0, 1, 1] {
            shp.extend_from_slice(&value.to_le_bytes());
        }
        shp.extend_from_slice(&[0; 12]);
        shp.extend_from_slice(&32_u32.to_le_bytes());
        shp.push(7);
        let coords = [CellCoord { x: 0, y: 0 }, CellCoord { x: 1, y: 0 }];
        let cell = TerrainCell {
            height: 0,
            blocked: false,
            edges: 0,
            land_type: 0,
        };
        let map = LoadedMap {
            map: StaticMap::from_cells(coords.into_iter().map(|coord| (coord, cell)).collect())
                .unwrap(),
            header: MapHeader {
                theater: "TEMPERATE".into(),
                size: [0, 0, 2, 2],
                local_size: [0, 0, 2, 2],
            },
            visuals: TerrainVisuals {
                theater,
                cells: vec![TerrainVisualCell {
                    coord: coords[0],
                    tile_index: 0,
                    subtile: 0,
                    ramp: Some(0),
                }],
            },
            objects: RetailObjects::default(),
        };
        let source = Source(BTreeMap::from([
            ("temperatmd.ini".into(), Arc::from(ini.into_bytes())),
            ("mask.shp".into(), Arc::from(shp)),
        ]));
        (map, source)
    }
    #[test]
    fn tile_shadow_requires_gate_and_explicit_mapping() {
        let map = mappings("[TileSet0000]\nTilesInSet=1\nShadowCaster=yes\nShadowTiles=0\n\
            [TileSet0001]\nTilesInSet=1\nShadowCaster=yes\nShadowTiles=1\n\
            [TileSet0002]\nTilesInSet=1\nShadowCaster=yes\nShadowTiles=1\nAtomicShadowImage=mask.shp\nAtomicShadowFrame=0\nAtomicShadowOffset=1,-1\n").unwrap();
        assert!(map[0].is_none() && map[1].is_none());
        assert_eq!(map[2].as_ref().unwrap().offset, [1, -1]);
        assert!(mappings("[TileSet0000]\nTilesInSet=1\nShadowCaster=yes\nShadowTiles=1\nAtomicShadowImage=mask.shp\n").is_err());
        assert!(mappings("[TileSet0000]\nTilesInSet=1\nShadowCaster=yes\nShadowTiles=1\nAtomicShadowFrame=bad\n").is_err());
        assert!(mappings("[TileSet0000]\nTilesInSet=1\nAtomicShadowImage=../mask.shp\n").is_err());
        let aliases = mappings("[ TileSet0000 ]\nTilesInSet=2\nShadowCaster=yes\nShadowTiles=1\nAtomicShadowImage=mask.shp\nAtomicShadowFrame=0\nAtomicShadowOffset=0,0\n[TileSet0]\nTilesInSet=1\nShadowCaster=no\n").unwrap();
        assert_eq!(aliases.len(), 2);
        assert!(Arc::ptr_eq(
            aliases[0].as_ref().unwrap(),
            aliases[1].as_ref().unwrap()
        ));
    }

    #[test]
    fn tile_shadow_uses_receiving_cell_and_culls_distant_chunks() {
        let (map, source) = fixture(true);
        let shadows = load(&map, &source).unwrap();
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
        let (stock, source) = fixture(false);
        assert!(load(&stock, &source).unwrap().chunks.is_empty());
    }

    #[cfg(feature = "window")]
    #[test]
    #[ignore = "requires a working hardware or software GPU adapter"]
    fn authored_tile_shadow_darkens_receiving_terrain_on_gpu() {
        use crate::{
            geometry::{self, CacheStats, StaticGeometry},
            terrain::TerrainIndex,
        };
        use engine_render_proto::{
            Cell, RenderFramePacket, TerrainPacket,
            terrain_art::{TerrainArt, TileImage},
        };
        let (map, source) = fixture(true);
        let shadows = load(&map, &source).unwrap();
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
            cells: vec![0],
            tiles: vec![TileImage {
                width: 60,
                height: 30,
                offset_x: 0,
                offset_y: 0,
                rgba: [200, 120, 40, 255].repeat(1800),
                depth: vec![15; 1800],
                ramp: Some(0),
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
