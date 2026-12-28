// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! C3Y01MD.MAP, NEWURBAN. See rulesmd.ini:16564–16577,30121–30135,
//! src/cell.cpp:1470–1537 (deck variants), src/infantry.cpp:709–742 and
//! src/map.cpp:4384–4572 (repair via the linked hut).

use super::*;
use crate::sprite::SpriteFrame;
use engine_map::{SurfaceId, SurfaceNode};

mod low;

// Original OverlayDataPack along y=99. Missing overlays still have a linked
// section for repairs. Both cracked tiles and both broken ends are walkable.
const DAMAGED: [Option<u8>; 14] = [
    Some(0),
    Some(0),
    Some(0),
    Some(0),
    Some(5),
    Some(6),
    Some(8),
    None,
    None,
    None,
    Some(7),
    Some(6),
    Some(4),
    Some(0),
];

fn session(entry: &str) -> World {
    let mut w = World::map_view(
        entry,
        "[Settings]\nSide=0\nColor=1\nBases=Yes\nUnitCount=0\nFogOfWar=No\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "AMCV",
        "AMCV_Deploy",
        "GACNST",
        |_| {},
    );
    w.host.enable_presentation();
    w
}

// Classic shroud retains real exploration after each scout leaves. No units
// need to stand on the exposed shoreline when the snapshots are taken.
fn explore(w: &mut World, points: &[CellCoord]) {
    for &at in points {
        let scout = spawn(w, "GHOST", at);
        w.host.step(&[Command::Despawn { entity: scout }]).unwrap();
    }
    observe(w);
}

fn section(w: &World, at: CellCoord) -> SurfaceId {
    w.host
        .map()
        .additional_surface_cells_at(at)
        .next()
        .unwrap_or_else(|| panic!("missing deck at {at:?}"))
        .node
        .surface
}

fn spawn(w: &mut World, name: &str, at: CellCoord) -> EntityId {
    let offset = [at.x - w.anchor.x, at.y - w.anchor.y];
    beams::spawn(w, name, PLAYER, offset)
}

fn observe(w: &mut World) {
    w.frame = w.host.snapshot_for(PLAYER, Some(&w.frame));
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
}

fn check_pixels(
    actual: &SpriteFrame,
    expected: &SpriteFrame,
    ink: usize,
    at: CellCoord,
    label: &str,
) {
    let rect = |f: &SpriteFrame| (f.width, f.height, f.offset_x, f.offset_y);
    assert_eq!(rect(actual), rect(expected), "{label} {at:?}");
    assert!(
        actual.rgba() == expected.rgba(),
        "{label} {at:?} has the wrong artwork"
    );
    let count = actual
        .rgba()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] != 0)
        .count();
    assert_eq!(count, ink, "{label} {at:?}");
}

// Compare only the actual emitted overlay pair. Counting all coloured pixels in
// the viewport would conflate the deck with the water and scenery beneath it.
fn check_overlay(w: &mut World, at: CellCoord, data: Option<u8>, label: &str) {
    let CellCoord { x, y } = at;
    let mut parts = w.visuals.sprites.instances.iter().filter(|part| {
        part.entity == Handle(u64::MAX) && part.position == [x as f32 + 0.5, y as f32 + 0.5, 0.]
    });
    let Some(raw) = data else {
        assert!(
            parts.next().is_none(),
            "{label} drew a closed section at {x},{y}"
        );
        return;
    };
    let shadow = parts
        .next()
        .unwrap_or_else(|| panic!("{label} missing shadow at {x},{y}"));
    let body = parts
        .next()
        .unwrap_or_else(|| panic!("{label} missing deck at {x},{y}"));
    assert!(
        shadow.frame.darken() && body.depth_writer() && parts.next().is_none(),
        "{label} at {x},{y}"
    );

    // Row 3 (y=99) and column 0 (x=88) of the original 4x4 variation table.
    // Only the body uses it. The Y bridge shadow has its own origin.
    let name = if raw < 9 { "BRIDGE1" } else { "BRIDGE2" };
    let variant = match raw {
        0 => [1, 0, 3, 2][x as usize % 4],
        9 => [9, 12, 11, 10][y as usize % 4],
        _ => raw,
    };
    let (cfg, assets) = w.visuals.assets.as_mut().unwrap();
    let (cfg, mut local) = assets.at(cfg, x, y);
    let expected = local
        .resolve_map_overlay(cfg, name, variant)
        .unwrap()
        .unwrap();
    let base = local.resolve_map_overlay(cfg, name, raw).unwrap().unwrap();
    let mut projection = base.shadow.as_deref().unwrap().clone();
    if raw >= 9 {
        projection.offset_x -= 15;
        projection.offset_y += 7;
    }
    let ink = match variant {
        0..=6 | 11 => 4064,
        7 => 3549,
        8 => 5396,
        9 | 10 | 12 => 4063,
        16 => 5618,
        17 => 3693,
        _ => panic!("unverified {name} frame {variant}"),
    };
    check_pixels(&body.frame, &expected.frame, ink, at, label);
    check_pixels(
        &shadow.frame,
        &projection,
        if raw == 16 { 3548 } else { 3600 },
        at,
        label,
    );
}

