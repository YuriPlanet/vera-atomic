// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    fn active_entry(&self, entity: SlotHandle, status: StatusId) -> Option<&Entry> {
        let entries = self.entities.statuses.entries.get(entity.slot)?;
        let index = entries
            .binary_search_by_key(&status, |entry| entry.id)
            .ok()?;
        let entry = &entries[index];
        if !entry.active {
            return None;
        }
        if self
            .rules
            .statuses
            .get(status.0 as usize)?
            .duration
            .is_some()
            && self
                .entities
                .statuses
                .expirations
                .due(
                    TimerTarget::Entity(entity),
                    TimerKind::Signal(EventId(status.0)),
                )
                .is_none_or(|due| due <= self.frame)
        {
            return None;
        }
        Some(entry)
    }

    pub(crate) fn active_status(&self, entity: SlotHandle, status: StatusId) -> bool {
        self.active_entry(entity, status).is_some()
    }

    pub(crate) fn status_disclosed(
        &self,
        observer: HouseId,
        target: SlotHandle,
        status: StatusId,
        work: &mut usize,
    ) -> Result<bool, ()> {
        let Some(entry) = self.active_entry(target, status) else {
            return Ok(false);
        };
        let Some(policy) = self.rules.statuses[status.0 as usize].policy.visibility else {
            return Ok(true);
        };
        let Some(pose) = self.spatial_pose_slot(target) else {
            return Ok(false);
        };
        if self.fog_at(observer, pose.position.cell_floor()) != Some(crate::FogCell::Visible)
            || !self.access_for_slot(observer, target, work)?.identified
        {
            return Ok(false);
        }
        if entry.caster == Some(observer) {
            return Ok(true);
        }
        let template = self.entities.templates[target.slot as usize];
        let center = self.spatial.center(template.0 as usize, pose).ok_or(())?;
        self.status_detected(observer, center, policy, work)
    }

    /// A status may require authorization in addition to entity visibility.
    /// Unbound views never receive private statuses.
    pub fn status_visible_to(
        &self,
        observer: Option<HouseId>,
        id: EntityId,
        status: StatusId,
    ) -> bool {
        let Some(target) = self.registry.get(id) else {
            return false;
        };
        match observer {
            Some(house) => {
                let mut budget = crate::MAX_FRAME_AREA_WORK;
                self.status_disclosed(house, target, status, &mut budget) == Ok(true)
            }
            None => {
                self.active_status(target, status)
                    && self.rules.statuses[status.0 as usize]
                        .policy
                        .visibility
                        .is_none()
            }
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
