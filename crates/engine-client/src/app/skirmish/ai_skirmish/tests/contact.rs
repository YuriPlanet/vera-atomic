// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn authored_ai_crate_contact_pays_once_and_replays() {
    let layer = RuleLayerFile::read(&preset("rules.ini")).unwrap();
    let path = preset("spawns.ini");
    let scene = SceneFile::parse(
        &path.to_string_lossy(),
        &std::fs::read_to_string(&path).unwrap(),
    )
    .unwrap();
    let mut session =
        ScenarioSession::from_map_with_scene(test_map(), Some(&layer), &scene).unwrap();
    let h = &mut session.host;
    let house = HouseId(0);
    let unit = |name| {
        h.sim()
            .entities()
            .find(|&id| {
                h.sim().owner(id) == Some(house)
                    && h.sim().template(id) == h.symbols().template(name)
            })
            .unwrap()
    };
    let reward = unit("Crate");
    let pickup = Command::Move {
        house,
        entities: vec![unit("Harvester")],
        target: h.sim().position(reward).unwrap().cell_floor(),
        append: false,
    };
    let [count, small, large, money] = [
        "CratesCollected",
        "CrateSmallWins",
        "CrateLargeWins",
        "Money",
    ]
    .map(|name| h.symbols().counter(name).unwrap());
    let read = |h: &SessionHost, owner, id| h.sim().counter(ScopeTarget::House(owner), id).unwrap();
    let before = read(h, house, money);
    h.start_recording().unwrap();
    h.step(&[pickup]).unwrap();
    for _ in 0..30 {
        h.step(&[]).unwrap();
    }
    assert!(!h.sim().is_alive(reward));
    assert_eq!(read(h, house, count), 1);
    assert_eq!(read(h, HouseId(1), count), 0);
    let draws = (read(h, house, small), read(h, house, large));
    assert!(matches!(draws, (1, 0) | (0, 1)));
    assert_eq!(
        read(h, house, money) - before,
        draws.0 * 100 + draws.1 * 300
    );
    let replay = h.finish_recording().unwrap();
    assert_eq!(
        h.verify(&replay).unwrap().last(),
        Some(&h.sim().state_hash())
    );
}