fn check_span(
    w: &mut World,
    deck: SurfaceId,
    walker: EntityId,
    repaired: bool,
    label: &str,
) -> Vec<u8> {
    for (i, initial) in DAMAGED.into_iter().enumerate() {
        let data = if repaired { Some(0) } else { initial };
        let x = 59 + i as i32;
        assert_eq!(w.frame.fog.as_ref().unwrap().get(x, 99), FogCell::Visible);
        for y in 98..=100 {
            let node = SurfaceNode {
                surface: deck,
                cell: cell(x, y),
            };
            assert_eq!(w.host.map().surface_cell(node).unwrap().height, 4);
            assert_eq!(
                w.host.sim().surface_enabled(node),
                data.is_some(),
                "{label} {node:?}"
            );
            assert_eq!(
                w.host.sim().surface_accepts_move_target(walker, node),
                data.is_some(),
                "{label} {node:?}"
            );
            if (60..=71).contains(&x) {
                let river = w.host.map().cell(node.cell).unwrap();
                assert_eq!(river.land_type, engine_schema::LandType::Water as u8);
                assert_eq!(river.height, 0);
            }
        }
        check_overlay(w, cell(x, 99), data, label);
    }
    capture_view(w, label)
}

fn capture_view(w: &mut World, label: &str) -> Vec<u8> {
    let hash = w.host.sim().state_hash();
    let pixels = w.render_scene();
    capture::png(
        "bridge-retail",
        label,
        w.camera.size.map(|v| v as u32),
        &pixels,
    );
    assert_eq!(hash, w.host.sim().state_hash());
    pixels
}

fn repair(w: &mut World, engineer: EntityId, at: CellCoord) {
    let template = w.host.symbols().template("CABHUT").unwrap();
    let hut = w
        .host
        .sim()
        .entities()
        .find(|&id| {
            w.host.sim().template(id) == Some(template)
                && w.host
                    .sim()
                    .position(id)
                    .is_some_and(|p| p.cell_floor() == at)
        })
        .unwrap_or_else(|| panic!("missing bridge hut at {at:?}"));
    let ability = w.host.symbols().ability("Engineer_RestoreBridge").unwrap();
    assert_eq!(
        w.host.sim().context_cast(PLAYER, engineer, hut),
        Some(ability)
    );
    w.host
        .step(&[Command::RequestAbility {
            house: PLAYER,
            caster: engineer.into(),
            ability,
        }])
        .unwrap();
    observe(w);
    let cast = w.host.sim().cast_sessions(engineer)[0].id;
    w.host
        .step(&[Command::SelectAbilityTarget {
            house: PLAYER,
            caster: engineer.into(),
            cast,
            stage: 0,
            attempt: 0,
            target: AbilityTarget::Entity(hut),
        }])
        .unwrap();
    observe(w);
    // The XMP09DU route includes both walking around the abutment and
    // entering the hut. Motion_Foot covers at most 3.75 cells in 96 ticks.
    for elapsed in 0..=192 {
        let sim = w.host.sim();
        if !sim.is_alive(engineer) {
            eprintln!("bridge hut {at:?} entered after {elapsed} ticks");
            return;
        }
        assert!(
            elapsed < 192 && sim.cast_session(engineer, cast).is_some(),
            "hut {at:?}, tick {elapsed}, engineer {:?}, movement {:?}, ability {:?}",
            sim.position(engineer),
            sim.movement_diagnostics(),
            sim.ability_diagnostics()
        );
        w.host.step(&[]).unwrap();
        observe(w);
    }
}

