// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    app::cncnet,
    geometry::{self, CacheStats, StaticGeometry},
    gpu,
};
use std::{path::PathBuf, time::Instant};
mod route;

#[test]
#[ignore = "requires installed MIX data, converter and GPU"]
fn retail_mixed_theater_geometry_and_regions() {
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let pack = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let mixed = include_str!("../../../scenarios/skirmish-pack/examples/mixed.amap");
    let mut single = mixed
        .replace("=Tiles_Garden.Road_Path", "=Temperate.Road_Path")
        .replace("\r\n", "\n");
    for set in ["Snow", "Urban", "NewUrban", "Desert", "Lunar"] {
        single = single
            .replace(&format!("={set}."), "=Temperate.")
            .replace(&format!("={set}\n"), "=Temperate\n");
    }
    let mut control = None;
    for (name, map) in [("single", single.as_str()), ("mixed", mixed)] {
        let mut options =
            cncnet::parse("[Settings]\nSide=0\nBases=Yes\nUnitCount=0\n", "").unwrap();
        for player in &mut options.players {
            player.start = Some(player.slot);
        }
        options.switches.push(("crates".into(), false));
        let mode = options.mode;
        let start = Instant::now();
        let (_, mut session, art) =
            cncnet::load_session_with_art_from_inputs(&root, options, map.as_bytes(), Some(&pack))
                .unwrap();
        let assembled = start.elapsed();
        let host = &session.host;
        let cfg = VisualConfig::compile_for_map(
            "visuals.ini",
            &VisualConfig::read(pack.join("visuals.ini")).unwrap(),
            host.rules(),
            host.symbols(),
            &art.theater,
            &art.biomes,
        )
        .unwrap();
        let regions = art.biomes.values().collect::<BTreeSet<_>>();
        assert_eq!(regions.len() > 1, name == "mixed");
        assert_eq!(regions.len(), 1 + cfg.regions.len());
        let mut scene =
            SceneVisuals::load(cfg, art.source(), host.map().playable_bounds()).unwrap();
        scene.set_map_overlays(art.map_overlays.clone());
        let packet = host.terrain();
        let cached =
            StaticGeometry::with_art(packet, &art.terrain, &CacheStats::default()).unwrap();
        let index = TerrainIndex::with_art(packet, &art.terrain).unwrap();
        let frame = host.snapshot();
        scene
            .update_with_terrain(&frame, &[], &[], Some(&index), Some(host))
            .unwrap();
        let ready = start.elapsed();
        let crossing = frame
            .entities
            .iter()
            .find(|e| e.x >> 32 == 14 && e.y >> 32 == 5)
            .unwrap()
            .handle;
        let tex = cached.texture().unwrap();
        let bytes = tex.rgba.len() + tex.depth.len() + 2 * tex.indices.len() + tex.palette.len();
        for (i, zoom) in [0.75, 1., 1.25].into_iter().enumerate() {
            let camera = Camera {
                center: [150. + i as f32 * 15., 375.],
                zoom,
                size: [1200., 650.],
            };
            for (x, y) in [(7, 7), (12, 6), (17, 10), (20, 8)] {
                let screen = camera.screen(crate::project_cell(x, y, index.height(x, y)));
                assert_eq!(index.pick_cell(&camera, screen), Some((x, y)));
            }
            let [cx, cy] = camera.screen(crate::project_cell(14, 5, 0));
            assert!((-20..=20).any(|dy| (-30..=30).step_by(3).any(|dx| pick(
                &camera,
                &index,
                &scene.sprites,
                [cx + dx as f32, cy + dy as f32]
            ) == Some(crossing))));
            let geo = geometry::build_with_sprites(
                &camera,
                &index,
                &cached,
                (&frame, &[], &scene.sprites),
                &BTreeSet::new(),
                None,
                &[],
            );
            let mut out = pollster::block_on(gpu::profile_offscreen_cycle(
                &camera,
                &cached,
                &geo,
                if i == 0 { 40 } else { 2 },
                true,
            ))
            .unwrap();
            assert_eq!(out.draw_calls.terrain, 1);
            assert!(
                out.rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|p| p[..3] != [0, 0, 0])
                    .count()
                    > 100_000
            );
            if i == 0 {
                out.frame_times.sort();
                eprintln!(
                    "M9 {name} assembly={assembled:?} ready={ready:?} cells={} entities={} tiles={} atlas={}x{} bytes={bytes} palettes={} P95={:?} draws={:?}",
                    packet.cells.len(),
                    frame.entities.len(),
                    art.terrain.tiles.len(),
                    tex.width,
                    tex.height,
                    tex.palette.len() / 1024,
                    out.frame_times[37],
                    out.draw_calls
                );
                capture::png("m9-1b", name, [1200, 650], &out.rgba);
            }
        }
        assert_eq!(tex.palette.len() == 1024, name == "single");
        let unit = frame
            .entities
            .iter()
            .find(|e| e.identity.known_house() == Some(0))
            .unwrap();
        let id = engine_sim::EntityId::from_wire(unit.handle.0).unwrap();
        check_memory(&mut scene, frame, &index, host);
        // Only arm the unedited map, after the synthetic fog-memory checks.
        if name == "mixed" {
            scene.audit = crate::visuals::audit::Recorder::open(
                mode,
                &art.theater,
                "examples/mixed.amap",
                host.symbols(),
            )
            .map(|mut audit| {
                audit.regions(scene.config().unwrap(), &art.biomes);
                audit
            });
        }
        session.host.start_recording().unwrap();
        route::cross(&mut scene, &mut session.host, &index, id, &art.biomes);
        let recording = session.host.finish_recording().unwrap();
        let stream = session.host.verify(&recording).unwrap();
        if let Some(expected) = control.take() {
            assert_eq!(stream, expected);
        } else {
            control = Some(stream);
        }
    }
}

