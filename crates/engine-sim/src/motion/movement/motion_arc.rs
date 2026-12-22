// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl Sim {
    /// Plan the already leased cell curve before ordinary waypoint handling.
    pub(super) fn plan_active_arc(
        &mut self,
        entity: SlotHandle,
        locomotor_id: engine_schema::LocomotorId,
        speed: i64,
        prop_speed: i128,
        contact_exhausted: &mut bool,
    ) -> bool {
        let Some(progress) = self
            .movement
            .units
            .get(entity.slot)
            .and_then(|unit| unit.arc())
        else {
            return false;
        };
        let locomotor = &self.rules.locomotors[locomotor_id.0 as usize];
        let speed = ((i128::from(speed) * i128::from(locomotor.corner_speed_factor)) >> 32)
            .max(i128::from(speed > 0)) as i64;
        if speed == 0 {
            return true;
        }
        let i = entity.slot as usize;
        let facing = self.movement.anchors[i].as_ref().unwrap().facing;
        let tangent = progress.curve.facing(progress.t);
        if facing != tangent {
            let (facing, _, _) = kinematics::turn_and_speed(
                facing,
                tangent,
                locomotor.turn_step(),
                0,
                speed,
                locomotor.corner_speed_factor,
            );
            self.movement.deltas.push(MotionDelta {
                entity,
                action: MotionAction::Turn(facing),
            });
            return true;
        }
        let Some((action, remaining)) =
            self.plan_arc_step(entity, progress, speed, locomotor.turn_step())
        else {
            self.movement.deltas.push(MotionDelta {
                entity,
                action: MotionAction::StraightBlocked,
            });
            return true;
        };
        let remaining_turn = match action {
            MotionAction::ArcAdvance { facing: after, .. } => {
                kinematics::remaining_turn(locomotor.turn_step(), facing, after)
            }
            _ => 0,
        };
        self.movement.deltas.push(MotionDelta { entity, action });
        self.plan_residual(
            entity,
            action,
            self.entities.positions[i],
            speed,
            prop_speed,
            (
                Some((speed - remaining).max(0) as u128),
                contact_exhausted,
                0,
                1_i64 << 32,
                remaining_turn,
            ),
        );
        true
    }

    /// Prepare a curve step without changing occupancy or world state.
    pub(super) fn plan_arc_step(
        &self,
        entity: SlotHandle,
        mut progress: corner_arc::ArcProgress,
        speed: i64,
        turn_budget: u16,
    ) -> Option<(MotionAction, i64)> {
        let i = entity.slot as usize;
        let cell = progress.cell;
        let budget = speed
            .saturating_add(progress.credit)
            .min(kinematics::FULL_SPEED);
        progress.credit = 0;
        let mut advanced = progress.curve.advance(progress.t, budget, |lo, hi, _, _| {
            let (min, max) = progress.curve.bounds(lo, hi);
            min.cell_floor() == cell && max.cell_floor() == cell
        })?;
        let initial_facing = progress.curve.facing(progress.t);
        let delta =
            |facing: u16| (facing.wrapping_sub(initial_facing) as i16 as i32).unsigned_abs();
        if delta(advanced.facing) > u32::from(turn_budget) {
            let (mut low, mut high) = (progress.t, advanced.t);
            while low + 1 < high {
                let middle = low + (high - low) / 2;
                if delta(progress.curve.facing(middle)) <= u32::from(turn_budget) {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            advanced.t = low;
            advanced.position = progress.curve.position(low);
            advanced.facing = progress.curve.facing(low);
            // The facing budget is exhausted for this frame.
            advanced.remaining = 0;
        }
        let end = progress.cut.unwrap_or(1_u64 << 32);
        if advanced.t >= end && progress.cut.is_some() {
            advanced.t = end;
            advanced.position = progress.curve.position(end);
            advanced.facing = progress.curve.facing(end);
            advanced.remaining = 0;
        }
        let pose = SpatialPose {
            position: advanced.position,
            z: self
                .map
                .as_ref()
                .and_then(|map| {
                    step_core::terrain_height(
                        map,
                        engine_map::SurfaceNode {
                            surface: engine_map::SurfaceId(self.entities.surfaces[i]),
                            cell,
                        },
                        advanced.position,
                    )
                })
                .unwrap_or(self.entities.heights[i]),
            layer: self.entities.layers[i],
            surface_id: self.entities.surfaces[i],
        };
        if self.entities.attachment_children.get(entity.slot).is_some()
            && !topology::attachment_positions_representable(
                &self.rules,
                &self.entities,
                entity,
                pose,
                advanced.facing,
            )
        {
            return None;
        }
        progress.t = advanced.t;
        if advanced.t != end {
            progress.credit = advanced.remaining;
            advanced.remaining = 0;
        }
        Some((
            MotionAction::ArcAdvance {
                position: advanced.position,
                facing: advanced.facing,
                progress,
                arrived: advanced.t == end,
            },
            advanced.remaining,
        ))
    }
}
