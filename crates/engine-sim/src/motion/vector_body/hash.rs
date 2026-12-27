// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::air_flight::ServiceBinding;

impl VectorBody {
    pub(crate) fn hash(&self, h: &mut crate::hash::Fnv) {
        for vector in [self.motion.velocity, self.motion.facing] {
            h.i64(vector.x);
            h.i64(vector.y);
            h.i64(vector.z);
        }
        h.u8(u8::from(self.motion.homing_active));
        h.u32(self.profile.0);
        h.u32(self.age);
        h.u32(u32::from(self.ground_facing));
        h.u8(self.phase as u8);
        match self.service {
            None => h.u8(0),
            Some(ServiceBinding::Leased(lease)) => {
                h.u8(1);
                hash_handle(h, Some(lease.host));
                h.u32(lease.assignment.0);
                h.u32(u32::from(lease.index));
                h.u8(lease.phase as u8);
                h.u64(lease.due);
            }
            Some(ServiceBinding::Waiting { assignment, due }) => {
                h.u8(2);
                h.u32(assignment.0);
                h.u64(due);
            }
        }
        match self.guidance {
            VectorGuidance::Inertial => h.u8(0),
            VectorGuidance::Point(point) | VectorGuidance::TrackEntity(point) => {
                let code = if matches!(self.guidance, VectorGuidance::Point(_)) {
                    1
                } else {
                    2
                };
                if point.blend_span != 0 {
                    h.u8(code | 0x80);
                    h.i64(point.blend_span);
                } else {
                    h.u8(code);
                }
                h.i64(point.aim.x.to_bits());
                h.i64(point.aim.y.to_bits());
                h.i64(point.aim_z.to_bits());
                hash_handle(h, point.target);
                match point.aim_surface {
                    Some(0) => h.u8(0),
                    None => h.u8(1),
                    Some(id) => {
                        h.u8(2);
                        h.u16(id);
                    }
                }
                h.i64(point.scatter_x);
                h.i64(point.scatter_y);
            }
            VectorGuidance::Waypoints(route) => {
                if let Some(goal) = route.pass {
                    h.u8(4);
                    hash_cell(h, Some(goal.target));
                    hash_cell(h, Some(goal.return_edge));
                    h.u8(goal.limit);
                    h.u8(goal.remaining);
                } else {
                    h.u8(3);
                }
                h.u8(route.head);
                h.u8(route.len);
                for index in 0..usize::from(route.len) {
                    hash_cell(h, Some(route.points[index]));
                    h.u8(match route.legs[index] {
                        Leg::Move => u8::MAX,
                        Leg::Patrol(first) => first,
                        Leg::Engage => u8::MAX - 1,
                    });
                }
                if route.engaging() {
                    hash_handle(h, route.contact);
                }
                h.u64(route.arrivals);
                h.u64(route.cycles);
                h.u8(u8::from(route.route));
                h.u8(u8::from(route.approach_retry));
                hash_cell(h, Some(route.holding));
            }
        }
        h.u8(match self.ground_contact {
            GroundContactPolicy::LandToGrid => 0,
            GroundContactPolicy::Impact => 1,
            GroundContactPolicy::HoverClamp => 2,
        });
        h.u8(u8::from(self.explicit)
            | (u8::from(self.resume_on_landing) << 1)
            | (u8::from(self.order_source.is_some()) << 2));
        if let Some(source) = self.order_source {
            h.u32(source.slot);
            h.u32(source.generation);
        }
        h.u8(u8::from(self.blocked));
        h.u8(u8::from(self.halted));
        h.u8(u8::from(self.timed_out));
        hash_cell(h, self.landing_cell);
        hash_handle(h, self.impact_target);
        hash_cell(h, self.impact_cell);
        h.u8(u8::from(self.terminal));
        // The low bit is the spawn flag. Validated remaining contacts fit in five bits.
        debug_assert!(self.bounces_left <= 16);
        h.u8(u8::from(self.spawned) | (self.bounces_left << 1));
        if let Some(launcher) = self.launcher {
            if launcher.burst_index == 0 {
                h.u8(1);
            } else {
                h.u8(2);
                h.u32(u32::from(launcher.burst_index));
            }
            hash_handle(h, launcher.source);
            h.u32(launcher.caster_house.0);
            h.i64(launcher.origin_z.to_bits());
            h.i64(launcher.firepower);
        } else {
            h.u8(0);
        }
    }
}

fn hash_handle(h: &mut crate::hash::Fnv, value: Option<SlotHandle>) {
    if let Some(value) = value {
        h.u8(1);
        h.u32(value.slot);
        h.u32(value.generation);
    } else {
        h.u8(0);
    }
}

fn hash_cell(h: &mut crate::hash::Fnv, value: Option<CellCoord>) {
    if let Some(value) = value {
        h.u8(1);
        h.u32(value.x as u32);
        h.u32(value.y as u32);
    } else {
        h.u8(0);
    }
}
