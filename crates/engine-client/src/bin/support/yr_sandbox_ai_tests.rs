// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_client::session::ai::AiPlan;

#[test]
fn optional_ai_produces_from_the_existing_sandbox_base() {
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
    let before = (count(host, "Infantry"), count(host, "HeavyTank"));
    let money = house_counter(host, "Money");
    let plan = AiPlan::compile(
        "ai-production.ini",
        &read("ai-production.ini"),
        host.rules(),
        host.symbols(),
        host.houses().len(),
    )
    .unwrap();
    host.configure_ai(Some(plan)).unwrap();
    for _ in 0..180 {
        host.step(&[]).unwrap();
    }
    assert!(count(host, "Infantry") > before.0);
    assert!(count(host, "HeavyTank") > before.1);
    assert!(house_counter(host, "Money") < money);
    assert_eq!(host.ai_work().exhausted_commanders, 0);
    assert!(host.sim().diagnostics().is_empty());
}
