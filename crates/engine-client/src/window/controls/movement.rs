// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Selection-aware ordinary movement input.
use super::*;

impl super::super::App {
    pub(super) fn pick_movement_target(
        &self,
        camera: &Camera,
        summary: crate::session::input::InputSummary,
    ) -> Option<((i32, i32), crate::session::input::InputCapability, bool)> {
        let (target, walkable) = self.terrain_index.pick_movement_cell(camera, self.cursor)?;
        if !summary.movable {
            return None;
        }
        if !summary.surface_movable {
            return Some((target, summary.movement_capability(walkable)?, walkable));
        }
        let commands = self.movement_target_commands(target, walkable);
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
        Some((target, capability, walkable))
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

    fn movement_target_commands(&self, target: (i32, i32), walkable: bool) -> Vec<Command> {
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
                walkable,
            )
            .unwrap_or_default()
    }

    pub(super) fn issue_move(&mut self, camera: &Camera) -> bool {
        let Some((target, capability, walkable)) = self
            .movement_summary()
            .and_then(|summary| self.pick_movement_target(camera, summary))
        else {
            return false;
        };
        let mut commands = self.movement_target_commands(target, walkable);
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
        set_append(&mut commands, self.shift);
        self.orders.push_back(PendingInput::Moves(commands));
        self.controls
            .flash(camera.world(self.cursor), CursorKind::Move);
        true
    }
}

// Routing decides the surface and membership. The input chord decides queuing.
pub(super) fn set_append(commands: &mut [Command], shift: bool) {
    for command in commands {
        if let Command::Move { append, .. } | Command::MoveOnSurface { append, .. } = command {
            *append = shift;
        }
    }
}
