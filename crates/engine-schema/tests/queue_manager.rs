// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use engine_schema::{QueueMode, Scope, compile_ini};

#[test]
fn queue_scope_and_parallelism_are_explicitly_compiled() {
    let compiled = compile_ini(
        "queue.ini",
        "[QueueManager:Local]\nMode=SingleThread\n\
[QueueManager:Shared]\nMode=MultiThread_Parallel\nScope=House\nConcurrency=3\nCapacity=8\n",
    )
    .unwrap();
    let local = &compiled.rules.queue_managers[0];
    assert_eq!(local.scope, None);
    assert_eq!(local.concurrency, None);
    let shared = &compiled.rules.queue_managers[1];
    assert_eq!(shared.mode, Some(QueueMode::MultiThreadParallel));
    assert_eq!(shared.scope, Some(Scope::House));
    assert_eq!(shared.concurrency, Some(3));
    assert_eq!(shared.capacity, Some(8));
}

#[test]
fn invalid_queue_scope_and_concurrency_are_rejected() {
    for field in [
        "Scope=Global",
        "Scope=Ally",
        "Concurrency=0",
        "Concurrency=257",
    ] {
        assert!(compile_ini("invalid-queue.ini", &format!("[QueueManager:Q]\n{field}\n")).is_err());
    }
}
