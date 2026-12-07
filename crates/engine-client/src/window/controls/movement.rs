// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Selection-aware ordinary movement input.
use super::*;

impl super::super::App {
    pub(super) fn pick_movement_target(
        &self,
        camera: &Camera,
        summary: crate::session::input::InputSummary,
    ) -> Option<((i32, i32), crate::session::input::InputCapability)> {
        let target = self.terrain_index.pick_cell(camera, self.cursor)?;
        if !summary.movable {
            return None;
        }
        if !summary.surface_movable {
            let walkable = self.terrain_index.pick_walkable(camera, self.cursor) == Some(target);
            return Some((target, summary.movement_capability(walkable)?));
        }
        let commands = self.movement_target_commands(target);
        if commands.is_empty() {
            return None;
        }
        let ground = commands.iter().any(|command| match command {
            Command::MoveOnSurface { .. } => true,
            Command::Move { entities, .. } => entities.iter().any(|&id| {
                self.session
                    .host
                    .sim()
                    .spatial_pose(id)
                    .is_some_and(|pose| pose.layer == engine_sim::Layer::Ground)
            }),
            _ => false,
        });
        let capability = if ground {
            crate::session::input::InputCapability::Movable
        } else {
            crate::session::input::InputCapability::AirMovable
        };
        Some((target, capability))
    }

    pub(super) fn pick_flat_movement_target(
        &self,
        camera: &Camera,
        summary: crate::session::input::InputSummary,
    ) -> Option<((i32, i32), crate::session::input::InputCapability)> {
        let target = self.terrain_index.pick_cell(camera, self.cursor)?;
        let walkable = self.terrain_index.pick_walkable(camera, self.cursor) == Some(target);
        Some((target, summary.movement_capability(walkable)?))
    }

    fn movement_target_commands(&self, target: (i32, i32)) -> Vec<Command> {
        self.session
            .host
            .move_commands_for_selection(
                &self.frame,
                LOCAL_HOUSE,
                &self.selected,
                CellCoord {
                    x: target.0,
                    y: target.1,
                },
                self.terrain_index.is_walkable_cell(target.0, target.1),
            )
            .unwrap_or_default()
    }

    pub(super) fn issue_move(&mut self, camera: &Camera) -> bool {
        let Some((target, capability)) = self
            .movement_summary()
            .and_then(|summary| self.pick_movement_target(camera, summary))
        else {
            return false;
        };
        let commands = self.movement_target_commands(target);
        if commands.is_empty() {
            return false;
        }
        if let [Command::Move { entities, .. }] = commands.as_slice() {
            let flat = entities.iter().all(|&id| {
                self.session
                    .host
                    .sim()
                    .spatial_pose(id)
                    .is_some_and(|pose| {
                        pose.layer == engine_sim::Layer::Air || pose.surface_id == 0
                    })
            });
            if flat
                && *entities == self.selected_capability(capability)
                && let Some(result) = self.issue_locked_formation(
                    CellCoord {
                        x: target.0,
                        y: target.1,
                    },
                    capability,
                )
            {
                return result;
            }
        }
        self.orders.push_back(PendingInput::Moves(commands));
        self.controls
            .flash(camera.world(self.cursor), CursorKind::Move);
        true
    }
}