fn check_memory(
    scene: &mut SceneVisuals,
    mut frame: RenderFramePacket,
    index: &TerrainIndex,
    host: &crate::session::SessionHost,
) {
    use engine_render_proto::fog::{FogMode, FogView};
    let view = |state| FogView {
        observer: 0,
        allied_houses: 1,
        mode: FogMode::ShroudAndFog,
        min: [0, 0],
        width: 30,
        height: 20,
        cells: vec![state; 600].into(),
    };
    frame.observer = Some(0);
    frame.fog = Some(view(2));
    scene
        .update_with_terrain(&frame, &[], &[], Some(index), Some(host))
        .unwrap();
    let building = frame
        .entities
        .iter()
        .find(|e| e.x >> 32 == 14 && e.y >> 32 == 5)
        .unwrap()
        .handle;
    let body = scene
        .sprites
        .instances
        .iter()
        .find(|s| s.entity == building && s.primary)
        .unwrap()
        .frame
        .clone();
    frame.frame += 1;
    frame.entities.clear();
    frame.fog = Some(view(1));
    scene
        .update_with_terrain(&frame, &[], &[], Some(index), Some(host))
        .unwrap();
    assert!(
        scene
            .sprites
            .instances
            .iter()
            .any(|s| std::sync::Arc::ptr_eq(&s.frame, &body) && !s.pickable)
    );
    frame.frame += 1;
    frame.fog = Some(view(2));
    scene
        .update_with_terrain(&frame, &[], &[], Some(index), Some(host))
        .unwrap();
    assert!(
        !scene
            .sprites
            .instances
            .iter()
            .any(|s| std::sync::Arc::ptr_eq(&s.frame, &body))
    );
}

