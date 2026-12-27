// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{Scope, compile_ini};

#[test]
fn queue_scope_and_parallelism_are_explicitly_compiled() {
    let compiled = compile_ini(
        "queue.ini",
        "[QueueManager:Local]\n\
[QueueManager:Shared]\nScope=House\nConcurrency=3\nCapacity=8\n",
    )
    .unwrap();
    let local = &compiled.rules.queue_managers[0];
    assert_eq!(local.scope, Scope::Entity);
    assert_eq!(local.concurrency, 1);
    let shared = &compiled.rules.queue_managers[1];
    assert_eq!(shared.scope, Scope::House);
    assert_eq!(shared.concurrency, 3);
    assert_eq!(shared.capacity, 8);
}

#[test]
fn invalid_queue_scope_and_concurrency_are_rejected() {
    for field in [
        "Concurrency=2",
        "Scope=Global",
        "Scope=Ally",
        "Concurrency=0",
        "Concurrency=257",
    ] {
        assert!(compile_ini("invalid-queue.ini", &format!("[QueueManager:Q]\n{field}\n")).is_err());
    }
}

#[test]
fn retired_mode_and_orphan_fields_fail() {
    for text in [
        "[QueueManager:Q]\nMode=SingleThread",
        "[QueueManager:Q]\nMode=MultiThread_Parallel",
        "[Ability:A]\nCostMode=Prepay",
        "[Ability:A]\nBurstDelay=1",
        "[CastStep:S]\nRange=1",
    ] {
        assert!(compile_ini("bad.ini", text).is_err(), "{text}");
    }
}
