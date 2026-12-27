// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BTreeSet};

use super::*;

#[test]
fn five_infantry_share_cells_with_three_slots_per_cell_and_preserves_positions() {
    let mut session = session();
    let host = &mut session.host;
    let group: Vec<_> = (0..5)
        .map(|n| spawn_at(host, "GI", PLAYER, map_cell(23 + n, 34)))
        .collect();
    assert_eq!(group.len(), 5);
    let goal = map_cell(28, 39);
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
    let mut cells: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
    let mut positions = BTreeSet::new();
    for id in group {
        assert!(
            host.sim()
                .movement_status(id)
                .is_some_and(|status| status.arrivals > 0)
        );
        let (at, slot, capacity) = host.sim().ground_subcell(id).unwrap();
        assert_eq!(capacity, engine_schema::SubCellSlots::Three);
        assert!(slot < 3);
        assert!((at.x - goal.x).abs() <= 1 && (at.y - goal.y).abs() <= 1);
        assert!(cells.entry((at.x, at.y)).or_default().insert(slot));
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
    assert!(cells.len() >= 2);
    assert!(cells.values().all(|slots| slots.len() <= 3));
}
