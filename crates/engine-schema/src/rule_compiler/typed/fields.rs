// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
/// Scalar field parameters. Only the sampled cell level is clamped.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CellFieldDef {
    pub max_level: u16,
    pub lifetime_per_level: u16,
    pub decay_interval: u16,
    pub pulse_interval: u16,
    pub pulse_signal: EventId,
    pub linear: bool,
    pub radius_padding: i64,
}
impl CellFieldDef {
    pub fn valid(self, events: &[EventDef]) -> bool {
        self.max_level > 0
            && self.lifetime_per_level > 0
            && self.decay_interval > 0
            && self.pulse_interval > 0
            && (0..1i64 << 32).contains(&self.radius_padding)
            && events.get(self.pulse_signal.0 as usize).is_some_and(|e| {
                e.event == EventOp::CustomSignal(self.pulse_signal)
                    && (e.global || !e.templates.is_empty())
            })
    }
}

/// A generic timed effect applied to one map cell.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TileEffectDef {
    pub duration: i64,
    pub interval: i64,
    pub signal: EventId,
}
