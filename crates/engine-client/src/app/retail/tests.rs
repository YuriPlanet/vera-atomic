// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

/// Run with VERA_ASSET_ROOT set to a local installation.
#[test]
#[ignore = "requires local original game assets"]
fn retail_anytown_raw_records() {
    use super::{load_loose_map, load_retail_map};
    use engine_assets::{ArchiveSource, DirectorySource, mix_archive::MixArchive};
    use engine_map::{CellCoord, native::read_native_map};
    fn c(x: i32, y: i32) -> CellCoord {
        CellCoord { x, y }
    }
    use std::collections::{BTreeSet, VecDeque};
    let root = std::env::var("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT");
    let root = std::path::Path::new(&root);
    let dir = DirectorySource::open(root).unwrap();
    let mix = MixArchive::from_shared(
        dir.read("multimd.mix", 1024 * 1024 * 1024)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    let map = read_native_map(&mix, "XMP03T4.MAP").unwrap();
    assert_eq!(map.header.theater, "TEMPERATE");
    assert_eq!(map.header.size, [0, 0, 80, 85]);
    assert_eq!(map.header.local_size, [5, 5, 70, 73]);
    assert_eq!(map.cells.len(), 13_515);
    assert_eq!(
        map.cells
            .iter()
            .find(|v| v.coord == c(80, 1))
            .unwrap()
            .height,
        4
    );
    assert_eq!(map.overlay.as_ref().unwrap().len(), 512 * 512);
    assert_eq!(map.overlay_data.as_ref().unwrap().len(), 512 * 512);
    let loaded = load_retail_map(root, "multimd.mix", "XMP03T4.MAP").unwrap();
    assert_eq!(loaded.map.cells().count(), 10286);
    assert_eq!(loaded.map.fingerprint(), 0x1af9ed74bfc7dbce);
    let mut seen = BTreeSet::new();
    let mut largest = 0;
    for (start, cell) in loaded.map.cells() {
        if cell.blocked || !seen.insert(start) {
            continue;
        }
        let mut queue = VecDeque::from([start]);
        let mut count = 0;
        while let Some(coord) = queue.pop_front() {
            count += 1;
            for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                let next = c(coord.x + dx, coord.y + dy);
                if loaded.map.can_cross(coord, next) && seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        largest = largest.max(count);
    }
    assert!(largest >= 1000, "largest component {largest}");
    let dir = DirectorySource::open(root).unwrap();
    let mix = MixArchive::from_shared(
        dir.read("multimd.mix", 1024 * 1024 * 1024)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    let bytes = mix.read("XMP03T4.MAP", 16 * 1024 * 1024).unwrap().unwrap();
    let temp = std::env::temp_dir().join(format!("vera-map-smoke-{}.map", std::process::id()));
    std::fs::write(&temp, &*bytes).unwrap();
    let loose = load_loose_map(root, &temp);
    std::fs::remove_file(&temp).unwrap();
    assert_eq!(loaded.map.fingerprint(), loose.unwrap().map.fingerprint());
    println!(
        "largest={largest} fingerprint={:016x}",
        loaded.map.fingerprint()
    );
}

/// Reuse the installed retail sources for a representative art and picking check.
#[test]
#[ignore = "requires local original game assets"]
fn retail_anytown_art_and_anchors() {
    use crate::{
        Camera,
        geometry::{CacheStats, StaticGeometry},
        project_cell,
        terrain::TerrainIndex,
    };
    use engine_assets::{ArchiveSource, mix_hash::mix_hash, pal_file::Palette, shp_file::ShpFile};
    use engine_map::CellCoord;

    let root = std::env::var_os("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT");
    let mut sources = super::source_stack(std::path::Path::new(&root)).unwrap();
    let imported = super::project_retail_entry(&sources, "multimd.mix", "XMP03T4.MAP").unwrap();
    sources.extend_for_art().unwrap();
    let art = super::art::decode_terrain(&imported, &sources).unwrap();
    assert_eq!(imported.map.fingerprint(), 0x1af9ed74bfc7dbce);
    assert_eq!(art.cells.len(), 10_286);
    let mut materials = std::collections::BTreeMap::new();
    for ((coord, _), index) in imported.map.cells().zip(&art.cells) {
        let data = &imported.visuals.cells;
        let cell = &data[data
            .binary_search_by_key(&coord, |cell| cell.coord)
            .unwrap()];
        materials
            .entry((cell.tile_index, cell.subtile))
            .or_insert_with(std::collections::BTreeSet::new)
            .insert(*index);
    }
    assert!(
        materials.values().any(|images| images.len() >= 3),
        "repeated TMPs should resolve to distinct variants"
    );
    assert!(
        art.tiles
            .iter()
            .any(|image| image.width > 60 || image.height > 30)
    );

    let occupied_ramps: std::collections::BTreeSet<_> = imported
        .visuals
        .cells
        .iter()
        .filter(|cell| cell.ramp.is_some_and(|ramp| ramp != 0))
        .map(|cell| cell.coord)
        .collect();
    let session = crate::app::session::ScenarioSession::from_map(imported.map, 1).unwrap();
    let terrain = session.host.terrain();
    let stats = CacheStats::default();
    let static_geometry = StaticGeometry::with_art(terrain, &art, &stats).unwrap();
    let index = TerrainIndex::with_art(terrain, &art).unwrap();
    assert_eq!(stats.builds(), 1);
    let mut camera = Camera::fit(terrain, [800.0, 640.0]);
    let map_center = camera.center;
    camera.zoom = 1.0;
    let mut samples: Vec<_> = terrain
        .cells
        .iter()
        .filter(|cell| {
            occupied_ramps.contains(&CellCoord {
                x: cell.x,
                y: cell.y,
            })
        })
        .map(|cell| {
            let [x, y] = project_cell(cell.x, cell.y, cell.height);
            let distance = (x - map_center[0]).powi(2) + (y - map_center[1]).powi(2);
            (distance, cell)
        })
        .collect();
    samples.sort_by(|(a, _), (b, _)| a.total_cmp(b));
    let (ramp, flat, seam_ramp, seam_flat) = samples
        .into_iter()
        .map(|(_, cell)| cell)
        .find_map(|cell| {
            let coord = CellCoord {
                x: cell.x,
                y: cell.y,
            };
            let anchor = project_cell(cell.x, cell.y, cell.height);
            camera.center = anchor;
            if index.pick_cell(&camera, camera.screen(anchor)) != Some((cell.x, cell.y)) {
                return None;
            }
            [(1, 0), (0, 1), (-1, 0), (0, -1)]
                .into_iter()
                .find_map(|(dx, dy)| {
                    let neighbor = CellCoord {
                        x: cell.x + dx,
                        y: cell.y + dy,
                    };
                    let flat = session.host.map().cell(neighbor)?;
                    if flat.height == cell.height
                        || occupied_ramps.contains(&neighbor)
                        || !session.host.map().can_cross(coord, neighbor)
                    {
                        return None;
                    }
                    let point = project_cell(neighbor.x, neighbor.y, flat.height);
                    let step = [30.0 * (dx - dy) as f32, 15.0 * (dx + dy) as f32];
                    // The flat tile's joining edge gives a retail seam reference even
                    // though the adjacent slope sits at a different discrete height.
                    let ramp_pixel = [point[0] - 0.6 * step[0], point[1] - 0.6 * step[1]];
                    let flat_pixel = [point[0] - 0.4 * step[0], point[1] - 0.4 * step[1]];
                    (index.pick_cell(&camera, camera.screen(ramp_pixel)) == Some((cell.x, cell.y))
                        && index.pick_cell(&camera, camera.screen(flat_pixel))
                            == Some((neighbor.x, neighbor.y)))
                    .then_some((cell, neighbor, ramp_pixel, flat_pixel))
                })
        })
        .expect("a visible real ramp with a matching raised or lowered flat neighbor");
    let anchor = project_cell(ramp.x, ramp.y, ramp.height);
    let pixel = camera.screen(anchor);
    camera.zoom_at(pixel, 2.0);
    camera.center[0] += 40.0;
    camera.center[1] -= 22.0;
    assert_eq!(
        index.pick_cell(&camera, camera.screen(anchor)),
        Some((ramp.x, ramp.y))
    );
    assert_eq!(
        index.pick_cell(&camera, camera.screen(seam_ramp)),
        Some((ramp.x, ramp.y))
    );
    assert_eq!(
        index.pick_cell(&camera, camera.screen(seam_flat)),
        Some((flat.x, flat.y))
    );
    assert_eq!(
        project_cell(ramp.x, ramp.y, ramp.height + 1),
        [anchor[0], anchor[1] - 15.0]
    );

    let soldier = sources
        .archives
        .iter()
        .find_map(|archive| {
            archive
                .nested_archive_by_id(mix_hash("conquer.mix"))
                .unwrap()
                .and_then(|child| child.read("gi.shp", 8 * 1024 * 1024).unwrap())
        })
        .expect("retail gi.shp in conquer.mix");
    let palette = Palette::from_bytes(&super::need(&sources, "unittem.pal", 768).unwrap()).unwrap();
    let shape = ShpFile::from_bytes_bounded(&soldier, 4 * 1024 * 1024).unwrap();
    let frame = &shape.frames[0];
    let pixels = shape.frame_to_rgba(0, &palette).unwrap();
    assert!(
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[3] == 255)
    );
    assert!(u32::from(frame.frame_x) + u32::from(frame.frame_width) <= u32::from(shape.width));
    assert!(u32::from(frame.frame_y) + u32::from(frame.frame_height) <= u32::from(shape.height));
    let mut pose = session.host.snapshot().entities[0];
    pose.x = (i64::from(ramp.x) << 32) + (1 << 31);
    pose.y = (i64::from(ramp.y) << 32) + (1 << 31);
    pose.z = engine_math::terrain_level_z(ramp.height).to_bits();
    assert_eq!(crate::project_entity(&pose), anchor);
    // This sample uses a declared canvas center as its anchor. A cropped
    // frame has to stay offset from that shared world point.
    let shp_offset = [
        i32::from(frame.frame_x) - i32::from(shape.width / 2),
        i32::from(frame.frame_y) - i32::from(shape.height / 2),
    ];
    let atlas = static_geometry.texture().unwrap();
    println!(
        "map={:016x} cells={} tile_images={} ramps={} atlas={}x{} tested_ramp=({},{};h={}) flat_neighbor=({},{}) shp=gi.shp frame0={}x{} canvas=({},{};{}x{}) anchored_offset={shp_offset:?} builds={}",
        session.host.scenario_fingerprints().1,
        art.cells.len(),
        art.tiles.len(),
        occupied_ramps.len(),
        atlas.width,
        atlas.height,
        ramp.x,
        ramp.y,
        ramp.height,
        flat.x,
        flat.y,
        frame.frame_width,
        frame.frame_height,
        frame.frame_x,
        frame.frame_y,
        shape.width,
        shape.height,
        stats.builds()
    );

    #[cfg(feature = "window")]
    if let Some(directory) = std::env::var_os("VERA_TEST_ARTIFACT_DIR") {
        std::fs::create_dir_all(&directory).unwrap();
        let path = std::path::Path::new(&directory).join("retail-terrain.ppm");
        use std::io::{BufWriter, Write};
        let shown = engine_render_proto::RenderFramePacket::default();
        let draws = crate::geometry::build(
            &camera,
            &index,
            &static_geometry,
            (&shown, &[]),
            &Default::default(),
            None,
            &[],
        );
        let rgba = pollster::block_on(crate::gpu::render_offscreen(
            &camera,
            &static_geometry,
            &draws,
        ))
        .unwrap();
        let [width, height] = camera.size.map(|p| p as usize);
        assert_eq!(rgba.len(), width * height * 4);
        let matches_source = |actual: &[u8], expected: &[u8]| {
            actual
                .iter()
                .zip(expected)
                .all(|(&rendered, &authored)| rendered.abs_diff(authored) <= 1)
        };
        for (probe, cell) in [
            (anchor, (ramp.x, ramp.y)),
            (seam_ramp, (ramp.x, ramp.y)),
            (seam_flat, (flat.x, flat.y)),
        ] {
            let [x, y] = camera.screen(probe).map(|p| p as usize);
            let at = [x as f32 + 0.5, y as f32 + 0.5];
            assert_eq!(index.pick_cell(&camera, at), Some(cell));
            let art_cell = terrain
                .cells
                .iter()
                .position(|sample| (sample.x, sample.y) == cell)
                .unwrap();
            let sample = &terrain.cells[art_cell];
            let image = &art.tiles[art.cells[art_cell] as usize];
            let tile_anchor = project_cell(sample.x, sample.y, sample.height);
            let world = camera.world(at);
            let column = (world[0] - tile_anchor[0] + 30.0 - image.offset_x as f32) as usize;
            let row = (world[1] - tile_anchor[1] + 15.0 - image.offset_y as f32) as usize;
            let expected = (row * image.width as usize + column) * 4;
            let actual = (y * width + x) * 4;
            assert!(matches_source(
                &rgba[actual..actual + 4],
                &image.rgba[expected..expected + 4]
            ));
        }

        use engine_render_proto::{
            TerrainPacket,
            terrain_art::{TerrainArt, TileImage},
        };
        let opaque = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .position(|pixel| pixel[3] == 255)
            .unwrap();
        let columns = usize::from(frame.frame_width);
        let row = opaque / columns;
        let column = opaque % columns;
        let at = camera.screen([
            anchor[0] + shp_offset[0] as f32 + column as f32 + 0.5,
            anchor[1] + shp_offset[1] as f32 + row as f32 + 0.5,
        ]);
        let [x, y] = at.map(|p| p as usize);
        let expected = pixels.as_chunks::<4>().0[opaque];
        // Independently draw the real, cropped SHP frame at the same world
        // anchor in the texture path. This fixture is separate from live units.
        let sprite_art = TerrainArt {
            palette: None,
            cells: vec![0],
            tiles: vec![TileImage {
                indices: Vec::new(),
                ramp: None,
                width: u32::from(frame.frame_width),
                height: u32::from(frame.frame_height),
                offset_x: 30 + shp_offset[0],
                offset_y: 15 + shp_offset[1],
                depth: vec![0; usize::from(frame.frame_width) * usize::from(frame.frame_height)],
                rgba: pixels,
            }],
        };
        let sprite_packet = TerrainPacket { cells: vec![*ramp] };
        let sprite_geometry =
            StaticGeometry::with_art(&sprite_packet, &sprite_art, &CacheStats::default()).unwrap();
        let sprite_draws = crate::geometry::build(
            &camera,
            &index,
            &sprite_geometry,
            (&shown, &[]),
            &Default::default(),
            None,
            &[],
        );
        let sprite_rgba = pollster::block_on(crate::gpu::render_offscreen(
            &camera,
            &sprite_geometry,
            &sprite_draws,
        ))
        .unwrap();
        let actual = (y * width + x) * 4;
        assert!(matches_source(&sprite_rgba[actual..actual + 4], &expected));

        let mut file = BufWriter::new(std::fs::File::create_new(path).unwrap());
        writeln!(file, "P6\n{width} {height}\n255").unwrap();
        for pixel in rgba.as_chunks::<4>().0 {
            file.write_all(&pixel[..3]).unwrap();
        }
        file.flush().unwrap();
        println!(
            "offscreen RGBA={width}x{height} sampled_ramp_and_seam=true sampled_shp_anchor=true"
        );
    }
}

#[cfg(feature = "window")]
#[test]
#[ignore = "requires local original game assets and a GPU adapter"]
fn retail_anytown_ramp_overlap_matches_picking() {
    use crate::{
        Camera,
        geometry::{self, CacheStats, StaticGeometry},
        gpu::render_offscreen,
        project_cell,
        terrain::TerrainIndex,
    };

    let root = std::env::var_os("VERA_ASSET_ROOT").expect("set VERA_ASSET_ROOT");
    let mut sources = super::source_stack(std::path::Path::new(&root)).unwrap();
    let imported = super::project_retail_entry(&sources, "multimd.mix", "XMP03T4.MAP").unwrap();
    sources.extend_for_art().unwrap();
    let art = super::art::decode_terrain(&imported, &sources).unwrap();
    let session = crate::app::session::ScenarioSession::from_map(imported.map, 1).unwrap();
    let terrain = session.host.terrain();
    let index = TerrainIndex::with_art(terrain, &art).unwrap();
    let cached = StaticGeometry::with_art(terrain, &art, &CacheStats::default()).unwrap();

    // This road-side crop previously showed the palette's index-zero blue on ramps.
    let zoom = 1.5;
    let size = [850.0, 332.0];
    let camera = Camera {
        center: [
            -247.5 + (size[0] / 2.0 - 103.5) / zoom,
            2543.5 + (size[1] / 2.0 - 85.5) / zoom,
        ],
        size,
        zoom,
    };
    let scene = geometry::build(
        &camera,
        &index,
        &cached,
        (&Default::default(), &[]),
        &Default::default(),
        None,
        &[],
    );
    let rgba = pollster::block_on(render_offscreen(&camera, &cached, &scene)).unwrap();
    let [width, height] = size.map(|value| value as usize);
    let samples = [
        (103, 85),
        (110, 80),
        (84, 102),
        (130, 96),
        (493, 188),
        (544, 194),
        (449, 234),
        (615, 306),
        (758, 301),
    ];
    for (x, y) in samples {
        let at = [x as f32 + 0.5, y as f32 + 0.5];
        let coords = index
            .pick_cell(&camera, at)
            .expect("a tile covers the former blue patch");
        let tile_index = terrain
            .cells
            .iter()
            .position(|cell| (cell.x, cell.y) == coords)
            .unwrap();
        let cell = &terrain.cells[tile_index];
        let tile = &art.tiles[art.cells[tile_index] as usize];
        let [px, py] = camera.world(at);
        let [cx, cy] = project_cell(cell.x, cell.y, cell.height);
        let col = (px - cx + 30.0 - tile.offset_x as f32).floor() as usize;
        let row = (py - cy + 15.0 - tile.offset_y as f32).floor() as usize;
        let source = tile.rgba.as_chunks::<4>().0[row * tile.width as usize + col];
        let drawn = rgba.as_chunks::<4>().0[y * width + x];
        assert_eq!(source[3], 255, "opaque coverage at {x},{y}");
        assert_ne!(
            &source[..3],
            &[0, 0, 124],
            "visible TMP palette key at {x},{y}"
        );
        assert!(
            drawn
                .iter()
                .zip(source)
                .all(|(&got, want)| got.abs_diff(want) <= 1)
        );
    }
    println!(
        "zoom={zoom} crop={width}x{height} former_blue_pixels={} matches_cpu_tile_colors=true",
        samples.len()
    );
    if let Some(directory) = std::env::var_os("VERA_TEST_ARTIFACT_DIR") {
        std::fs::create_dir_all(&directory).unwrap();
        let path = std::path::Path::new(&directory).join("ramp-overlap.ppm");
        use std::io::{BufWriter, Write};

        let mut file = BufWriter::new(std::fs::File::create_new(path).unwrap());
        writeln!(file, "P6\n{width} {height}\n255").unwrap();
        for pixel in rgba.as_chunks::<4>().0 {
            file.write_all(&pixel[..3]).unwrap();
        }
        file.flush().unwrap();
    }
}

fn mix(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut result = Vec::new();
    result.extend_from_slice(&0u16.to_le_bytes());
    result.extend_from_slice(&0u16.to_le_bytes());
    result.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    let body_len: usize = entries.iter().map(|(_, data)| data.len()).sum();
    result.extend_from_slice(&(body_len as u32).to_le_bytes());
    let mut offset = 0u32;
    for (name, data) in entries {
        result.extend_from_slice(&engine_assets::mix_hash::mix_hash(name).to_le_bytes());
        result.extend_from_slice(&offset.to_le_bytes());
        result.extend_from_slice(&(data.len() as u32).to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in entries {
        result.extend_from_slice(data);
    }
    result
}

struct TempDir(std::path::PathBuf);
impl TempDir {
    fn new() -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "vera-retail-stack-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn put(&self, name: &str, data: &[u8]) {
        std::fs::write(self.0.join(name), data).unwrap();
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn retail_stack_preserves_loose_patch_child_and_outer_precedence() {
    use engine_assets::ArchiveSource;
    let dir = TempDir::new();
    let child1 = mix(&[("child.dat", b"md"), ("nested.dat", b"first")]);
    let child2 = mix(&[("child.dat", b"base"), ("nested.dat", b"second")]);
    let cache = mix(&[("isotem.pal", b"art"), ("child.dat", b"fallback")]);
    let outer1 = mix(&[
        ("localmd.mix", &child1),
        ("outer.dat", b"md"),
        ("patch.dat", b"outer"),
    ]);
    let outer2 = mix(&[
        ("localmd.mix", &child2),
        ("outer.dat", b"base"),
        ("cache.mix", &cache),
    ]);
    let patch = mix(&[
        ("patch.dat", b"patch"),
        ("child.dat", b"patch"),
        ("loose.dat", b"patch"),
    ]);
    dir.put("ra2md.mix", &outer1);
    dir.put("ra2.mix", &outer2);
    dir.put("expandmd01.mix", &patch);
    dir.put("loose.dat", b"loose");
    let mut sources = super::source_stack(&dir.0).unwrap();
    for (name, expected) in [
        ("loose.dat", &b"loose"[..]),
        ("patch.dat", &b"patch"[..]),
        ("child.dat", &b"patch"[..]),
        ("nested.dat", &b"first"[..]),
        ("outer.dat", &b"md"[..]),
    ] {
        assert_eq!(
            &*sources.read(name, 100).unwrap().unwrap(),
            expected,
            "{name}"
        );
    }
    assert!(sources.read("missing.dat", 100).unwrap().is_none());
    assert!(sources.read("isotem.pal", 100).unwrap().is_none());
    sources.extend_for_art().unwrap();
    assert_eq!(&*sources.read("isotem.pal", 100).unwrap().unwrap(), b"art");
    assert_eq!(&*sources.read("child.dat", 100).unwrap().unwrap(), b"patch");
    drop(sources);
    let loose_child = mix(&[("nested.dat", b"loose-child")]);
    dir.put("localmd.mix", &loose_child);
    let sources = super::source_stack(&dir.0).unwrap();
    assert_eq!(
        &*sources.read("nested.dat", 100).unwrap().unwrap(),
        b"loose-child"
    );
    assert!(sources.read("nested.dat", 1).is_err());
}

#[test]
fn retail_stack_reports_missing_and_invalid_packages() {
    let dir = TempDir::new();
    let error = super::source_stack(&dir.0).err().unwrap();
    assert_eq!(
        (error.source.as_str(), error.section.as_str()),
        ("ra2md.mix", "source")
    );
    dir.put("ra2md.mix", b"bad");
    let error = super::source_stack(&dir.0).err().unwrap();
    assert_eq!(
        (error.source.as_str(), error.section.as_str()),
        ("ra2md.mix", "MIX")
    );
    let bad_child = mix(&[("localmd.mix", b"bad")]);
    dir.put("ra2md.mix", &bad_child);
    dir.put("ra2.mix", &mix(&[]));
    let error = super::source_stack(&dir.0).err().unwrap();
    assert_eq!(
        (error.source.as_str(), error.section.as_str()),
        ("localmd.mix", "MIX")
    );
    dir.put("localmd.mix", &mix(&[]));
    dir.put("expandmd01.mix", b"bad");
    let error = super::source_stack(&dir.0).err().unwrap();
    assert_eq!(
        (error.source.as_str(), error.section.as_str()),
        ("expandmd01.mix", "MIX")
    );
}

#[test]
fn retail_map_loader_reports_missing_or_invalid_map_package_and_entry() {
    let dir = TempDir::new();
    let empty = mix(&[]);
    dir.put("ra2md.mix", &empty);
    dir.put("ra2.mix", &empty);
    let error = super::load_retail_map(&dir.0, "maps.mix", "test.map")
        .err()
        .unwrap();
    assert_eq!(
        (error.source.as_str(), error.section.as_str()),
        ("maps.mix", "source")
    );
    dir.put("maps.mix", b"bad");
    let error = super::load_retail_map(&dir.0, "maps.mix", "test.map")
        .err()
        .unwrap();
    assert_eq!(
        (error.source.as_str(), error.section.as_str()),
        ("maps.mix", "MIX")
    );
    dir.put("maps.mix", &empty);
    let error = super::load_retail_map(&dir.0, "maps.mix", "test.map")
        .err()
        .unwrap();
    assert_eq!(
        (error.source.as_str(), error.section.as_str()),
        ("test.map", "source")
    );
}

#[test]
fn cameo_stack_reads_both_language_packs_after_loose_and_mod_sources() {
    use engine_assets::ArchiveSource;
    let dir = TempDir::new();
    let md_icons = mix(&[
        ("md.shp", b"md"),
        ("priority.shp", b"language"),
        ("cameo.pal", b"palette"),
    ]);
    let base_icons = mix(&[("base.shp", b"base"), ("md.shp", b"old")]);
    dir.put("ra2md.mix", &mix(&[]));
    dir.put("ra2.mix", &mix(&[]));
    dir.put(
        "expandmd01.mix",
        &mix(&[("priority.shp", b"mod"), ("loose.shp", b"mod")]),
    );
    dir.put("loose.shp", b"loose");
    dir.put("langmd.mix", &mix(&[("cameomd.mix", &md_icons)]));
    dir.put("language.mix", &mix(&[("cameo.mix", &base_icons)]));
    let source = super::open_cameo_sources(&dir.0).unwrap();
    for (name, expected) in [
        ("md.shp", &b"md"[..]),
        ("base.shp", &b"base"[..]),
        ("priority.shp", &b"mod"[..]),
        ("loose.shp", &b"loose"[..]),
        ("cameo.pal", &b"palette"[..]),
    ] {
        assert_eq!(
            &*source.read(name, 100).unwrap().unwrap(),
            expected,
            "{name}"
        );
    }
    assert!(source.read("unknown.shp", 100).unwrap().is_none());
    let visual = super::open_visual_sources(&dir.0).unwrap();
    assert!(visual.read("md.shp", 100).unwrap().is_none());
}
