// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeSet;

use super::*;

#[test]
fn squad_button_spawns_five_and_snapshot_preserves_their_actual_subcell_positions() {
    let mut session = session();
    let host = &mut session.host;
    let console = entity(host, "SandboxConsole");
    let infantry = host.symbols().template("Infantry").unwrap();
    let before: Vec<_> = host.sim().entities().collect();
    let sidebar = SidebarConfig::compile(
        "sidebar.ini",
        &read("sidebar.ini"),
        host.rules(),
        host.symbols(),
    )
    .unwrap();
    let sidebar = Sidebar::new(sidebar);
    assert!(
        sidebar
            .panel_info()
            .iter()
            .any(|panel| panel.id == UiPanelId(named(host, RuleKind::UiPanel, "Sandbox")))
    );
    host.step(&[request(host, console, "ConsoleSquad")])
        .unwrap();
    for _ in 0..60 {
        host.step(&[]).unwrap();
    }
    let group: Vec<_> = host
        .sim()
        .entities()
        .filter(|id| {
            !before.contains(id)
                && host.sim().template(*id) == Some(infantry)
                && host.sim().owner(*id) == Some(PLAYER)
        })
        .collect();
    assert_eq!(group.len(), 5);
    let goal = CellCoord { x: 28, y: 39 };
    host.step(&[Command::Move {
        house: PLAYER,
        entities: group.clone(),
        target: goal,
        append: false,
    }])
    .unwrap();
    for _ in 0..1000 {
        if group.iter().all(|&id| {
            host.sim()
                .movement_status(id)
                .is_some_and(|status| status.arrivals > 0)
        }) {
            break;
        }
        host.step(&[]).unwrap();
    }
    let snapshot = host.snapshot();
    let mut slots = BTreeSet::new();
    let mut positions = BTreeSet::new();
    for id in group {
        let (at, slot, _) = host.sim().ground_subcell(id).unwrap();
        assert_eq!(at, goal);
        assert!(slots.insert(slot));
        let position = host.sim().position(id).unwrap();
        let xy = (position.x.to_bits(), position.y.to_bits());
        assert!(positions.insert(xy));
        let rendered = snapshot
            .entities
            .iter()
            .find(|entity| entity.handle.0 == id.to_wire())
            .unwrap();
        assert_eq!((rendered.x, rendered.y), xy);
    }
    assert_eq!(slots.into_iter().collect::<Vec<_>>(), vec![0, 1, 2, 3, 4]);
}
