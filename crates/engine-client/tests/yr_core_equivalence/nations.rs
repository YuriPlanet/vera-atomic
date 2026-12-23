// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn fixture(sim: &mut Sim, s: &Symbols, kind: &str, x: i32, y: i32) -> EntityId {
    sim.step(&[spawn(s, PLAYER, kind, x, y)]).unwrap();
    let id = unit(sim, s, kind);
    if sim.is_blueprint_pending(id) == Some(true) {
        place(sim, s, id, x, y)
    }
    id
}

#[test]
fn national_orders_share_one_admission_with_captured_factories_and_the_test_side() {
    for side in 0..=10 {
        let (mut sim, s) = economy(side, 50000, &[]);
        let base = fixture(&mut sim, &s, "AMCV", 11, 11);
        request(&mut sim, &s, base, "Deploy");
        let yard = unit(&sim, &s, "GACNST");
        let soviet = fixture(&mut sim, &s, "SMCV", 39, 11);
        request(&mut sim, &s, soviet, "DeploySoviet");
        fixture(&mut sim, &s, "GAPOWR", 15, 10);
        fixture(&mut sim, &s, "GAREFN", 10, 15);
        let allied = fixture(&mut sim, &s, "GAPILE", 5, 10);
        let armory = fixture(&mut sim, &s, "GAWEAP", 10, 5);
        let rival = fixture(&mut sim, &s, "NAHAND", 35, 10);
        let heavy = fixture(&mut sim, &s, "NAWEAP", 38, 5);
        let air = fixture(
            &mut sim,
            &s,
            if side == 0 { "AMRADR" } else { "GAAIRC" },
            15,
            15,
        );
        fixture(&mut sim, &s, "NARADR", 43, 10);
        fixture(&mut sim, &s, "NANRCT", 38, 15);
        tick(&mut sim, 5);
        for (host, skill, ordinary) in [
            (yard, "BuildAMRADR", side == 0),
            (yard, "BuildGAAIRC", side != 0),
            (air, "TrainBEAG", side == 1),
            (air, "TrainORCA", side != 1),
            (yard, "BuildGTGCAN", side == 2),
            (armory, "TrainTNKD", side == 3),
            (allied, "TrainSNIPE", side == 4),
            (heavy, "TrainDTRUCK", side == 5),
            (rival, "TrainDESO", side == 6),
            (rival, "TrainTERROR", side == 7),
            (heavy, "TrainTTNK", side == 8),
            (allied, "TrainYADOG", side == 9),
            (rival, "TrainYDOG", side == 9),
            (rival, "TrainADOG", false), // even the test house must use the correct producer
        ] {
            let admit = sim
                .observe_production_denial(PLAYER, host, s.ability(skill).unwrap(), &mut 65536)
                .unwrap();
            let expected = ordinary || (side == 10 && skill != "TrainADOG");
            assert_eq!(admit.is_none(), expected, "{side} {skill} {admit:?}");
            if !expected {
                let before = funds(&sim, &s);
                request(&mut sim, &s, host, skill);
                assert!(sim.production_queue(host).is_empty(), "{side} {skill}");
                assert_eq!(funds(&sim, &s), before);
            }
        }
        let (host, product) = match side {
            0 | 1 => (air, if side == 0 { "ORCA" } else { "BEAG" }),
            2 => (allied, "GGI"),
            3 => (armory, "TNKD"),
            4 => (allied, "SNIPE"),
            5 => (heavy, "DTRUCK"),
            6 => (rival, "DESO"),
            7 => (rival, "TERROR"),
            8 => (heavy, "TTNK"),
            9 => (rival, "YDOG"),
            _ => (armory, "MGTK"),
        };
        let actor = order(&mut sim, &s, host, &format!("Train{product}"), product);
        assert!(sim.spatial_pose(actor).is_some());
    }
}

#[test]
fn previews_use_public_house_visibility_with_no_queue_or_payment_target() {
    use engine_schema::UiButtonId;
    use engine_sim::UiButtonContext;
    for side in [9, 10] {
        let (mut sim, s) = economy(side, 15000, &[]);
        let cards: Vec<_> = s
            .iter()
            .filter(|entry| entry.kind == RuleKind::UiButton && entry.name.starts_with("Locked"))
            .collect();
        let visible = |sim: &Sim| {
            cards
                .iter()
                .filter_map(|entry| {
                    let state = sim
                        .observe_ui_button(
                            PLAYER,
                            UiButtonContext::House,
                            UiButtonId(entry.id),
                            &mut 2048,
                        )
                        .unwrap();
                    state.visible.then_some(entry.name.as_str())
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(cards.len(), 14);
        assert!(s.template("NAIRON").is_some() && s.ability("BuildNAIRON").is_some());
        for card in &cards {
            let name = card.name.trim_start_matches("Locked");
            assert!(s.template(name).is_none() && s.ability(&card.name).is_none());
            assert!(s.ability(&format!("Build{name}")).is_none());
            assert!(s.ability(&format!("Train{name}")).is_none());
        }
        if side == 10 {
            assert_eq!(visible(&sim).len(), cards.len());
        } else {
            assert!(visible(&sim).is_empty());
            let mobile = fixture(&mut sim, &s, "PCV", 11, 11);
            request(&mut sim, &s, mobile, "DeployYard");
            assert!(visible(&sim).is_empty());
            fixture(&mut sim, &s, "YAWEAP", 10, 15);
            assert!(!visible(&sim).contains(&"LockedTELE"));
            let sensor = fixture(&mut sim, &s, "NAPSIS", 15, 10);
            assert!(visible(&sim).contains(&"LockedTELE"));
            assert!(visible(&sim).contains(&"LockedCAOS"));
            assert!(!visible(&sim).contains(&"LockedSQD"));
            assert_eq!(funds(&sim, &s), 15000);
            request(&mut sim, &s, sensor, "SellBuilding");
            assert!(!visible(&sim).contains(&"LockedTELE"));
        }
    }
}

#[test]
fn landable_products_clear_the_factory_exit_and_can_be_boarded_at_rally() {
    let (mut sim, s) = economy(0, 5000, &[]);
    let base = fixture(&mut sim, &s, "AMCV", 11, 11);
    request(&mut sim, &s, base, "Deploy");
    fixture(&mut sim, &s, "GAPOWR", 15, 10);
    let factory = fixture(&mut sim, &s, "GAWEAP", 10, 5);
    let rally = CellCoord { x: 16, y: 6 };
    let craft = order(&mut sim, &s, factory, "TrainSHAD", "SHAD");
    let mut flew = false;
    for _ in 0..100 {
        flew |= sim.spatial_pose(craft).unwrap().layer == engine_sim::Layer::Air;
        sim.step(&[]).unwrap();
    }
    let pose = sim.spatial_pose(craft).unwrap();
    assert!(flew);
    assert_eq!(pose.layer, engine_sim::Layer::Ground, "{pose:?}");
    assert_eq!(pose.position.cell_floor(), rally);
    let rider = fixture(&mut sim, &s, "GI", 17, 6);
    assert_eq!(
        sim.context_cast(PLAYER, rider, craft),
        s.ability("EmbarkCarrier")
    );
}
