// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! XMP07T4.MAP. See rulesmd.ini:29594–29844, src/overlay.cpp:180–312,
//! src/map.cpp:7286–7530,8178–8398 and src/cell.cpp:1570–1584.

use super::*;

fn inspect(w: &mut World, center: CellCoord, along_x: bool, deck: SurfaceId, piece: Option<u8>) {
    for lane in 0..3 {
        let d = lane - 1;
        let at = if along_x {
            cell(center.x, center.y + d)
        } else {
            cell(center.x + d, center.y)
        };
        let node = SurfaceNode {
            surface: deck,
            cell: at,
        };
        assert_eq!(
            w.frame.fog.as_ref().unwrap().get(at.x, at.y),
            FogCell::Visible,
            "{at:?}"
        );
        assert_eq!(
            w.host.sim().surface_enabled(node),
            piece.is_some(),
            "{node:?}"
        );
        assert_eq!(
            w.host.map().surface_cell(node).unwrap().height,
            w.host.map().cell(center).unwrap().height
        );
        let mut parts = w.visuals.sprites.instances.iter().filter(|s| {
            s.entity == Handle(u64::MAX)
                && s.position[..2] == [at.x as f32 + 0.5, at.y as f32 + 0.5]
        });
        let Some(piece) = piece else {
            assert!(
                parts.next().is_none(),
                "closed low bridge still drawn at {at:?}"
            );
            continue;
        };
        // All shadow frames in these TEM files are clear. LOBRDG24 alone
        // carries its entire picture on the outer lane instead of the middle.
        let (source_lane, ink) = match piece {
            1 => (1, 3008),
            10 => (1, 3005),
            18 => (1, 1813),
            19 => (1, 3636),
            20 => (1, 4848),
            21 => (1, 1903),
            22 => (1, 3335),
            23 => (1, 1957),
            24 => (2, 3592),
            25 => (1, 3713),
            _ => panic!("unverified low bridge picture {piece}"),
        };
        let mut visible =
            parts.filter(|s| s.frame.rgba().as_chunks::<4>().0.iter().any(|p| p[3] != 0));
        // All of these full-width pictures must line up with the centre of
        // the road. Using the source lane shifts TEM 24 by (+30,+15).
        if at != center {
            assert!(
                visible.next().is_none(),
                "unexpected ink at {at:?} for LOBRDG{piece:02}"
            );
            continue;
        }
        let body = visible
            .next()
            .unwrap_or_else(|| panic!("missing LOBRDG{piece:02}:{source_lane} at {at:?}"));
        assert!(
            body.depth_writer() && !body.frame.darken() && visible.next().is_none(),
            "{at:?}"
        );
        let name = format!("LOBRDG{piece:02}");
        let (cfg, assets) = w.visuals.assets.as_mut().unwrap();
        let (cfg, mut assets) = assets.at(cfg, at.x, at.y);
        let expected = assets
            .resolve_map_overlay(cfg, &name, source_lane)
            .unwrap()
            .unwrap();
        check_pixels(&body.frame, &expected.frame, ink, at, &name);
    }
}

fn horizontal(w: &mut World, repaired: bool) {
    let deck = section(w, cell(80, 93));
    assert!(w.host.map().controls().contains(&(cell(79, 91), deck)));
    for x in 80..=94 {
        let piece = match x {
            80 => Some(if repaired { 21 } else { 22 }),
            94 => Some(if repaired { 19 } else { 20 }),
            _ => repaired.then_some(1),
        };
        inspect(w, cell(x, 93), true, deck, piece);
    }
    w.camera = Camera {
        center: project_cell(87, 93, w.index.height(87, 93)),
        size: [802., 442.],
        zoom: 1.375,
    };
    capture_view(
        w,
        if repaired {
            "12-x-restored"
        } else {
            "11-x-damaged"
        },
    );
}

fn vertical(w: &mut World, repaired: bool) {
    let deck = section(w, cell(64, 103));
    assert!(w.host.map().controls().contains(&(cell(62, 102), deck)));
    for y in 103..=113 {
        let piece = match y {
            103 => Some(if repaired { 23 } else { 24 }),
            112 if !repaired => Some(18),
            113 => Some(25),
            _ => repaired.then_some(10),
        };
        inspect(w, cell(64, y), false, deck, piece);
    }
    w.camera = Camera {
        center: project_cell(64, 108, w.index.height(64, 108)),
        size: [740., 416.],
        zoom: 1.5,
    };
    capture_view(
        w,
        if repaired {
            "14-y-restored"
        } else {
            "13-y-damaged"
        },
    );
}

// TEM stores the full span in lane two, SNO in lane one. A single strip
// stretched across an asset boundary must never lose or double its body.
fn mixed_head(w: &mut World) {
    let original = w.visuals.config().unwrap().clone();
    let center = cell(64, 103);
    let text = VisualConfig::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios/skirmish-pack/visuals.ini"),
    )
    .unwrap();
    for (snow, lane, ink) in [(cell(65, 103), 2, 3592), (center, 1, 3659)] {
        let cfg = VisualConfig::compile_for_map(
            "visuals.ini",
            &text,
            w.host.rules(),
            w.host.symbols(),
            "TEMPERATE",
            &[(snow, "SNOW".to_owned())].into(),
        )
        .unwrap();
        reload_config(w, cfg);
        let mut bodies = w.visuals.sprites.instances.iter().filter(|s| {
            s.entity == Handle(u64::MAX)
                && s.position[..2] == [64.5, 103.5]
                && !s.frame.darken()
                && s.frame.rgba().as_chunks::<4>().0.iter().any(|p| p[3] != 0)
        });
        let body = bodies
            .next()
            .unwrap_or_else(|| panic!("missing bridge head with snow at {snow:?}"));
        assert!(
            bodies.next().is_none(),
            "duplicate bridge head with snow at {snow:?}"
        );
        let (cfg, assets) = w.visuals.assets.as_mut().unwrap();
        let (cfg, mut assets) = assets.at(cfg, center.x, center.y);
        let expected = assets
            .resolve_map_overlay(cfg, "LOBRDG24", lane)
            .unwrap()
            .unwrap();
        check_pixels(&body.frame, &expected.frame, ink, center, "LOBRDG24");
    }
    reload_config(w, original);
}

#[test]
#[ignore = "requires installed skirmish assets, map converter and a GPU adapter"]
fn retail_xmp07t4_low_bridge_ends_and_repairs_are_lane_specific() {
    let mut w = session("xmp07t4.map");
    explore(
        &mut w,
        &[
            cell(79, 93),
            cell(87, 93),
            cell(95, 93),
            cell(64, 102),
            cell(64, 108),
            cell(64, 114),
        ],
    );
    horizontal(&mut w, false);
    let engineer = spawn(&mut w, "ENGINEER", cell(79, 93));
    observe(&mut w);
    repair(&mut w, engineer, cell(79, 91));
    horizontal(&mut w, true);
    // The other low bridge must still be down, including the head stored on lane two.
    vertical(&mut w, false);
    mixed_head(&mut w);
    let engineer = spawn(&mut w, "ENGINEER", cell(64, 102));
    observe(&mut w);
    repair(&mut w, engineer, cell(62, 102));
    vertical(&mut w, true);
}
