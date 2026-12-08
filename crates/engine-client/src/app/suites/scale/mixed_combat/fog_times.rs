// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Caller-side inclusive timing for opt-in fog mutation probes.
use engine_sim::FogOperation;
use std::{cell::RefCell, time::Instant};

#[derive(Default)]
struct FogClock {
    active: Vec<(usize, Instant)>,
    totals: [u128; 3],
    counts: [u64; 3],
}

thread_local! {
    static CLOCK: RefCell<FogClock> = RefCell::new(FogClock::default());
}

fn index(operation: FogOperation) -> usize {
    match operation {
        FogOperation::Sight => 0,
        FogOperation::MoveSight => 1,
        FogOperation::Commit => 2,
    }
}

pub(super) fn reset() {
    CLOCK.with_borrow_mut(|clock| {
        assert!(clock.active.is_empty(), "unpaired fog probe");
        clock.totals = [0; 3];
        clock.counts = [0; 3];
    });
}

pub(super) fn probe(operation: FogOperation, begin: bool) {
    CLOCK.with_borrow_mut(|clock| {
        let index = index(operation);
        if begin {
            clock.active.push((index, Instant::now()));
            clock.counts[index] += 1;
        } else {
            let (started_index, start) = clock.active.pop().expect("fog probe end without begin");
            assert_eq!(started_index, index, "fog probe nesting mismatch");
            clock.totals[index] += start.elapsed().as_nanos();
        }
    });
}

pub(super) fn finish() -> ([u128; 3], [u64; 3]) {
    CLOCK.with_borrow(|clock| {
        assert!(clock.active.is_empty(), "unpaired fog probe at frame end");
        (clock.totals, clock.counts)
    })
}
