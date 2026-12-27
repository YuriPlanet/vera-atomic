// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::compile_ini;

#[test]
fn outside_tag_and_corridor_retry_are_explicit_and_validated() {
    let baseline = compile_ini("default.ini", "").unwrap();
    assert_eq!(baseline.rules.pathfinding.outside_playable_tag, None);
    assert!(!baseline.rules.pathfinding.corridor_retry);

    let compiled = compile_ini(
        "configured.ini",
        "[Tag:Scout]\n[Pathfinding]\nOutsidePlayableTag=Scout\nCorridorRetry=yes\n",
    )
    .unwrap();
    assert_eq!(
        compiled.rules.pathfinding.outside_playable_tag,
        compiled.symbols.tag("Scout")
    );
    assert!(compiled.rules.pathfinding.corridor_retry);
    for text in [
        "[Pathfinding]\nOutsidePlayableTag=Missing\n",
        "[Pathfinding]\nCorridorRetry=perhaps\n",
    ] {
        assert!(compile_ini("invalid.ini", text).is_err());
    }
}
