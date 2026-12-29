// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! rulesmd.ini ORCA/BEAG/SHAD, artmd.ini SHAD and extenginerules.ini HeightShadowScaling.
//! Compare src/aircraft.cpp::Draw_It and src/fly.cpp::Shadow_Point with
//! src/unit.cpp::Unit_Draw_Voxel and src/techno.cpp::Techno_Draw_Voxel_Shadow.
//! Use the near lane on the three-cell deck. In the middle lane the next
//! section's opaque parapet physically occludes the river directly below.
use super::*;

mod damage;
use engine_render_proto::{Entity, Layer};

const CENTER: CellCoord = cell(15, 12);
const LANE: i32 = CENTER.y + 1;
const DECK: f32 = 4. * 13. / 32.;

fn crossing() -> World {
    with_deck("BRIDGE1")
}

fn with_deck(image: &str) -> World {
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let pack = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack");
    // Use the working bridge and both control huts from the map example.
    // Flood the central spans, leaving dry ground under the west end for takeoff.
    let map = std::fs::read_to_string(pack.join("examples/crossings.amap"))
        .unwrap()
        .replace("\r\n", "\n")
        .replace("Image=BRIDGE1", &format!("Image={image}"))
        .replace(
            "Rect=13,0,6,19\nTile=Temperate.Rough\nLandType=Clear",
            "Rect=14,11,3,3\nTile=Temperate.Water\nSubtile=0\nLandType=Water",
        );
    let mut config = cncnet::parse(
        "[Settings]\nSide=0\nColor=1\nBases=Yes\nUnitCount=0\nFogOfWar=Yes\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "",
    )
    .unwrap();
    for p in &mut config.players {
        p.start = Some(p.slot);
    }
    config.switches.push(("crates".into(), false));
    let (_, session, art) =
        cncnet::load_session_with_art_from_inputs(&root, config, map.as_bytes(), Some(&pack))
            .unwrap();
    let mut host = session.host;
    assert_eq!(
        host.map().cell(CENTER).unwrap().land_type,
        engine_schema::LandType::Water as u8
    );
    host.enable_presentation();
    let yard = Handle(one(&host, PLAYER, "AMCV").to_wire());
    let frame = host.snapshot_for(PLAYER, None);
    let index = TerrainIndex::with_art(host.terrain(), &art.terrain).unwrap();
    let cfg = VisualConfig::compile_for_map(
        "visuals.ini",
        &VisualConfig::read(pack.join("visuals.ini")).unwrap(),
        host.rules(),
        host.symbols(),
        &art.theater,
        &art.biomes,
    )
    .unwrap();
    let mut visuals = SceneVisuals::load(cfg, art.source(), host.map().playable_bounds()).unwrap();
    visuals.set_map_overlays(art.map_overlays.clone());
    let terrain =
        StaticGeometry::with_art(host.terrain(), &art.terrain, &CacheStats::default()).unwrap();
    let lighting = SceneLighting::from_map(visuals.config(), art.lighting);
    World {
        gpu: crate::gpu::TestRenderer::new(),
        host,
        frame,
        yard,
        anchor: CENTER,
        visuals,
        index,
        terrain,
        lighting,
        camera: Camera {
            center: project_cell(CENTER.x, CENTER.y, 4),
            size: [448., 512.],
            zoom: 1.,
        },
        vxl_fxaa: crate::geometry::DEFAULT_VXL_FXAA,
    }
}

fn at(w: &World, name: &str, location: CellCoord) -> EntityId {
    let template = w.host.symbols().template(name).unwrap();
    w.host
        .sim()
        .entities()
        .find(|&id| {
            w.host.sim().template(id) == Some(template)
                && w.host
                    .sim()
                    .position(id)
                    .is_some_and(|p| p.cell_floor() == location)
        })
        .unwrap_or_else(|| panic!("missing {name} at {location:?}"))
}

fn observe(w: &mut World) -> RenderFramePacket {
    let next = w.host.snapshot_for(PLAYER, Some(&w.frame));
    let prior = std::mem::replace(&mut w.frame, next);
    let refused = w
        .visuals
        .update_with_terrain(
            &w.frame,
            &w.frame.transient_fx.cues,
            &[],
            Some(&w.index),
            Some(&w.host),
        )
        .unwrap();
    assert_eq!(refused, 0, "frame {}", w.frame.frame);
    prior
}

