// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_net::{Replay, ReplayError};
use engine_schema::compile_ini;

#[test]
fn replay_transport_rejects_changed_threat_or_passage_before_initialization() {
    let plain = compile_ini("plain", "[Entity:A]\n").unwrap().rules;
    let threat = compile_ini("threat", "[Entity:A]\nThreat.Strength=1\n")
        .unwrap()
        .rules;
    let passage = compile_ini(
        "passage",
        "[Entity:A]\n[Pathfinding]\nPassageRules=Rule(Any,Any,Any,Any,Block)\n",
    )
    .unwrap()
    .rules;
    let replay = Replay::new(&plain, 1, vec![], vec![]);
    assert!(matches!(
        replay.run(threat),
        Err(ReplayError::RulesMismatch { .. })
    ));
    assert!(matches!(
        replay.run(passage.clone()),
        Err(ReplayError::RulesMismatch { .. })
    ));
    let authored = Replay::new(&passage, 1, vec![], vec![]);
    assert!(matches!(
        authored.run(passage),
        Err(ReplayError::Initialization(_))
    ));
}
