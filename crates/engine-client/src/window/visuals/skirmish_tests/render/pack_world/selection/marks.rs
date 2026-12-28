// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn promotion_events(w: &mut World) -> Vec<bool> {
    w.visuals
        .animation_pool
        .take_sounds()
        .into_iter()
        .filter(|e| e.name.eq_ignore_ascii_case("Anim_RankRise"))
        .map(|e| e.start)
        .collect()
}

#[test]
#[ignore = "retail skirmish assets and offscreen GPU"]
fn retail_promotion_requires_an_observed_transition_and_follows_once() {
    let mut w = World::alamo();
    let unit = beams::spawn(&mut w, "E2", PLAYER, [5, 4]);
    let member = Handle(unit.to_wire());
    frame_for(&mut w, member);
    assert!(promotion_events(&mut w).is_empty());
    for rank in ["Rank_Veteran", "Rank_Elite"] {
        prepare(&mut w, unit, &[("Rank_Experience", 300)]);
        frame_for(&mut w, member);
        assert!(w.host.sim().has_tag(
            ScopeTarget::Entity(unit),
            w.host.symbols().tag(rank).unwrap()
        ));
        assert_eq!(promotion_events(&mut w), [true], "{rank}");
        frame_for(&mut w, member);
        assert!(promotion_events(&mut w).is_empty(), "same simulation tick");
        let mut sprites = w.visuals.sprites.clone();
        w.visuals
            .apply_flashes(&w.frame, &BTreeSet::new(), false, &mut sprites);
        let base = |s: &crate::sprite::SpriteScene| {
            s.instances
                .iter()
                .find(|s| s.entity == member && s.primary)
                .unwrap()
                .lighting[3]
        };
        assert_eq!(
            base(&sprites) != base(&w.visuals.sprites),
            rank == "Rank_Elite"
        );
        for age in 1..=23 {
            w.host.step(&[]).unwrap();
            frame_for(&mut w, member);
            let events = promotion_events(&mut w);
            if age < 23 {
                assert!(events.is_empty());
            } else {
                assert_eq!(events, [false]);
            }
            if age == 6 {
                let with = w.render_scene();
                let (config, assets) = w.visuals.assets.as_mut().unwrap();
                let index = config
                    .animations
                    .clips
                    .iter()
                    .position(|c| c.name == "Anim_RankRise")
                    .unwrap();
                let expected = assets.resolve_animation(config, index, age).unwrap().frame;
                let instances = &mut w.visuals.sprites.instances;
                let count = instances.len();
                instances
                    .retain(|s| s.entity != member || !std::sync::Arc::ptr_eq(&s.frame, &expected));
                assert_eq!(count - instances.len(), 1, "one overlay");
                let changes = diff(&with, &w.render_scene()).len();
                assert!(
                    changes >= 5,
                    "{rank} badge has only {changes} changed pixels"
                );
                capture::png("promotion", rank, [320, 180], &with);
            }
        }
    }
    w.host.step(&[Command::Despawn { entity: unit }]).unwrap();
    let other = beams::spawn(&mut w, "E2", PLAYER, [5, 4]);
    assert_ne!(unit, other);
    prepare(&mut w, other, &[("Rank_Experience", 600)]);
    frame_for(&mut w, Handle(other.to_wire()));
    assert!(
        promotion_events(&mut w).is_empty(),
        "first sighting of an elite"
    );
}

#[test]
#[ignore = "retail skirmish assets and offscreen GPU"]
fn retail_health_numbers_follow_preference_and_owner() {
    let mut w = World::alamo();
    let unit = beams::spawn(&mut w, "E2", PLAYER, [5, 4]);
    let member = Handle(unit.to_wire());
    frame_for(&mut w, member);
    let d = w
        .visuals
        .config()
        .unwrap()
        .insignia
        .digits
        .as_ref()
        .unwrap();
    let installed = w.visuals.overlay_frame(&d.art, 0).is_some();
    let groups = ControlGroups::default();
    let show = |w: &mut World, health_numbers, chosen, hover| {
        let selected = if chosen {
            BTreeSet::from([member])
        } else {
            BTreeSet::new()
        };
        w.render_focus(
            true,
            Some(Focus {
                selected: &selected,
                hover,
                groups: &groups,
                health_numbers,
            }),
        )
    };
    let hover = Some(member);
    for (name, chosen, h) in [
        ("selected", true, None),
        ("hover", false, hover),
        ("idle", false, None),
    ] {
        let a = show(&mut w, false, chosen, h);
        let b = show(&mut w, true, chosen, h);
        let count = diff(&a, &b).len();
        eprintln!("{name} optional digits={installed} pixels={count}");
        if installed && (chosen || h.is_some()) {
            assert!(count > 20);
            capture::png("health", name, [320, 180], &b);
        } else {
            assert_eq!(count, 0);
        }
    }
    let other = beams::spawn(&mut w, "E2", OPPONENT, [6, 4]);
    let other = Handle(other.to_wire());
    frame_for(&mut w, other);
    let selected = BTreeSet::new();
    let mut remote = |health_numbers| {
        w.render_focus(
            true,
            Some(Focus {
                selected: &selected,
                hover: Some(other),
                groups: &groups,
                health_numbers,
            }),
        )
    };
    assert_eq!(diff(&remote(false), &remote(true)).len(), 0);
}
