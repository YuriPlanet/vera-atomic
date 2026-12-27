// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    pub(crate) fn active_status(&self, entity: SlotHandle, status: StatusId) -> bool {
        let Some(entries) = self.entities.statuses.entries.get(entity.slot) else {
            return false;
        };
        let Ok(index) = entries.binary_search_by_key(&status, |entry| entry.id) else {
            return false;
        };
        if !entries[index].active {
            return false;
        }
        match self.rules.statuses.get(status.0 as usize) {
            Some(def) if def.duration.is_none() => true,
            Some(_) => self
                .entities
                .statuses
                .expirations
                .due(
                    TimerTarget::Entity(entity),
                    TimerKind::Signal(EventId(status.0)),
                )
                .is_some_and(|due| due > self.frame),
            None => false,
        }
    }

    /// Remaining frames until the next active pulse and the configured cycle.
    /// The caller must check disclosure before projecting a record into a view.
    pub fn observe_status_cycle(&self, id: EntityId, status: StatusId) -> Option<(u64, u64)> {
        let entity = self.registry.get(id)?;
        if !self.active_status(entity, status) {
            return None;
        }
        let period = self.rules.statuses.get(status.0 as usize)?.period?;
        let due = self.entities.statuses.timers.due(
            TimerTarget::Entity(entity),
            TimerKind::Signal(EventId(status.0)),
        )?;
        Some((due.saturating_sub(self.frame), period))
    }

    /// Remaining and configured total frames for an active, finite status.
    pub fn observe_status_remaining(
        &self,
        entity: EntityId,
        status: StatusId,
    ) -> Option<(u64, u64)> {
        let entity = self.registry.get(entity)?;
        if !self.active_status(entity, status) {
            return None;
        }
        let total = self.rules.statuses.get(status.0 as usize)?.duration?;
        let due = self.entities.statuses.expirations.due(
            TimerTarget::Entity(entity),
            TimerKind::Signal(EventId(status.0)),
        )?;
        Some((due.saturating_sub(self.frame), total))
    }
}
