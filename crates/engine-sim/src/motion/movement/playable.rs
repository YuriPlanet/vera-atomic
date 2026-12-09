// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Authored playable-area permission and diagonal crossing rules.
use super::*;

impl Sim {
    /// Test authored terrain and the mover's current permission for outside cells.
    pub(crate) fn path_cell_playable(
        &self,
        mover: SlotHandle,
        node: engine_map::SurfaceNode,
    ) -> bool {
        let Some(map) = self.map.as_deref() else {
            return false;
        };
        if map.surface_cell(node).is_none() {
            return false;
        }
        if !map.has_outside_playable_cells() {
            return true;
        }
        match map.is_playable(node.cell) {
            Some(true) => true,
            Some(false) => self
                .rules
                .pathfinding
                .outside_playable_tag
                .is_some_and(|tag| self.has_tag_slot(SlotTarget::Entity(mover), tag)),
            None => false,
        }
    }

    pub(super) fn path_cross_playable(
        &self,
        mover: SlotHandle,
        from: engine_map::SurfaceNode,
        to: engine_map::SurfaceNode,
    ) -> bool {
        let Some(map) = self.map.as_deref() else {
            return false;
        };
        if !map.has_outside_playable_cells() {
            return true;
        }
        if !self.path_cell_playable(mover, to) {
            return false;
        }
        if self.rules.pathfinding.corner_mode != engine_schema::CornerMode::Loose
            && from.surface == to.surface
            && (i64::from(from.cell.x) - i64::from(to.cell.x)).abs() == 1
            && (i64::from(from.cell.y) - i64::from(to.cell.y)).abs() == 1
        {
            return [
                CellCoord {
                    x: from.cell.x,
                    y: to.cell.y,
                },
                CellCoord {
                    x: to.cell.x,
                    y: from.cell.y,
                },
            ]
            .into_iter()
            .all(|cell| {
                self.path_cell_playable(
                    mover,
                    engine_map::SurfaceNode {
                        surface: to.surface,
                        cell,
                    },
                )
            });
        }
        true
    }
}
