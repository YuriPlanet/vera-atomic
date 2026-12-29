// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::session::ai::AiPlan;
mod programs;
mod roster;

#[test]
fn optional_ai_produces_from_operating_factories() {
    let mut session = session();
    let host = &mut session.host;
    let count = |host: &SessionHost, name: &str| {
        let template = host.symbols().template(name).unwrap();
        host.sim()
            .entities()
            .filter(|&id| {
                host.sim().template(id) == Some(template) && host.sim().owner(id) == Some(PLAYER)
            })
            .count()
    };
    let before = (count(host, "E1"), count(host, "MTNK"));
    let money = house_counter(host, "Economy_Credits");
    let plan = AiPlan::compile(
        "ai-production.ini",
        &read("testing/ai-production.ini"),
        host.rules(),
        host.symbols(),
        host.houses().len(),
    )
    .unwrap();
    host.configure_ai(Some(plan)).unwrap();
    host.step(&[request(host, entity(host, "AMCV"), "AMCV_Deploy")])
        .unwrap();
    place_at(host, "GAPOWR", 8, 1);
    place_at(host, "GAPILE", 11, 1);
    place_at(host, "GAWEAP", 15, 1);
    for _ in 0..750 {
        host.step(&[]).unwrap();
    }
    assert!(count(host, "E1") > before.0);
    assert!(count(host, "MTNK") > before.1);
    assert!(house_counter(host, "Economy_Credits") < money);
    assert_eq!(host.ai_work().exhausted_commanders, 0);
    assert!(host.sim().diagnostics().is_empty());
}
