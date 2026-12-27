// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use engine_schema::{Clearance, ClearanceSource, LocomotorId, ModifierKind, Suspension};

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RideState {
    pub(crate) height: i64,
    pub(crate) velocity: i64,
}

impl RideState {
    fn integrate(&mut self, spring: Suspension, powered: bool) {
        let target = if powered { spring.clearance } else { 0 };
        let error = target - self.height;
        let acceleration = if powered {
            i128::from(error) * i128::from(spring.acceleration) / i128::from(spring.clearance)
        } else {
            -i128::from(spring.acceleration)
        };
        let v = (i128::from(self.velocity) + acceleration) * i128::from(spring.damping) / (1 << 32);
        // Opposing momentum can cancel lift for one tick. If fixed-point
        // rounding stalls a spring moving toward its target, close the residual
        // by at most one tick of fully damped acceleration.
        self.velocity = if v == 0 && self.velocity.signum() != -error.signum() {
            let step = ((i128::from(spring.acceleration) * i128::from(spring.damping)) >> 32).max(1)
                as i64;
            error.clamp(-step, step)
        } else {
            v.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
        };
        let next = self.height.saturating_add(self.velocity);
        if next <= 0 {
            self.height = 0;
            self.velocity = 0;
        } else if (error >= 0 && next >= target) || (error < 0 && next <= target) {
            self.height = target;
            self.velocity = 0;
        } else {
            self.height = next;
        }
    }
}
impl Sim {
    fn suspension(&self, entity: SlotHandle) -> Option<Suspension> {
        let id = self.effective_ground_locomotor(entity).ok()??;
        self.rules.locomotors[id.0 as usize].response.suspension
    }

    fn surface_base(&self, entity: SlotHandle) -> Option<SimFixed> {
        let pose = self.spatial_pose_slot(entity)?;
        if pose.layer != Layer::Ground {
            return None;
        }
        self.surface_target_pose(crate::SurfaceTarget {
            position: pose.position,
            node: engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(pose.surface_id),
                cell: pose.position.cell_floor(),
            },
        })
        .map(|p| p.z)
    }

    pub(crate) fn refresh_suspension(&mut self, entity: SlotHandle) {
        if self.suspension(entity).is_some() {
            if self.entities.rides.get(entity.slot).is_none() {
                self.entities
                    .rides
                    .insert(entity.slot, RideState::default());
            }
        } else if self.entities.rides.remove(entity.slot).is_some()
            && let Some(z) = self.surface_base(entity)
        {
            self.entities.heights[entity.slot as usize] = z;
        }
    }

    pub(crate) fn advance_ground_response(&mut self) {
        for n in (0..self.entities.recovery.slots.len()).rev() {
            if self.entities.recovery.values[n] <= self.frame {
                self.entities
                    .recovery
                    .remove(self.entities.recovery.slots[n]);
            }
        }
        // Local height is independent of grid handoffs and never accumulates terrain elevation.
        for n in 0..self.entities.rides.slots.len() {
            let slot = self.entities.rides.slots[n];
            let i = slot as usize;
            let entity = SlotHandle {
                slot,
                generation: self.entities.generations[i],
            };
            let Some(base) = self.surface_base(entity) else {
                continue;
            };
            let Some(profile) = self.suspension(entity) else {
                continue;
            };
            let powered = self.combined_modifier(entity, ModifierKind::MoveSpeed) > 0;
            let ride = &mut self.entities.rides.values[n];
            ride.integrate(profile, powered);
            self.entities.heights[i] =
                SimFixed::from_bits(base.to_bits().saturating_add(ride.height));
        }
    }

    pub(super) fn speed_ceiling(
        &self,
        entity: SlotHandle,
        loco: &engine_schema::LocomotorDef,
    ) -> i64 {
        let full = kinematics::FULL_SPEED;
        let Some(profile) = loco.response.suspension else {
            return full;
        };
        let height = self
            .entities
            .rides
            .get(entity.slot)
            .map_or(0, |ride| ride.height);
        let factor = loco
            .response
            .straight_factor
            .filter(|_| {
                let Some(unit) = self.movement.units.get(entity.slot) else {
                    return false;
                };
                let mut path = unit.path.iter();
                let (Some(b), Some(c)) = (path.next(), path.next()) else {
                    return false;
                };
                let a = self.entities.positions[entity.slot as usize].cell_floor();
                (b.x - a.x, b.y - a.y) == (c.x - b.x, c.y - b.y)
            })
            .unwrap_or(full);
        (i128::from(height) * i128::from(factor) / i128::from(profile.clearance))
            .min(i128::from(full)) as i64
    }

    pub(crate) fn recovering(&self, entity: SlotHandle) -> bool {
        self.entities
            .recovery
            .get(entity.slot)
            .is_some_and(|until| self.frame < *until)
    }

    pub(super) fn start_recovery(
        &mut self,
        entity: SlotHandle,
        id: LocomotorId,
        origin: SpatialPose,
    ) {
        let Some(policy) = self.rules.locomotors[id.0 as usize].response.recovery else {
            return;
        };
        let end = self.stored_spatial_pose(entity.slot as usize);
        let square =
            |a: SimFixed, b: SimFixed| u128::from(a.to_bits().abs_diff(b.to_bits())).pow(2);
        let distance = square(origin.position.x, end.position.x)
            .saturating_add(square(origin.position.y, end.position.y))
            .saturating_add(square(origin.z, end.z))
            .isqrt();
        let ticks = (distance / policy.distance_per_tick as u128).max(u128::from(policy.minimum));
        if ticks != 0 {
            self.entities
                .recovery
                .insert(entity.slot, self.frame.saturating_add(ticks as u64));
        }
    }
}

