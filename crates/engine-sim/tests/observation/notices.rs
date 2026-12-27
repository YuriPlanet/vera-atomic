// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::status_visibility::{cast, setup, spawn};
use engine_schema::compile_ini;
use engine_sim::HouseId;

const CASE: &str =
    include_str!("../../../engine-client/scenarios/skirmish-pack/testing/notices.ini");

#[test]
fn notices_require_the_actual_audience_and_are_frame_local() {
    let mut before = None;
    for capture in [false, true] {
        let (mut sim, s) = setup(CASE);
        sim.set_presentation_enabled(capture);
        let target = spawn(&mut sim, &s, 1, "Carrier", 4);
        let actor = spawn(&mut sim, &s, 0, "Source", 3);
        spawn(&mut sim, &s, 3, "Carrier", 5);
        cast(&mut sim, &s, actor, target, "Report");
        let hash = sim.state_hash();
        if let Some(other) = before {
            assert_eq!(hash, other);
        }
        before = Some(hash);
        for (recipient, expected) in [
            (0, &["InSight", "ForCaster"][..]),
            (1, &["InSight", "ForController"][..]),
            (2, &[][..]),
            (3, &["InSight"][..]),
            (u32::MAX, &[][..]),
        ] {
            let got = sim
                .notices(HouseId(recipient))
                .map(|notice| {
                    assert_eq!(notice.anchor, target);
                    assert_eq!(Some(notice.template), s.template("Carrier"));
                    assert_eq!(Some(notice.pose.position), sim.position(target));
                    notice.tag
                })
                .collect::<Vec<_>>();
            let tags = expected
                .iter()
                .map(|name| s.tag(name).unwrap())
                .collect::<Vec<_>>();
            if capture {
                assert_eq!(got.len(), tags.len(), "recipient {recipient}");
                assert!(tags.iter().all(|tag| got.contains(tag)));
            } else {
                assert!(got.is_empty());
            }
        }
        assert_eq!(sim.state_hash(), hash);
        sim.step(&[]).unwrap();
        assert!(sim.notices(HouseId(1)).next().is_none());
    }
}

#[test]
fn notices_reject_bad_audiences_slots_and_anchors() {
    for bad in [
        "Eff_Notify(Ally,Target,InSight)",
        "Eff_Notify(Observed,OwnerHouse,InSight)",
        "Eff_Notify(Observed,Target,Unknown)",
        "Eff_Notify(Observed,Target)",
    ] {
        assert!(
            compile_ini(
                "bad.ini",
                &CASE.replace("Eff_Notify(Observed,Target,InSight)", bad)
            )
            .is_err(),
            "{bad}"
        );
    }
}
