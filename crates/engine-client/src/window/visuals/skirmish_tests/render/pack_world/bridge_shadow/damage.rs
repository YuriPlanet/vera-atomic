// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A surviving section uses the lip on the side facing the missing neighbour.
//! Verify real assets, not only the selection indices or the navigation flags.
use super::*;
use std::sync::Arc;

// Read the actual charged section through the same observer view as the game.
fn expect(w: &mut World, x: i32, name: &str, data: u8) {
    let actual = overlay(w, x)
        .unwrap_or_else(|| panic!("absent deck at {x}"))
        .frame
        .clone();
    let (config, assets) = w.visuals.assets.as_mut().unwrap();
    let (config, mut local) = assets.at(config, x, 12);
    let expected = local
        .resolve_map_overlay(config, name, data)
        .unwrap()
        .unwrap();
    assert!(
        Arc::ptr_eq(&actual, &expected.frame) || *actual == *expected.frame,
        "at ({x},12) f{} expected {name}:{data}",
        w.frame.frame
    );
    assert!(actual.writes_depth() && !actual.depth_only);
}

fn state(w: &mut World, data: [Option<u8>; 3]) {
    for (x, value) in (14..=16).zip(data) {
        if let Some(i) = value {
            expect(w, x, "BRIDGE1", i);
        } else {
            assert!(
                overlay(w, x).is_none(),
                "empty space must have no depth writer"
            );
        }
    }
}

fn hit(w: &mut World, delta: i64) {
    let entity = at(w, "Terrain_SectionAnchor", CENTER);
    let command = Command::AddCounter {
        target: ScopeTarget::Entity(entity),
        counter: w.host.symbols().counter("Terrain_SectionDamage").unwrap(),
        delta,
    };
    step(w, &[command]);
}

fn capture_deck(w: &mut World, label: &str) -> Vec<u8> {
    let hash = w.host.sim().state_hash();
    let pixels = w.render_scene();
    capture::png("deck", label, w.camera.size.map(|n| n as u32), &pixels);
    assert_eq!(hash, w.host.sim().state_hash());
    pixels
}

#[test]
#[ignore = "requires installed skirmish assets, map converter and a GPU adapter"]
fn retail_deck_cracks_before_collapse_and_renders_both_torn_ends() {
    let mut w = crossing();
    w.camera.size = [744., 424.];
    w.camera.zoom = 1.75;
    let lookout = beams::spawn(&mut w, "ENGINEER", PLAYER, [0, 2]);
    observe(&mut w);
    for x in 14..=16 {
        assert_eq!(w.frame.fog.as_ref().unwrap().get(x, 12), FogCell::Visible);
    }
    let pristine = [Some(2), Some(3), Some(0)];
    state(&mut w, pristine);
    let ready = capture_deck(&mut w, "01-intact");

    hit(&mut w, 1);
    assert!(intact(&w));
    let cracks = [Some(5), Some(6), Some(4)];
    state(&mut w, cracks);
    let damaged = capture_deck(&mut w, "02-cracked");
    observe(&mut w);
    state(&mut w, cracks);
    hit(&mut w, 1498);
    state(&mut w, cracks);
    assert!(intact(&w));
    hit(&mut w, 1);
    assert!(!intact(&w));
    state(&mut w, [Some(8), None, Some(7)]);
    let broken = capture_deck(&mut w, "03-severed");
    for (label, old, new) in [("cracks", &ready, &damaged), ("gap", &damaged, &broken)] {
        let pixels = old
            .as_chunks::<4>()
            .0
            .iter()
            .zip(new.as_chunks::<4>().0)
            .filter(|(a, b)| a != b)
            .count();
        eprintln!("deck {label} changed_pixels={pixels}");
        assert!(pixels > 300, "{label} must change actual visible pixels");
    }
    repair(&mut w);
    state(&mut w, pristine);
    capture_deck(&mut w, "04-restored");
    // After losing sight, a later hit must not update any of the three pieces.
    step(&mut w, &[Command::Despawn { entity: lookout }]);
    assert_eq!(w.frame.fog.as_ref().unwrap().get(15, 12), FogCell::Fog);
    hit(&mut w, 1);
    state(&mut w, pristine);
    super::super::bridge_retail::reload(&mut w);
    state(&mut w, pristine);
    let returning = beams::spawn(&mut w, "ENGINEER", PLAYER, [0, 2]);
    observe(&mut w);
    state(&mut w, cracks);
    step(&mut w, &[Command::Despawn { entity: returning }]);
    hit(&mut w, 1499);
    assert!(!intact(&w));
    super::super::bridge_retail::reload(&mut w);
    state(&mut w, cracks);
    beams::spawn(&mut w, "ENGINEER", PLAYER, [0, 2]);
    observe(&mut w);
    state(&mut w, [Some(8), None, Some(7)]);
}