impl Sim {
    /// Probe only the cells covered by the configured course preview. The
    /// support under the body is authoritative even below an intact deck.
    pub(crate) fn course_clearance(
        &self,
        entity: SlotHandle,
        pose: SpatialPose,
        aim: Option<super::vector_motion::Vector3>,
        probe: Clearance,
        work: &mut usize,
    ) -> Result<i64, ()> {
        if self.map.is_none() {
            return Ok(0);
        }
        let pos = pose.position;
        let (x, y) = (pos.x.to_bits(), pos.y.to_bits());
        let (dx, dy) = aim.map_or((0, 0), |to| {
            (to.x.saturating_sub(x), to.y.saturating_sub(y))
        });
        let stride = dx.abs_diff(0).max(dy.abs_diff(0));
        let mut ceiling = i64::MIN;
        let mut last = None;
        for n in 0..=probe.steps {
            let travel = (u64::from(n) << 32).min(stride);
            let sample = |value: i64, delta: i64| {
                let offset = i128::from(delta) * i128::from(travel) / i128::from(stride.max(1));
                SimFixed::from_bits(value.saturating_add(offset as i64))
            };
            let position = Position {
                x: sample(x, dx),
                y: sample(y, dy),
            };
            let cell = position.cell_floor();
            if last != Some(cell) {
                *work = work.checked_sub(1).ok_or(())?;
                let at = SpatialPose {
                    position,
                    z: if n == 0 {
                        pose.z
                    } else {
                        SimFixed::from_bits(i64::MAX)
                    },
                    ..pose
                };
                if let Some((node, z)) = self.support_below(at, work)? {
                    ceiling = ceiling.max(z.to_bits());
                    if probe.source == ClearanceSource::Occupied {
                        for other in self
                            .actual_ground_occupants_node(node)
                            .into_iter()
                            .flatten()
                        {
                            if other == entity {
                                continue;
                            }
                            *work = work.checked_sub(1).ok_or(())?;
                            let template = self.entities.templates[other.slot as usize];
                            let height =
                                self.rules.templates()[template.0 as usize].collision_height;
                            ceiling = ceiling.max(z.to_bits().saturating_add(height));
                        }
                    }
                }
                last = Some(cell);
            }
            if travel == stride {
                break;
            }
        }
        Ok(ceiling)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restoring_power_mid_descent_cancels_momentum_without_warping() {
        let spring = Suspension {
            clearance: 100,
            acceleration: 10,
            damping: 1 << 31,
        };
        let mut state = RideState {
            height: 50,
            velocity: -5,
        };
        state.integrate(spring, true);
        assert_eq!((state.height, state.velocity), (50, 0));
        state.integrate(spring, true);
        assert_eq!(state.height, 52);
        state = RideState {
            height: 1,
            velocity: -14,
        };
        state.integrate(spring, true);
        assert_eq!(state.height, 0);
        state.integrate(spring, true);
        assert_eq!(state.height, 5);
        for _ in 0..200 {
            state.integrate(spring, true);
        }
        assert_eq!((state.height, state.velocity), (100, 0));
    }
}
