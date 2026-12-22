// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn reversing_worker_aligns_before_the_first_unload_tick() {
    let ini = timed_rules()
        .replace("SpeedPerTick=1", "SpeedPerTick=1\nTurnSpeed=0.03125")
        .replace(
            "RouteCycle.Period=1",
            "RouteCycle.Period=1\nRouteCycle.ReverseApproach=Offset(1,0)",
        );
    let (mut sim, symbols) = setup(&ini);
    let actor = sim.entities().next().unwrap();
    let mut aligned = None;
    let mut turns = 0;
    let mut prior = None;
    for tick in 0..400 {
        sim.step(&[]).unwrap();
        if matches!(sim.route_delivery(actor), Some((_, true))) {
            let facing = sim.facing(actor).unwrap();
            if let Some(prev) = prior.replace(facing) {
                let delta = (facing.wrapping_sub(prev) as i16).unsigned_abs();
                assert!(delta <= 8 * 256);
                turns += usize::from(delta > 0);
            }
            if sim.route_service_ticks(actor).is_some() {
                assert_eq!(facing, 32768);
                aligned.get_or_insert(tick);
            }
        }
        if sim
            .counter(
                ScopeTarget::House(HouseId(0)),
                symbols.counter("Money").unwrap(),
            )
            .unwrap()
            > 0
        {
            assert!(turns > 1);
            assert!(tick >= aligned.unwrap() + 7);
            return;
        }
    }
    panic!("aligned worker did not deliver");
}