#[test]
#[ignore = "requires installed MIX data, converter and GPU"]
fn retail_skirmish_pack_ecology_scene() {
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let pack = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let map = include_str!("../../../scenarios/skirmish-pack/examples/ecology.amap");
    let options = cncnet::parse("[Settings]\nSide=0\nBases=Yes\nUnitCount=0\n", "").unwrap();

    let (_, session, art) =
        cncnet::load_session_with_art_from_inputs(&root, options, map.as_bytes(), Some(&pack))
            .unwrap();

    let host = &session.host;
    let cfg = VisualConfig::compile_for_map(
        "visuals.ini",
        &VisualConfig::read(pack.join("visuals.ini")).unwrap(),
        host.rules(),
        host.symbols(),
        &art.theater,
        &art.biomes,
    )
    .unwrap();
    let mut scene = SceneVisuals::load(cfg, art.source(), host.map().playable_bounds()).unwrap();
    scene.set_map_overlays(art.map_overlays.clone());
    let packet = host.terrain();
    let cached = StaticGeometry::with_art(packet, &art.terrain, &CacheStats::default()).unwrap();
    let index = TerrainIndex::with_art(packet, &art.terrain).unwrap();
    let frame = host.snapshot();
    scene
        .update_with_terrain(&frame, &[], &[], Some(&index), Some(host))
        .unwrap();

    for name in [
        "GAWALL_OnMap",
        "NAWALL_OnMap",
        "GAFWLL_OnMap",
        "GASAND",
        "CAFNCP",
        "CAFNCB",
        "CAFNCW",
        "CAKRMW",
        "CRATE",
        "WCRATE",
        "TIBTRE01",
        "TIBTRE02",
        "TIBTRE03",
        "POLE01",
        "SIGN01",
        "TRFF01",
        "HDSTN01",
    ] {
        let id = host.symbols().template(name).unwrap().0;
        assert!(frame.entities.iter().any(|e| e.template_id == id), "{name}");
    }
    let camera = Camera {
        center: [45., 375.],
        zoom: 1.25,
        size: [1200., 650.],
    };
    let geo = geometry::build_with_sprites(
        &camera,
        &index,
        &cached,
        (&frame, &[], &scene.sprites),
        &BTreeSet::new(),
        None,
        &[],
    );
    let out = pollster::block_on(gpu::profile_offscreen_cycle(
        &camera, &cached, &geo, 2, true,
    ))
    .unwrap();
    assert_eq!(out.draw_calls.terrain, 1);
    assert!(
        out.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[..3] != [0, 0, 0])
            .count()
            > 100_000
    );

    capture::png("m9-2", "ecology", [1200, 650], &out.rgba);
}

