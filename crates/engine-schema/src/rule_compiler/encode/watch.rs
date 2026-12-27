// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::super::WatchDef;
use super::*;

impl EventDef {
    /// Canonical tie-break for subscriptions. An event's own ID and declaration
    /// name are not part of its definition. Compute once when building the index.
    pub fn dispatch_key(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        self.event.encode(&mut bytes);
        self.conditions.encode(&mut bytes);
        self.effects.encode(&mut bytes);
        self.templates.encode(&mut bytes);
        self.global.encode(&mut bytes);
        bytes
    }
}

record!(WatchDef {
    scope,
    house,
    rect,
    surface,
    filter,
    edge,
    hold,
    initial,
    enabled,
    disable,
    limit,
    quota,
    cooldown,
    until,
    retry_delay,
    retries
});
