// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

#[path = "test_support/mod.rs"]
mod test_support;

#[path = "abilities"]
mod suite {
    mod ability_receipts;
    mod active_abilities;
    mod auto_conditions;
    mod cast_binding;
    mod cast_enqueue_cost;
    mod cast_lifecycle;
    mod cast_target_group;
    mod caster_attribution;
    mod charge_scheduler;
    mod cooldown_keys;
    mod operation_installments;
    mod operation_ledger;
    mod operation_refunds;
    mod payer;
    mod queue_managers;
    mod unified_abilities;
}