#[test]
#[ignore = "requires installed MIX data, converter and GPU"]
fn retail_skirmish_crossings() {
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let pack = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    // Optional field capture on the NEWURBAN reference map, without mission scripts.
    let source = std::env::var_os("VERA_CROSSING_MAP");
    let real = source.is_some();
    let map = std::fs::read(
        source
            .map(PathBuf::from)
            .unwrap_or_else(|| pack.join("examples/crossings.amap")),
    )
    .unwrap();
    use engine_map::CellCoord;
    use engine_math::SimFixed;
    use engine_sim::{Command, HouseId, Position};

    let options = cncnet::parse("[Settings]\nSide=0\nBases=Yes\nUnitCount=0\n", "").unwrap();
    let (_, mut session, art) =
        cncnet::load_session_with_art_from_inputs(&root, options, &map, Some(&pack)).unwrap();
    let host = &mut session.host;
    let cfg = VisualConfig::compile_for_map(
        "visuals.ini",
        &VisualConfig::read(pack.join("visuals.ini")).unwrap(),
        host.rules(),
        host.symbols(),
        &art.theater,
        &art.biomes,
    )
    .unwrap();
    let mut scene = SceneVisuals::load(cfg, art.source(), host.map().playable_bounds()).unwrap();
    scene.set_map_overlays(art.map_overlays.clone());
    let cached =
        StaticGeometry::with_art(host.terrain(), &art.terrain, &CacheStats::default()).unwrap();
    let index = TerrainIndex::with_art(host.terrain(), &art.terrain).unwrap();
    let renderer = gpu::TestRenderer::new();
    let center = |i: i32| SimFixed::from_bits((i64::from(i) << 32) + (1 << 31));
    let house = HouseId(0);
    let routes = if real {
        &[
            ("HTNK", 105, 223, 112, 223),
            ("FV", 136, 240, 119, 240),
            ("MTNK", 119, 239, 136, 239),
            ("HTNK", 99, 197, 119, 197),
        ][..]
    } else {
        &[
            ("HTNK", 9, 12, 22, 12),
            ("MTNK", 15, 6, 15, 18),
            ("FV", 22, 27, 9, 27),
        ][..]
    };
    let mut moves = Vec::new();
    let mut ids = Vec::new();
    for &(name, x, y, tx, ty) in routes {
        let template = host.symbols().template(name).unwrap();
        host.step(&[Command::Spawn {
            house,
            template,
            position: Position {
                x: center(x),
                y: center(y),
            },
        }])
        .unwrap();
        let id = host
            .sim()
            .entities()
            .find(|&id| {
                host.sim().template(id) == Some(template)
                    && host
                        .sim()
                        .position(id)
                        .is_some_and(|p| p.cell_floor() == CellCoord { x, y })
            })
            .unwrap();
        moves.push(Command::Move {
            house,
            entities: vec![id],
            target: CellCoord { x: tx, y: ty },
            append: false,
        });
        ids.push(id);
    }
    let mut hidden = 0;
    let mut on_deck = 0;
    let record = std::env::var_os("VERA_CROSSING_FRAMES").is_some();
    let mut prev = None;
    let back = [Command::Move {
        house,
        entities: vec![ids[2]],
        target: CellCoord { x: 22, y: 27 },
        append: false,
    }];
    let mut wall = None;
    let mut road = Vec::new();
    let mut remaining = None;
    let mut entering = 0;
    let mut emerging = 0;
    let mut wall_samples = 0;
    let mut open_samples = 0;
    let mut under_bridge = 0;
    let mut shaded = [0; 2];
    let mut returning = false;
    let mut counters = [0usize; 4];
    let anchor = host.symbols().template("Terrain_SectionAnchor").unwrap();
    assert_eq!(
        host.sim()
            .entities()
            .filter(|&id| host.sim().template(id) == Some(anchor))
            .count(),
        host.map().sections().len()
    );
    if real {
        assert_eq!(host.map().sections().len(), 37);
        for y in 222..=224 {
            assert!(
                host.map()
                    .additional_surface_cells_at(CellCoord { x: 107, y })
                    .next()
                    .is_some()
            );
        }
    }
    let focus = std::env::var("VERA_CROSSING_VIEW").ok();
    // Sample actual approaches, not timestamps derived from a particular
    // speed conversion. The loop limit is only a deadline for the slowest route.
    for tick in 0..=370 {
        let turn = !real
            && !returning
            && host
                .sim()
                .position(ids[2])
                .is_some_and(|p| p.x == center(routes[2].3) && p.y == center(routes[2].4));
        returning |= turn;
        host.step(if tick == 4 {
            &moves
        } else if turn {
            &back
        } else {
            &[]
        })
        .unwrap();
        let poses: Vec<_> = ids
            .iter()
            .map(|&id| {
                host.sim().spatial_pose(id).map(|p| {
                    (
                        p.position.cell_floor().x,
                        p.position.cell_floor().y,
                        p.surface_id,
                    )
                })
            })
            .collect();
        let x_in = |i: usize, lo: i32, hi: i32| {
            host.sim().spatial_pose(ids[i]).is_some_and(|p| {
                let x = p.position.x.to_bits();
                ((i64::from(lo) << 32)..(i64::from(hi) << 32)).contains(&x)
            })
        };
        let on_road = real && x_in(2, 122, 123);
        let entering_rear = real && x_in(2, 123, 125);
        let leaving_rear = real && x_in(1, 124, 126);
        let front = real && x_in(1, 131, 133);
        let inset = !real && x_in(2, 17, 19);
        let overlap =
            !real && poses[0].is_some_and(|p| p.2 != 0) && poses[1].is_some_and(|p| p.1 == 12);
        if real {
            for (i, p) in poses.iter().enumerate() {
                let crossing = if matches!(i, 1 | 2) {
                    p.is_none()
                } else {
                    p.is_some_and(|p| p.2 != 0)
                };
                if crossing {
                    counters[i] += 1;
                }
            }
            if tick % 10 == 0 {
                eprintln!("probe {tick} {poses:?}");
            }
            if !(record || tick == 0 || on_road || entering_rear || leaving_rear || front) {
                continue;
            }
        } else {
            let x = host.sim().position(ids[0]).unwrap().x.to_bits();
            if let Some(previous) = prev {
                assert!(x.abs_diff(previous) < 1 << 31, "jump at tick {tick}");
            }
            prev = Some(x);
            if tick % 12 == 0 {
                eprintln!("{tick}: {poses:?}");
            }
            if poses[0].is_some_and(|p| p.2 != 0) {
                on_deck += 1;
            }
            assert_eq!(poses[1].unwrap().2, 0);
            if poses[2].is_none() {
                hidden += 1;
            }
            if !(record || tick == 0 || inset || overlap) {
                continue;
            }
        }
        let frame = host.snapshot();
        scene
            .update_with_terrain(&frame, &[], &[], Some(&index), Some(host))
            .unwrap();
        let shade = |i: usize| {
            scene
                .sprites
                .instances
                .iter()
                .find(|s| s.entity.0 == ids[i].to_wire() && s.primary)
                .unwrap()
                .tint[0]
        };
        if on_road {
            open_samples += 1;
            assert!(
                shade(2) > 0.98,
                "open road shaded before entry: {}",
                shade(2)
            );
        }
        if overlap {
            under_bridge += 1;
            assert!(
                shade(1) < 0.9 && shade(0) > 0.95,
                "bridge above {} below {}",
                shade(0),
                shade(1)
            );
        }
        if inset {
            shaded[usize::from(returning)] += 1;
            assert!(shade(2) < 0.45, "mouth flash at {tick}: {}", shade(2));
        }
        let views = if real {
            &[
                ("field-bridge", 109., 223.5, 106., 1.5, 135),
                ("field-tunnel", 128., 240., 46., 1.4, 245),
                ("field-low", 109.5, 197.5, 42., 1.12, 370),
            ][..]
        } else {
            &[
                ("bridge", 15.5, 12.5, 40., 1.5, 240),
                ("tunnel", 15.5, 27.5, 15., 1.5, 330),
            ][..]
        };
        for &(name, x, y, lift, zoom, end) in views {
            if focus.as_ref().is_some_and(|v| v != name)
                || tick > end
                || (record && name == "tunnel" && tick < 24)
            {
                continue;
            }
            let [width, height] = if real { [840, 490] } else { [760, 440] };
            let camera = Camera {
                center: [(x - y) * 30., (x + y) * 15. - lift],
                zoom,
                size: [width as f32, height as f32],
            };
            let geo = geometry::build_with_sprites_and_hidden(
                &camera,
                &index,
                &cached,
                (&frame, &[], &scene.sprites, scene.hidden_entities()),
                &BTreeSet::new(),
                None,
                &[],
            );
            let cycle = scene.surface_cycle(frame.frame);
            let rgba = renderer.render_cycle(&camera, &cached, &geo, cycle);
            if name == "field-tunnel" {
                // Compare against the same empty road. Require a progressive
                // silhouette on both crossings, including the final handoff.
                if tick == 0 || entering_rear || leaving_rear {
                    let pixels = (90..255)
                        .flat_map(|y| (160..400).map(move |x| (840 * y + x) * 4))
                        .map(|i| &rgba[i..i + 4]);
                    if tick == 0 {
                        road = pixels.map(|p| <[u8; 4]>::try_from(p).unwrap()).collect();
                    } else {
                        let n = pixels.zip(&road).filter(|(a, b)| *a != *b).count();
                        // The image disappears at the back of the arch and
                        // only reappears when the other lane exits the rock.
                        if entering_rear && host.sim().position(ids[2]).unwrap().x >= center(124)
                            || leaving_rear && x_in(1, 125, 126)
                        {
                            assert_eq!(n, 0, "exposed through rock at {tick}");
                        } else if entering_rear {
                            assert!(
                                n > 0 && remaining.is_none_or(|prev| n < prev),
                                "entry {tick}: {remaining:?} -> {n}"
                            );
                            entering += 1;
                        } else {
                            assert!(n > remaining.unwrap(), "exit {tick}: {remaining:?} -> {n}");
                            emerging += 1;
                        }
                        remaining = Some(n);
                    }
                }
                let wall_pixels: Vec<_> = (328..=337)
                    .flat_map(|y| (566..=576).map(move |x| (840 * y + x) * 4))
                    .chain((345..=355).flat_map(|y| (529..=544).map(move |x| (840 * y + x) * 4)))
                    .flat_map(|i| &rgba[i..i + 4])
                    .copied()
                    .collect();
                if tick == 0 {
                    wall = Some(wall_pixels);
                } else if front {
                    wall_samples += 1;
                    assert_eq!(wall.as_ref(), Some(&wall_pixels), "front wall at {tick}");
                }
            }
            capture::png("m9-3", &format!("{name}-{tick:03}"), [width, height], &rgba);
        }
    }
    if real {
        eprintln!("bridge and tunnel ticks {counters:?}");
        for (&id, &(_, _, _, x, y)) in ids.iter().zip(routes) {
            assert_eq!(
                host.sim().position(id).unwrap().cell_floor(),
                CellCoord { x, y }
            );
        }
        assert!(open_samples > 0);
        if focus.as_deref().is_none_or(|view| view == "field-tunnel") {
            assert!(entering >= 9 && emerging >= 8 && wall_samples >= 11);
        }
        assert!(counters[0] > 0 && counters[3] > 0);
        assert_eq!(&counters[1..3], &[40, 40]);
        return;
    }
    assert!(on_deck > 0 && under_bridge > 0);
    assert!(returning && shaded.into_iter().all(|samples| samples >= 5));
    assert_eq!(hidden, 60);
    for (&id, (x, y)) in ids.iter().zip([(22, 12), (15, 18), (22, 27)]) {
        assert_eq!(
            host.sim().position(id).unwrap().cell_floor(),
            CellCoord { x, y }
        );
    }
}