fn step(w: &mut World, commands: &[Command]) -> RenderFramePacket {
    w.host.step(commands).unwrap();
    observe(w)
}

fn break_span(w: &mut World) {
    // The trusted fixture only supplies the section's damage threshold.
    // Terrain_CloseSection changes the real map link and resets the counter.
    let damage = Command::AddCounter {
        target: ScopeTarget::Entity(at(w, "Terrain_SectionAnchor", CENTER)),
        counter: w.host.symbols().counter("Terrain_SectionDamage").unwrap(),
        delta: 1500,
    };
    step(w, &[damage]);
    assert!(!intact(w));
}

fn intact(w: &World) -> bool {
    let deck = w
        .host
        .map()
        .additional_surface_cells_at(CENTER)
        .next()
        .unwrap();
    assert_eq!(deck.terrain.height, 4);
    w.host.sim().surface_enabled(deck.node)
}

fn repair(w: &mut World) {
    let hut = at(w, "CABHUT", cell(9, 13));
    let engineer = beams::spawn(w, "ENGINEER", PLAYER, [-7, 1]);
    observe(w);
    let ability = w.host.symbols().ability("Engineer_RestoreBridge").unwrap();
    assert_eq!(
        w.host.sim().context_cast(PLAYER, engineer, hut),
        Some(ability)
    );
    step(
        w,
        &[Command::RequestAbility {
            house: PLAYER,
            caster: engineer.into(),
            ability,
        }],
    );
    let cast = w.host.sim().cast_sessions(engineer)[0].id;
    step(
        w,
        &[Command::SelectAbilityTarget {
            house: PLAYER,
            caster: engineer.into(),
            cast,
            stage: 0,
            attempt: 0,
            target: AbilityTarget::Entity(hut),
        }],
    );
    for _ in 0..64 {
        if !w.host.sim().is_alive(engineer) {
            break;
        }
        step(w, &[]);
    }
    assert!(!w.host.sim().is_alive(engineer) && intact(w));
}

fn actor(frame: &RenderFramePacket, plane: Handle) -> Entity {
    *frame
        .entities
        .iter()
        .find(|e| e.handle == plane && e.identity.identified())
        .unwrap()
}

fn overlay(w: &World, x: i32) -> Option<&sprite::SpriteInstance> {
    w.visuals.sprites.instances.iter().find(|s| {
        s.entity == Handle(u64::MAX) && s.depth_writer() && s.position == [x as f32 + 0.5, 12.5, 0.]
    })
}

// Only the real projected mask is removed in the control render. Count darkened
// pixels at the two possible elevations, and intersect the deck sample with
// opaque BRIDGE1 texels so an empty projection over the river cannot pass.
fn pixels(w: &mut World, plane: Handle, on_deck: bool, zoom: f32, label: &str) -> usize {
    let before = w.host.sim().state_hash();
    let e = actor(&w.frame, plane);
    assert_eq!(e.layer, Layer::Air);
    let [x, y, z] = [e.x, e.y, e.z].map(|v| (v as f64 / crate::Q32) as f32);
    let cx = x.floor() as i32;
    assert_eq!(
        w.frame.fog.as_ref().unwrap().get(cx, y.floor() as i32),
        FogCell::Visible
    );
    let all = &w.visuals.sprites.instances;
    assert!(
        all.iter()
            .any(|s| s.entity == plane && s.primary && s.frame.voxel)
    );
    let mut masks = all
        .iter()
        .enumerate()
        .filter(|(_, s)| s.entity == plane && s.frame.projected_shadow());
    let (index, mask) = masks.next().expect("real aircraft shadow");
    assert!(masks.next().is_none() && mask.pick_through && !mask.pickable && !mask.ignore_fog);
    let receiver = if on_deck { DECK } else { 0. };
    assert_eq!(mask.position[2], receiver, "{label}");
    assert!((mask.position[0] - x).abs() < 0.0001 && (mask.position[1] - y).abs() < 0.0001);
    let opacity = mask.opacity;
    w.camera.center = project(x, y, z * 0.5);
    w.camera.zoom = zoom;
    let rgba = w.render_scene();
    w.visuals.sprites.instances[index].opacity = 0.;
    let bare = w.render_scene();
    w.visuals.sprites.instances[index].opacity = opacity;
    // Reading rgba() first would materialize a deferred VXL on the CPU
    // before the adapter can request its normal voxel pass.
    let area = w.visuals.sprites.instances[index]
        .frame
        .rgba()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] != 0)
        .count();
    assert!(area > 0);
    assert_eq!(before, w.host.sim().state_hash());
    let [width, height] = w.camera.size.map(|n| n as u32);
    capture::png("bridge-shadow", label, [width, height], &rgba);
    capture::png(
        "bridge-shadow",
        &format!("{label}-bare"),
        [width, height],
        &bare,
    );
    let bridge = overlay(w, cx);
    assert_eq!(bridge.is_some(), on_deck || z < DECK);
    let [sx, sy] = project(x, y, receiver);
    let other = project(x, y, DECK - receiver)[1];
    let mut dark = 0;
    let mut wrong = 0;
    let mut road = 0;
    for (i, (a, b)) in rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(bare.as_chunks::<4>().0)
        .enumerate()
    {
        if a == b {
            continue;
        }
        let p = w.camera.world([
            (i % width as usize) as f32 + 0.5,
            (i / width as usize) as f32 + 0.5,
        ]);
        if (p[0] - sx).abs() > 28. {
            continue;
        }
        if (p[1] - other).abs() < 21. {
            wrong += 1;
        }
        if (p[1] - sy).abs() < 21. && a[..3].iter().zip(b).any(|(a, b)| a < b) {
            dark += 1;
            if bridge.is_some_and(|s| s.static_pixel(p, w.index.depth_mode()).is_some()) {
                road += 1;
            }
        }
    }
    eprintln!(
        "bridge-shadow {label} f{} zoom {zoom} z {z} receiver {receiver} area {area} dark {dark} road {road} wrong {wrong}",
        w.frame.frame
    );
    assert!(
        dark > 12 && wrong == 0,
        "{label} dark={dark}, wrong={wrong}"
    );
    if on_deck {
        assert!(road > 12, "{label}: no shadow over the actual bridge image");
    }
    area
}

