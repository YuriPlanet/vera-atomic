// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Admission and residual scheduling around the movement planner.
use super::*;

impl Sim {
    #[inline]
    pub(super) fn attachment_fits_motion(
        &self,
        entity: SlotHandle,
        surface: engine_map::SurfaceId,
        position: Position,
        facing: u16,
    ) -> bool {
        if self.entities.attachment_children.get(entity.slot).is_none() {
            return true;
        }
        let i = entity.slot as usize;
        let z = self
            .map
            .as_ref()
            .and_then(|map| {
                step_core::terrain_height(
                    map,
                    engine_map::SurfaceNode {
                        surface,
                        cell: position.cell_floor(),
                    },
                    position,
                )
            })
            .expect("ground movement stays on terrain");
        let pose = SpatialPose {
            position,
            z,
            layer: self.entities.layers[i],
            surface_id: self.entities.surfaces[i],
        };
        topology::attachment_positions_representable(
            &self.rules,
            &self.entities,
            entity,
            pose,
            facing,
        )
    }

    #[inline]
    pub(super) fn plan_passage_admission(
        &mut self,
        entity: SlotHandle,
        placement: CellLease,
        shared: bool,
        contact_exhausted: &mut bool,
    ) -> bool {
        let i = entity.slot as usize;
        // Passage reads the shared, committed movement-phase prestate;
        // earlier planned moves do not change that view. Lease changes
        // are then arbitrated in slot order after admission succeeds.
        let next = if self.rules.pathfinding.passage_rules.is_empty() {
            None
        } else {
            self.movement.units.get(i as u32).and_then(|unit| {
                if unit.surface_paused()
                    || unit.request.is_some()
                    || unit.arc().is_some_and(motion_wide_arc::is_wide)
                    || (unit.combat_paused() && unit.reserved().is_none())
                {
                    return None;
                }
                if unit.retreat() {
                    return Some((placement.node(), false));
                }
                let step = unit.path.front_step()?;
                let teleport = !step.via_link
                    && unit.reserved().is_none()
                    && self
                        .effective_ground_locomotor(entity)
                        .ok()
                        .flatten()
                        .and_then(|id| self.rules.locomotors.get(id.0 as usize))
                        .is_some_and(|locomotor| {
                            locomotor.mode == Some(engine_schema::LocomotorMode::Teleport)
                        });
                if unit.straight() && !step.via_link && !teleport {
                    return None;
                }
                Some((step.node, step.via_link || teleport))
            })
        };
        if let Some((next, destination_only)) = next {
            let actual = engine_map::SurfaceNode {
                surface: placement.surface,
                cell: self.entities.positions[i].cell_floor(),
            };
            if next != actual {
                match self.passage_plan_blocked(entity, next, (!destination_only).then_some(actual))
                {
                    Ok(false) => {}
                    blocked => {
                        *contact_exhausted |= blocked.is_err();
                        if self
                            .movement
                            .units
                            .get(i as u32)
                            .and_then(|unit| unit.reserved())
                            .is_some()
                        {
                            self.release_invalid_ground_reservation(entity, placement, shared);
                        } else {
                            self.movement.deltas.push(MotionDelta {
                                entity,
                                action: MotionAction::StraightBlocked,
                            });
                        }
                        return false;
                    }
                }
            }
        }
        true
    }

    #[inline]
    pub(super) fn finish_motion_plan(
        &mut self,
        entity: SlotHandle,
        placement: CellLease,
        previous_fraction: i64,
        action: MotionAction,
        residual: (i64, i128, Option<u128>),
        contact_exhausted: &mut bool,
    ) {
        let i = entity.slot as usize;
        handoff::restore_stationary_speed(&mut self.movement, entity, previous_fraction, action);
        self.movement.deltas.push(MotionDelta { entity, action });
        let initial_facing = self.movement.anchors[i].as_ref().unwrap().facing;
        let remaining_turn = match action {
            MotionAction::Travel { facing, .. } | MotionAction::Straight { facing, .. } => self
                .effective_ground_locomotor(entity)
                .ok()
                .flatten()
                .and_then(|id| self.rules.locomotors.get(id.0 as usize))
                .map_or(0, |locomotor| {
                    kinematics::remaining_turn(locomotor.turn_rate, initial_facing, facing)
                }),
            _ => 0,
        };
        if placement.surface.0 == 0
            && matches!(
                self.movement.units.get(entity.slot).unwrap().path,
                route::Route::Flat(_)
            )
        {
            self.plan_residual(
                entity,
                action,
                self.entities.positions[i],
                residual.0,
                residual.1,
                (
                    residual.2,
                    contact_exhausted,
                    0,
                    1_i64 << 32,
                    remaining_turn,
                ),
            );
        }
    }
}