#[test]
#[ignore = "requires installed skirmish assets, map converter and a GPU adapter"]
fn retail_low_deck_uses_named_transition_and_torn_edge_images() {
    let mut w = with_deck("LOBRDG01\nFrame=1");
    beams::spawn(&mut w, "ENGINEER", PLAYER, [0, 2]);
    observe(&mut w);
    for x in 14..=16 {
        expect(&mut w, x, "LOBRDG01", 1);
    }
    hit(&mut w, 500);
    for (x, name) in (14..=16).zip(["LOBRDG06", "LOBRDG07", "LOBRDG05"]) {
        expect(&mut w, x, name, 1);
    }
    hit(&mut w, 1000);
    assert!(!intact(&w));
    expect(&mut w, 14, "LOBRDG09", 1);
    assert!(overlay(&w, 15).is_none());
    expect(&mut w, 16, "LOBRDG08", 1);
    repair(&mut w);
    for x in 14..=16 {
        expect(&mut w, x, "LOBRDG01", 1);
    }
}

// Exercise the actual projectile and damage event as well as the exact
// threshold tests above. No damage counter writes enter this command stream.
#[test]
#[ignore = "requires installed skirmish assets, map converter and a GPU adapter"]
fn retail_bridge_shells_crack_then_open_a_gap_and_allow_repair() {
    let mut w = crossing();
    w.camera.size = [836., 460.];
    w.camera.zoom = 1.5;
    let tank = beams::spawn(&mut w, "HTNK", PLAYER, [-4, 0]);
    let controller = at(&w, "Terrain_SectionAnchor", CENTER);
    let counter = w.host.symbols().counter("Terrain_SectionDamage").unwrap();
    let node = w
        .host
        .map()
        .additional_surface_cells_at(CENTER)
        .next()
        .unwrap()
        .node;
    let attack = Command::ForceAttack {
        house: PLAYER,
        entities: vec![tank],
        target: AbilityTarget::Surface(engine_sim::SurfaceTarget {
            node,
            position: w.host.sim().position(controller).unwrap(),
        }),
    };
    observe(&mut w);
    let pristine = [Some(2), Some(3), Some(0)];
    state(&mut w, pristine);
    capture_deck(&mut w, "05-before-shelling");
    let mut first_hit = None;
    for _ in 0..2400 {
        step(&mut w, std::slice::from_ref(&attack));
        let damage = w
            .host
            .sim()
            .counter(ScopeTarget::Entity(controller), counter)
            .unwrap();
        if !intact(&w) {
            assert_eq!(damage, 0);
            break;
        }
        if damage > 0 && first_hit.is_none() {
            first_hit = Some((w.frame.frame, damage));
            state(&mut w, [Some(5), Some(6), Some(4)]);
            capture_deck(&mut w, "06-shell-cracks");
        }
    }
    assert!(
        first_hit.is_some() && !intact(&w),
        "{first_hit:?}, {:?}",
        w.host.sim().diagnostics()
    );
    eprintln!(
        "deck actual HTNK first {first_hit:?}, closed f{}",
        w.frame.frame
    );
    state(&mut w, [Some(8), None, Some(7)]);
    capture_deck(&mut w, "07-shell-gap");
    step(&mut w, &[Command::Despawn { entity: tank }]);
    beams::spawn(&mut w, "GHOST", PLAYER, [0, 2]);
    observe(&mut w);
    repair(&mut w);
    state(&mut w, pristine);
    capture_deck(&mut w, "08-after-shell-repair");
}