pub(super) fn reload(w: &mut World) {
    reload_config(w, w.visuals.config().unwrap().clone());
}

fn reload_config(w: &mut World, config: VisualConfig) {
    let hash = w.host.sim().state_hash();
    let root = PathBuf::from(std::env::var_os("VERA_ASSET_ROOT").unwrap());
    let mut source = retail::open_visual_sources(&root).unwrap();
    source
        .mount_pack(&Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack"))
        .unwrap();
    let mut next = SceneVisuals::load(config, &source, w.host.map().playable_bounds()).unwrap();
    next.copy_map_overlays(&w.visuals);
    next.copy_transients(&w.visuals);
    let refused = next
        .update_with_terrain(&w.frame, &[], &[], Some(&w.index), Some(&w.host))
        .unwrap();
    assert_eq!(refused, 0);
    w.visuals = next;
    assert_eq!(hash, w.host.sim().state_hash());
}

fn cross(w: &mut World, deck: SurfaceId, walker: EntityId) {
    let target = cell(73, 99);
    w.host
        .step(&[Command::Move {
            house: PLAYER,
            entities: vec![walker],
            target,
            append: false,
        }])
        .unwrap();
    let mut seen = [false; DAMAGED.len()];
    for _ in 0..400 {
        let pose = w.host.sim().spatial_pose(walker).unwrap();
        let at = pose.position.cell_floor();
        if (59..=72).contains(&at.x) {
            assert!((98..=100).contains(&at.y), "{at:?}");
            assert_eq!(pose.surface_id, deck.0, "{at:?}");
            seen[(at.x - 59) as usize] = true;
        }
        if at == target && w.host.sim().movement_status(walker).unwrap().ready {
            assert_eq!(pose.surface_id, 0);
            assert!(seen.iter().all(|&v| v), "{seen:?}");
            return;
        }
        w.host.step(&[]).unwrap();
    }
    panic!(
        "failed to cross the repaired bridge: {seen:?}, {:?}",
        w.host.sim().spatial_pose(walker)
    );
}

#[test]
#[ignore = "requires installed skirmish assets, map converter and a GPU adapter"]
fn retail_c3y01md_cracked_bridge_repairs_and_reloads() {
    let mut w = World::map_view(
        "c3y01md.map",
        "[Settings]\nSide=0\nColor=1\nBases=Yes\nUnitCount=0\nFogOfWar=Yes\nAIPlayers=1\n[HouseHandicaps]\nMulti2=1\n",
        "AMCV",
        "AMCV_Deploy",
        "GACNST",
        |_| {},
    );
    w.host.enable_presentation();
    w.camera = Camera {
        center: project_cell(66, 99, 2),
        size: [896., 500.],
        zoom: 1.25,
    };
    let deck = section(&w, cell(59, 99));
    // Swimmers keep both banks under live observation from the lower river.
    spawn(&mut w, "GHOST", cell(62, 98));
    spawn(&mut w, "GHOST", cell(69, 98));
    let walker = spawn(&mut w, "E1", cell(58, 99));
    let engineer = spawn(&mut w, "ENGINEER", cell(57, 98));
    observe(&mut w);
    check_span(&mut w, deck, walker, false, "01-damaged");
    repair(&mut w, engineer, cell(56, 97));
    let repaired = check_span(&mut w, deck, walker, true, "02-repaired");
    check_river_shroud(&repaired);
    reload(&mut w);
    let reloaded = check_span(&mut w, deck, walker, true, "03-reloaded");
    assert!(
        repaired == reloaded,
        "visual reload changed the repaired view"
    );
    cross(&mut w, deck, walker);
}

// The foreground quay is four levels above the river. A tile-local blend
// stopped at its straight projected edge, skipping from 44..63 to black.
fn check_river_shroud(pixels: &[u8]) {
    let luma = |x: usize, y: usize| {
        let p = (y * 896 + x) * 4;
        (54 * u32::from(pixels[p]) + 183 * u32::from(pixels[p + 1]) + 19 * u32::from(pixels[p + 2]))
            / 256
    };
    for x in 446usize..=525 {
        let y = 493 - (x - 446) / 2;
        assert!(luma(x, y - 28) > 32, "missing water at {x}");
        assert!(luma(x, y) <= 5, "hard shroud edge at {x},{y}");
        assert_eq!(luma(x, y + 1), 0, "quay exposed at {x}");
        assert!(
            (y - 24..y)
                .filter(|&j| (5..35).contains(&luma(x, j)))
                .count()
                >= 3,
            "short feather at {x}"
        );
    }
    for (x, y) in [(35, 344), (297, 474)] {
        assert!(
            (y - 10..=y + 5).all(|j| luma(x, j) <= 3),
            "detached fog tip at {x},{y}"
        );
    }
}

// XMP09DU has a registered rock on the outer lane of the dry riverbed.
// Removing the high deck may expose it but must never toggle that overlay,
// clear the ground blocker, or prevent the road above it from reopening.
fn check_rock(w: &mut World, deck: SurfaceId, repaired: bool) {
    let label = if repaired {
        "22-rock-restored"
    } else {
        "21-rock-damaged"
    };
    for y in 94..=102 {
        let data = match (repaired, y) {
            (true, _) => Some(9),
            (false, 94) => Some(16),
            (false, 102) => Some(17),
            _ => None,
        };
        for x in 87..=89 {
            let node = SurfaceNode {
                surface: deck,
                cell: cell(x, y),
            };
            assert_eq!(w.frame.fog.as_ref().unwrap().get(x, y), FogCell::Visible);
            assert_eq!(w.host.map().surface_cell(node).unwrap().height, 4);
            assert_eq!(
                w.host.sim().surface_enabled(node),
                data.is_some(),
                "{label} {node:?}"
            );
        }
        check_overlay(w, cell(88, y), data, label);
    }
    let at = cell(89, 98);
    let rock = w.host.map().cell(at).unwrap();
    assert!(rock.blocked);
    assert_eq!(rock.land_type, engine_schema::LandType::Rough as u8);
    let mut body = w.visuals.sprites.instances.iter().filter(|s| {
        s.entity == Handle(u64::MAX) && s.position == [89.5, 98.5, 0.] && !s.frame.darken()
    });
    let actual = body.next().expect("missing rock below deck");
    assert!(body.next().is_none());
    let (cfg, assets) = w.visuals.assets.as_mut().unwrap();
    let (cfg, mut local) = assets.at(cfg, at.x, at.y);
    let expected = local
        .resolve_map_overlay(cfg, "TROCK05", 0)
        .unwrap()
        .unwrap();
    let ink = expected
        .frame
        .rgba()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] != 0)
        .count();
    assert!(ink > 0);
    check_pixels(&actual.frame, &expected.frame, ink, at, label);
    drop(local);
    capture_view(w, label);
}

#[test]
#[ignore = "requires installed skirmish assets, map converter and a GPU adapter"]
fn retail_xmp09du_bridge_repair_preserves_ground_rock_and_directional_shadows() {
    let mut w = session("xmp09du.map");
    w.camera = Camera {
        center: project_cell(88, 98, 2),
        size: [726., 452.],
        zoom: 1.7,
    };
    explore(&mut w, &[cell(88, 93), cell(88, 98), cell(88, 103)]);
    let deck = section(&w, cell(88, 98));
    let hut = cell(91, 92);
    assert!(
        w.host.map().controls().contains(&(hut, deck)),
        "controls {:?}",
        w.host.map().controls()
    );
    check_rock(&mut w, deck, false);
    let engineer = spawn(&mut w, "ENGINEER", cell(88, 93));
    observe(&mut w);
    repair(&mut w, engineer, hut);
    check_rock(&mut w, deck, true);
}