#[test]
#[ignore = "requires installed MIX data and map converter"]
fn retail_skirmish_long_drive() {
    use engine_assets::ArchiveSource;
    use engine_sim::{Command, HouseId};
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let source = crate::app::retail::open_visual_sources(&root).unwrap();
    let mix = source
        .read("multimd.mix", 1024 * 1024 * 1024)
        .unwrap()
        .unwrap();
    let map = engine_assets::mix_archive::MixArchive::from_shared(mix)
        .unwrap()
        .read("xmp03t4.map", 16 * 1024 * 1024)
        .unwrap()
        .unwrap();
    let pack = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    let options = cncnet::parse("[Settings]\nSide=0\nBases=Yes\nUnitCount=0\n", "").unwrap();
    let (_, mut session, _) =
        cncnet::load_session_with_art_from_inputs(&root, options, &map, Some(&pack)).unwrap();
    let host = &mut session.host;
    let house = HouseId(0);
    let template = host.symbols().template("AMCV").unwrap();
    let id = host
        .sim()
        .entities()
        .find(|&id| {
            host.sim().owner(id) == Some(house) && host.sim().template(id) == Some(template)
        })
        .unwrap();
    let start = host.sim().position(id).unwrap().cell_floor();
    let goal = engine_map::CellCoord { x: 85, y: 81 };
    host.start_persistent_recording().unwrap();
    let mut legs = 0;
    let mut pops = 0;
    let mut layers = [0usize; 3];
    eprintln!("Anytown {start:?} -> {goal:?}");
    for tick in 1..=2000 {
        if tick == 1 {
            host.step(&[Command::Move {
                house,
                entities: vec![id],
                target: goal,
                append: false,
            }])
            .unwrap();
        } else {
            host.step(&[]).unwrap();
        }
        let work = host.sim().movement_work();
        if work.zones.queries != [0; 3] || work.zones.deferred > 0 {
            eprintln!("drive frame={tick} stats={:?}", work.zones);
        }
        legs += work.zones.legs;
        pops += work.search_pops;
        for (l, n) in layers.iter_mut().zip(work.zones.expanded) {
            *l += n;
        }
        if host
            .sim()
            .movement_status(id)
            .is_some_and(|s| s.arrivals == 1)
        {
            eprintln!("arrived={tick} legs={legs} expanded={layers:?} pops={pops}");
            assert_eq!(host.sim().position(id).unwrap().cell_floor(), goal);
            assert!(legs > 0 && layers.iter().all(|&n| n != 0));
            let packet = host.snapshot_for(house, None);
            let dir = crate::window::bug_report::write(
                host,
                &crate::Camera {
                    center: [0., 0.],
                    zoom: 1.,
                    size: [640., 480.],
                },
                &std::collections::BTreeSet::from([engine_render_proto::Handle(id.to_wire())]),
                &packet,
                &packet,
                Err("headless navigation replay".into()),
                None,
            )
            .unwrap()
            .path;
            assert_eq!(
                crate::app::bundle::verify(&dir).unwrap().last(),
                Some(&host.sim().state_hash())
            );
            std::fs::remove_dir_all(dir).unwrap();
            return;
        }
    }
    panic!(
        "position={:?} legs={legs} expanded={layers:?} pops={pops}",
        host.sim().position(id)
    );
}
