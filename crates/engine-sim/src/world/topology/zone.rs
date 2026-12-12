// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Keep the rebuildable stationary-occupancy index aligned with topology.
use super::*;

impl Sim {
    /// Structural prechecks stay optimistic for shared or temporarily suspended controllers.
    pub(crate) fn is_structural_occupant(&self, entity: SlotHandle) -> bool {
        let template = self.entities.templates[entity.slot as usize];
        self.rules.templates()[template.0 as usize].footprint.len() > 1
            || (self.ground_access(entity).slots == engine_schema::SubCellSlots::One
                && matches!(self.effective_ground_locomotor(entity), Ok(None)))
    }

    pub(crate) fn refresh_zone_structure(&mut self, entity: SlotHandle) {
        if !self.movement.has_anchor(entity) || self.entities.surfaces[entity.slot as usize] != 0 {
            return;
        }
        let cell = self.entities.positions[entity.slot as usize].cell_floor();
        let template = self.entities.templates[entity.slot as usize];
        let footprint_len = self.rules.templates()[template.0 as usize].footprint.len();
        let stationary = self.is_structural_occupant(entity);
        if footprint_len <= 1 {
            if self.movement.occupant(cell) == Some(entity) {
                self.movement.set_zone_structure(cell, stationary);
            }
            return;
        }
        let Some(cells) = self.template_cells(template, cell) else {
            return;
        };
        for cell in cells {
            if self.movement.occupant(cell) == Some(entity) {
                self.movement.set_zone_structure(cell, stationary);
            }
        }
    }
}
