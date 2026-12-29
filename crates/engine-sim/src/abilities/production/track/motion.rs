// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A leased ground outlet or a vertical takeoff. The visual position is
//! always the authoritative pose, including while the host owns the floor.
use super::*;
use crate::{Layer, SimFixed, SpatialPose};

impl Sim {
    pub(super) fn probe_track(&mut self, t: &Transit, commit: bool) -> bool {
        if self.production.reserve_exit_work(1).is_err() {
            return false;
        }
        let child = t.child.expect("track occupant");
        let template = self.entities.templates[child.slot as usize];
        let position = Position::at_cell_center(t.exit);
        if !(self.exit_surface_filter(t.host))(t.exit) {
            return false;
        }
        let flight = self.template_air_profile(template).is_some();
        let lease = if flight {
            if self.movement.occupant(t.exit).is_none() {
                Ok(None)
            } else {
                Err(())
            }
        } else {
            let mut transaction = crate::topology::lease::LeaseTransaction::new(self, &[]);
            self.plan_spawn_lease(
                &mut transaction,
                template,
                self.entities.owners[child.slot as usize],
                position,
                false,
                None,
            )
        };
        let Ok(lease) = lease else {
            self.request_local_yield(t.host, t.exit, &[t.exit]);
            return false;
        };
        if commit && !flight {
            self.spawn_topology_as_with_lease(child, template, position, false, lease);
            let facing =
                crate::movement::straight::facing(self.position_slot(child).unwrap(), position);
            self.movement.set_facing(child, facing);
        }
        true
    }

    pub(super) fn step_track(
        &mut self,
        t: &mut Transit,
        child: SlotHandle,
        path: ExitTrackDef,
    ) -> bool {
        let template = self.entities.templates[child.slot as usize];
        let profile = self.rules.templates()[template.0 as usize]
            .locomotor
            .expect("mobile product");
        let motion = &self.rules.locomotors[profile.0 as usize];
        if let Some(flight) = motion
            .vector_motion
            .as_ref()
            .filter(|_| self.template_air_profile(template).is_some())
        {
            let divisor = if flight.lands_when_idle() {
                path.lift_divisor
            } else {
                path.cruise_divisor
            };
            let threshold = flight.preferred_height / i64::from(divisor);
            let mut pose = self.spatial_pose_slot(child).unwrap();
            let ground = self.terrain_z(pose.position).map_or(0, SimFixed::to_bits);
            let z = pose.z.to_bits().saturating_add(flight.lift_rate);
            let released = z.saturating_sub(ground) > threshold;
            pose.z = SimFixed::from_bits(z.min(ground.saturating_add(flight.preferred_height)));
            pose.layer = Layer::Air;
            self.commit_spatial_pose(child, pose);
            if released {
                self.mount_air_flight(child, profile, pose);
            }
            return released;
        }
        let step = u64::from(path.step_cost) << 24;
        let samples = u64::from(path.samples);
        t.distance = t
            .distance
            .saturating_add(motion.speed_per_tick.expect("drive speed") as u64);
        // A sample is consumed only once its budget is strictly exceeded.
        let consumed = t.distance.saturating_sub(1) / step;
        if consumed == 0 {
            return false;
        }
        let mut position = Position::at_cell_center(t.exit);
        if consumed <= samples {
            let left = (samples - consumed) as i64;
            let blend = |end: SimFixed, delta: i32| {
                let offset = (i64::from(delta) << 24) * left / (samples as i64 - 1).max(1);
                SimFixed::from_bits(end.to_bits().saturating_add(offset))
            };
            position.x = blend(position.x, path.approach.0);
            position.y = blend(position.y, path.approach.1);
        }
        let pose = SpatialPose {
            position,
            z: self.terrain_z(position).unwrap_or(SimFixed::from_bits(0)),
            layer: Layer::Ground,
            surface_id: 0,
        };
        self.commit_spatial_pose(child, pose);
        consumed > samples
    }

    // Only the player's order is frozen at birth. Resolve free cells against
    // current occupants just before the authored rally effect runs.
    pub(super) fn track_destination(
        &mut self,
        t: Transit,
        child: SlotHandle,
        path: ExitTrackDef,
    ) -> Option<CellCoord> {
        if let Some(cell) = t.rally.filter(|&cell| !path.scatter || cell != t.exit) {
            return Some(cell);
        }
        if path.scatter {
            for delta in crate::search::NEIGHBORS {
                let Some(cell) = offset(t.exit, delta) else {
                    continue;
                };
                if self.production.reserve_exit_work(1).is_err() {
                    break;
                }
                if self.movement.occupant(cell).is_none()
                    && self.landing_cell(child, cell, 0, None, None).is_some()
                {
                    return Some(cell);
                }
            }
        }
        let manager = self.rules.abilities[t.ability.0 as usize].queue_manager?;
        offset(
            self.position_slot(t.host)?.cell_floor(),
            self.rules.queue_managers[manager.0 as usize].rally_offset?,
        )
    }

    // Close contacts are lost with their host. A departing product already
    // outside that radius can keep its ground lease or continue in flight.
    pub(super) fn escape_track(&mut self, t: Transit, child: SlotHandle) -> bool {
        if t.phase != Phase::Leave {
            return false;
        }
        let path = self.rules.abilities[t.ability.0 as usize]
            .exit_track()
            .unwrap();
        let Some(origin) = self
            .position_slot(t.host)
            .and_then(|p| offset(p.cell_floor(), path.origin))
        else {
            return false;
        };
        let base = Position::at_cell_center(origin);
        let mut pose = self.spatial_pose_slot(child).unwrap();
        let ground = self.terrain_z(base).map_or(0, SimFixed::to_bits);
        let radius = u64::from(path.contact_radius) << 24;
        let delta = |a: i64, b: i64| i128::from(a.abs_diff(b).min(radius)).pow(2);
        if delta(pose.position.x.to_bits(), base.x.to_bits())
            + delta(pose.position.y.to_bits(), base.y.to_bits())
            + delta(pose.z.to_bits(), ground)
            < i128::from(radius).pow(2)
        {
            return false;
        }
        if let Some(id) = self.template_air_profile(self.entities.templates[child.slot as usize]) {
            self.mount_air_flight(child, id, pose);
        } else {
            pose.position = Position::at_cell_center(t.exit);
            pose.z = self
                .terrain_z(pose.position)
                .unwrap_or(SimFixed::from_bits(0));
            self.commit_spatial_pose(child, pose);
        }
        true
    }
}