fn moving_sample(w: &mut World, prior: &RenderFramePacket, plane: Handle, label: &str) {
    let now = actor(&w.frame, plane);
    let hash = w.host.sim().state_hash();
    let (display, mut scene, snapped) = crate::presentation::timing::interpolate_for_display(
        prior,
        &w.frame,
        &w.visuals.sprites,
        0.5,
    );
    let mid = actor(&display, plane);
    assert!(actor(prior, plane).x < mid.x && mid.x < now.x && !snapped.contains(&plane));
    w.visuals
        .reanchor_air_shadows(&mut scene, &w.index, Some((&w.host, &display)));
    w.visuals
        .interpolate_facing_with_snaps(&mut scene, 0.5, &snapped)
        .unwrap();
    let saved = std::mem::replace(&mut w.frame, display);
    std::mem::swap(&mut w.visuals.sprites, &mut scene);
    let on_deck = mid.x >> 32 != 15 || intact(w);
    pixels(w, plane, on_deck, 1.25, label);
    w.frame = saved;
    w.visuals.sprites = scene;
    assert_eq!(hash, w.host.sim().state_hash());
}

// With damage limited to one section, the same moving plane must reacquire
// the neighboring receiver without a change of heading or a new command.
fn cross_gap(w: &mut World, plane: Handle) {
    for _ in 0..128 {
        let prior = step(w, &[]);
        let now = actor(&w.frame, plane);
        if now.x >> 32 == 16 {
            assert_eq!(actor(&prior, plane).x >> 32, 15);
            assert!(!intact(w));
            moving_sample(w, &prior, plane, "ORCA-gap");
            pixels(w, plane, true, 1.375, "ORCA-next");
            return;
        }
    }
    panic!("aircraft did not leave the broken span");
}

fn crossing_sample(w: &mut World, name: &str) -> (EntityId, usize) {
    let id = beams::spawn(w, name, PLAYER, [-2, LANE - CENTER.y]);
    let plane = Handle(id.to_wire());
    observe(w);
    let command = Command::Move {
        house: PLAYER,
        entities: vec![id],
        target: cell(22, LANE),
        append: false,
    };
    for tick in 0..192 {
        let prior = step(
            w,
            if tick == 0 {
                std::slice::from_ref(&command)
            } else {
                &[]
            },
        );
        let now = actor(&w.frame, plane);
        if now.x < (15 << 32) + (3 << 29) {
            continue;
        }
        assert_eq!((now.x >> 32, now.y >> 32), (15, i64::from(LANE)));
        assert!(intact(w));
        moving_sample(w, &prior, plane, &format!("{name}-moving"));
        let area = pixels(w, plane, true, 1.5, &format!("{name}-deck"));
        return (id, area);
    }
    panic!("{name} did not reach the middle span");
}

