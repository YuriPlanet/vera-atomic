// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{Condition, Rules};
use crate::ActorSelector;

pub(crate) fn actor_inputs_available(
    rules: &Rules,
    condition: Condition,
    available: &impl Fn(ActorSelector) -> bool,
) -> bool {
    condition.actors_available(&rules.value_exprs, available)
}
