// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn idle_entities_do_not_allocate_queues_and_reuse_clears_state() {
    let mut movement = Movement::new(None);
    let position = Position {
        x: SimFixed::from_bits(0),
        y: SimFixed::from_bits(0),
    };
    for slot in 0..MAX_ENTITIES as u32 {
        movement.spawn(
            SlotHandle {
                slot,
                generation: 0,
            },
            position,
        );
    }
    assert_eq!(movement.anchors.len(), MAX_ENTITIES);
    assert!(movement.units.values.is_empty());
    let old = SlotHandle {
        slot: 7,
        generation: 0,
    };
    movement.units.insert(
        old.slot,
        Unit {
            arrivals: 3,
            ..Unit::default()
        },
    );
    movement.moved_this_frame.set(7, true);
    movement.despawn(old);
    assert!(movement.moved_this_frame.contains(7));
    movement.register_entity_slot(7);
    assert!(!movement.moved_this_frame.contains(7));
    movement.spawn(
        SlotHandle {
            slot: 7,
            generation: 1,
        },
        position,
    );
    assert!(movement.units.get(7).is_none());
    assert_eq!(
        movement.facing(SlotHandle {
            slot: 7,
            generation: 1
        }),
        0
    );
}
