// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::{EntityId, Sim};
use engine_schema::StatusId;

impl Sim {
    /// Active status IDs for this complete live handle, in status ID order.
    pub fn active_statuses(&self, entity: EntityId) -> impl Iterator<Item = StatusId> + '_ {
        self.registry
            .get(entity)
            .into_iter()
            .flat_map(|slot| self.entities.statuses.active(slot))
    }
}
