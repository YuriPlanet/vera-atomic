// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn selecting_flashes_only_new_owned_parts_with_a_fixed_tick_clock() {
    let (host, mut scene, _) = fixture_with(
        RULES,
        "[TacticalFeedback]\nSelectionFlashTicks=15\n[Visual:Cart]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n[Visual:Depot]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\n",
    );
    let mut frame = host.snapshot_for(LOCAL_HOUSE, None);
    scene
        .update_with_terrain(&frame, &[], &[], None, Some(&host))
        .unwrap();
    let local = Handle(id(&host, "Cart", 0).to_wire());
    let enemy = Handle(id(&host, "Depot", 1).to_wire());
    let both = BTreeSet::from([local, enemy]);
    let now = frame.frame;
    let mut pass = |age, enabled, selected: &BTreeSet<Handle>| {
        frame.frame = now + age;
        let mut sprites = scene.sprites.clone();
        scene.flashes.observe(&frame);
        scene.apply_flashes(&frame, selected, enabled, &mut sprites);
        let mut lit = 0;
        for (orig, new) in scene.sprites.instances.iter().zip(&sprites.instances) {
            if orig.lighting != new.lighting {
                assert_eq!(orig.entity, local);
                assert!(!orig.frame.darken());
                assert_eq!(new.lighting[3], 2.0);
                lit += 1;
            }
        }
        lit
    };
    assert_eq!(pass(0, false, &both), 0);
    let n = pass(0, true, &both);
    assert!(n > 0);
    assert_eq!(pass(0, true, &both), n);
    assert_eq!(pass(2, true, &both), 0);
    assert_eq!(pass(4, true, &both), n);
    assert_eq!(pass(13, true, &both), n);
    assert_eq!(pass(15, true, &both), 0);
    assert_eq!(pass(16, true, &both), 0);
    assert_eq!(pass(17, true, &BTreeSet::new()), 0);
    assert_eq!(pass(18, true, &both), n);
}

#[test]
fn inspected_foreign_circle_requires_an_explicit_policy_identity_and_visible_site() {
    let (host, scene, camera) = fixture_with(
        RULES,
        "[TacticalFeedback]\nRangeVisibility=All\nRangeDisabledTag=Rank\nRange.Cart=1,Pulse,Select\nRange.Depot=2,Sweep,Select,Place",
    );
    let mut frame = host.snapshot_for(LOCAL_HOUSE, None);
    let groups = ControlGroups::default();
    let terrain = TerrainIndex::new(host.terrain());
    let other = Handle(id(&host, "Depot", 1).to_wire());
    let cart = Handle(id(&host, "Cart", 0).to_wire());
    let key = frame
        .entities
        .iter()
        .find(|e| e.handle == other)
        .unwrap()
        .observed_key();
    let draw = |frame: &RenderFramePacket, selected: BTreeSet<Handle>, examined, preview| {
        let mut geo = Geometry::empty(&scene.sprites);
        hud(&scene, frame, &groups).append_ranges(
            &mut geo,
            (&camera, &terrain),
            &selected,
            false,
            preview,
            crate::window::controls::tactical::RangeContext {
                config: scene.config().unwrap(),
                sim: host.sim(),
                examined,
            },
        );
        geo.vertices.len()
    };
    assert_eq!(draw(&frame, BTreeSet::from([other]), None, None), 0);
    assert!(draw(&frame, BTreeSet::new(), Some(key), None) > 0);
    assert_eq!(
        draw(&frame, BTreeSet::from([cart]), Some(key), None),
        0,
        "disabled by tag"
    );
    assert_eq!(
        draw(&frame, BTreeSet::new(), None, Some((other, [2.5, 2.5]))),
        0
    );
    let mut stale = key;
    stale.template_id += 1;
    assert_eq!(draw(&frame, BTreeSet::new(), Some(stale), None), 0);
    hide(&mut frame, 1, 1);
    assert_eq!(draw(&frame, BTreeSet::new(), Some(key), None), 0);
}

#[test]
fn placement_shows_all_nearest_own_sites_in_the_same_cell_distance_band() {
    let (mut host, scene, camera) = fixture_with(
        RULES,
        "[TacticalFeedback]\nRange.Depot=1,Sweep,Place\nRange.Cart=1,Pulse,Select",
    );
    let plan = Handle(id(&host, "Depot", 0).to_wire());
    let template = host.symbols().template("Depot").unwrap();
    let at = |cell: i64| SimFixed::from_bits((cell << 32) + (1 << 31));
    // Relative to (4,4) these are 3, 2, sqrt(5), and 1 cells away.
    let commands = [(1, 4), (2, 4), (6, 5), (4, 5)].map(|(x, y)| Command::Spawn {
        template,
        position: Position { x: at(x), y: at(y) },
        house: LOCAL_HOUSE,
    });
    host.step(&commands).unwrap();
    let mut frame = host.snapshot_for(LOCAL_HOUSE, None);
    frame
        .entities
        .iter_mut()
        .find(|e| e.handle == plan)
        .unwrap()
        .blueprint_pending = true;
    let groups = ControlGroups::default();
    let terrain = TerrainIndex::new(host.terrain());
    let count = |frame: &RenderFramePacket| {
        let mut geo = Geometry::empty(&scene.sprites);
        hud(&scene, frame, &groups).append_ranges(
            &mut geo,
            (&camera, &terrain),
            &BTreeSet::new(),
            false,
            Some((plan, [4.5, 4.5])),
            crate::window::controls::tactical::RangeContext {
                config: scene.config().unwrap(),
                sim: host.sim(),
                examined: None,
            },
        );
        geo.vertices.len()
    };
    let near = count(&frame);
    hide(&mut frame, 4, 5);
    let tied = count(&frame);
    frame.entities.retain(|e| crate::entity_xy(e)[0] < 6.);
    assert_eq!(count(&frame), near);
    frame.entities.retain(|e| crate::entity_xy(e) != [2.5, 4.5]);
    let alone = count(&frame);
    assert!(alone > 0);
    assert_eq!(near, 2 * alone);
    assert_eq!(tied, 3 * alone);
}

#[test]
fn invalid_feedback_requires_a_motion_clip_and_resolved_tags() {
    let rules = compile_ini("r", RULES).unwrap();
    for block in [
        "[Visual:Cart]\nKind=SHP\nImage=practice.shp\nPalette=practice.pal\nAirborneMotion=yes",
        "[TacticalFeedback]\nSelectionFlashTicks=601",
        "[TacticalFeedback]\nRangeVisibility=yes",
        "[TacticalFeedback]\nRangeDisabledTag=Unknown",
    ] {
        assert!(
            VisualConfig::compile("v", block, &rules.rules, &rules.symbols).is_err(),
            "{block}"
        );
    }
}