// Lift from the west, where the foreground is low. The aircraft must
// still be beneath an intact section when sampled.
fn underpass(w: &mut World) {
    let bank = cell(13, LANE);
    assert_eq!(w.index.height(bank.x + 2, bank.y + 2), 0);
    assert!(
        w.host
            .map()
            .additional_surface_cells_at(bank)
            .any(|deck| deck.terrain.height == 4 && w.host.sim().surface_enabled(deck.node))
    );
    let id = beams::spawn(w, "SHAD", PLAYER, [bank.x - CENTER.x, bank.y - CENTER.y]);
    let plane = Handle(id.to_wire());
    observe(w);
    let launch = Command::Move {
        house: PLAYER,
        entities: vec![id],
        target: cell(bank.x + 4, bank.y),
        append: false,
    };
    step(w, &[launch]);
    for _ in 0..48 {
        let e = actor(&w.frame, plane);
        if e.layer == Layer::Air && e.z >= 3 << 30 {
            assert_eq!(
                (e.x >> 32, e.y >> 32),
                (i64::from(bank.x), i64::from(bank.y))
            );
            assert!(e.z < engine_math::terrain_level_z(4).to_bits());
            pixels(w, plane, false, 1.75, "SHAD-below");
            step(w, &[Command::Despawn { entity: id }]);
            return;
        }
        step(w, &[]);
    }
    panic!("no bank takeoff under the west lane");
}

fn hidden_deck(w: &mut World, plane: Handle) -> Vec<[u8; 4]> {
    assert_eq!(w.frame.fog.as_ref().unwrap().get(15, 12), FogCell::Fog);
    assert!(w.frame.entities.iter().all(|e| e.handle != plane));
    assert!(
        w.visuals
            .sprites
            .instances
            .iter()
            .all(|s| s.entity != plane)
    );
    w.camera.center = project_cell(15, 12, 4);
    w.camera.zoom = 1.;
    let rgba = w.render_scene();
    let bridge = overlay(w, 15).expect("remember the last observed span");
    let [x, y] = w.camera.center;
    let mut colors = vec![];
    for dy in -10..10 {
        for dx in -10..10 {
            let p = [x + dx as f32 + 0.5, y + dy as f32 + 0.5];
            if bridge.static_pixel(p, w.index.depth_mode()).is_some() {
                let [sx, sy] = w.camera.screen(p);
                colors.push(
                    rgba.as_chunks::<4>().0[sy as usize * w.camera.size[0] as usize + sx as usize],
                );
            }
        }
    }
    assert!(colors.len() > 12 && colors.iter().any(|p| p[..3] != [0; 3]));
    colors
}

#[test]
#[ignore = "requires installed skirmish assets, map converter and a GPU adapter"]
fn retail_skirmish_flying_shadows_over_visible_broken_and_restored_bridge() {
    let mut w = crossing();
    underpass(&mut w);
    let (orca, deck_area) = crossing_sample(&mut w, "ORCA");
    break_span(&mut w);
    let plane = Handle(orca.to_wire());
    assert_eq!(actor(&w.frame, plane).x >> 32, 15);
    let river_area = pixels(&mut w, plane, false, 1.5, "ORCA-broken");
    assert!(
        river_area < deck_area,
        "more clearance must shrink the mask"
    );
    cross_gap(&mut w, plane);
    step(&mut w, &[Command::Despawn { entity: orca }]);
    repair(&mut w);
    let (eagle, _) = crossing_sample(&mut w, "BEAG");
    step(&mut w, &[Command::Despawn { entity: eagle }]);

    // Remove live sight and cross again with a foreign aircraft. Neither
    // its mask nor damage to the section can update the observer's picture.
    let foreign = beams::spawn(&mut w, "ORCA", OPPONENT, [0, 0]);
    observe(&mut w);
    let plane = Handle(foreign.to_wire());
    let last_seen = hidden_deck(&mut w, plane);
    break_span(&mut w);
    assert_eq!(w.host.sim().position(foreign).unwrap().cell_floor(), CENTER);
    assert_eq!(last_seen, hidden_deck(&mut w, plane));
}
