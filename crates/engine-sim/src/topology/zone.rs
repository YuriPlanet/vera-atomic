// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Keep the rebuildable stationary-occupancy index aligned with topology.
use super::*;

impl Sim {
    pub(crate) fn refresh_zone_structure(&mut self, entity: SlotHandle) {
        if !self.movement.has_anchor(entity) {
            return;
        }
        let cell = self.entities.positions[entity.slot as usize].cell_floor();
        let template = self.entities.templates[entity.slot as usize];
        // An indeterminate or active locomotor is treated optimistically. The
        // normal per-request occupancy search still validates every move.
        let stationary = matches!(self.effective_ground_locomotor(entity), Ok(None));
        if self.rules.templates()[template.0 as usize].footprint.len() <= 1 {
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
