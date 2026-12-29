// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn m11_scene_drives_only_authorized_computers_and_watches_without_orders() {
    let source = std::fs::read_to_string(scenario_file("ai/roster.ini")).unwrap();
    for watch in [false, true] {
        let mut h = session().host;
        let plan =
            AiPlan::for_scene("scene", &source, h.rules(), h.symbols(), h.houses(), watch).unwrap();
        h.configure_ai(plan).unwrap();
        h.set_spectator(watch.then(|| vec![0, 1, 2])).unwrap();
        h.start_recording().unwrap();
        if watch {
            let order = Command::Despawn {
                entity: entity(&h, "AMCV"),
            };
            assert!(h.step(&[order]).is_err());
            assert_eq!(h.sim().frame(), 1);
            assert_eq!(h.snapshot().observer, None);
            assert!(h.snapshot().fog.is_none());
        }
        for _ in 0..240 {
            h.step(&[]).unwrap();
        }
        let exists = |name: &str| {
            h.sim()
                .entities()
                .any(|id| h.sim().template(id) == h.symbols().template(name))
        };
        assert_eq!(exists("AMCV"), !watch);
        assert_eq!(exists("GACNST"), watch);
        assert!(exists("NACNST") && exists("YACNST"));
        assert_eq!(h.ai_work().exhausted_commanders, 0);
        let replay = h.snapshot_recording().unwrap();
        assert_eq!(
            h.verify(&replay).unwrap().last(),
            Some(&h.sim().state_hash())
        );
    }
}

#[test]
fn m11_roster_resolves_country_rank_alias_and_rejects_invalid_authority() {
    let h = session().host;
    let source = std::fs::read_to_string(scenario_file("ai/roster.ini")).unwrap();
    let seats = |s: &str, slots: &[(u32, Option<u8>)]| {
        AiPlan::for_seats("room", s, h.rules(), h.symbols(), slots, Some(7))
    };
    for side in 0..=10 {
        assert!(
            seats(
                &source,
                &[
                    (0, None),
                    (side, Some(0)),
                    (side, Some(1)),
                    (side, Some(2)),
                    (0, None)
                ]
            )
            .unwrap()
            .is_some()
        );
    }
    assert!(seats(&source, &[(0, None)]).unwrap().is_none());
    assert!(seats(&source, &[(50, Some(0))]).is_err());
    assert!(seats(&source, &[(0, Some(3))]).is_err());
    assert!(
        seats(
            &source.replace("Handicaps=2,1,0", "Handicaps=3,1,0"),
            &[(0, Some(1))]
        )
        .is_err()
    );
    for (key, wrong, watch) in [
        ("Local=1:1,2:1", "Local=0:1", false),
        ("Watch=0:1,1:1,2:1", "Watch=1:1", true),
    ] {
        assert!(
            AiPlan::for_scene(
                "scene",
                &source.replace(key, wrong),
                h.rules(),
                h.symbols(),
                h.houses(),
                watch
            )
            .is_err()
        );
    }
}

#[cfg(feature = "window")]
#[test]
fn m11_observer_canvas_uses_registered_counter() {
    let h = session().host;
    let text = std::fs::read_to_string(scenario_file("watch-layout.ini")).unwrap();
    let compile = |t: &str| crate::ui_canvas::CanvasConfig::compile("watch", t, h.symbols());
    compile(&text).unwrap();
    assert!(compile(&text.replace("Economy_Credits", "NoSuchCounter")).is_err());
}
