// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

// One contact header contains the terrain flag and the bounded bounce count.
// Only profiles with rebounds carry the three Q32.32 response coefficients.
macro_rules! motion_fields {
    ($($field:ident),* $(,)?) => {
        impl Encode for VectorMotionDef {
            fn encode(&self, out: &mut Vec<u8>) {
                self.circling_radius.encode(out);
                self.blocked_by_tags.encode(out);
                (u8::from(self.blocked_by_terrain) | (self.bounce_count << 1)).encode(out);
                if self.bounce_count > 0 {
                    self.bounce_restitution.encode(out);
                    self.bounce_loss.encode(out);
                    self.bounce_min_speed.encode(out);
                }
                $(self.$field.encode(out);)*
            }
        }
        impl Decode for VectorMotionDef {
            fn decode(r: &mut Decoder<'_>) -> Result<Self, &'static str> {
                let circling_radius = Decode::decode(r)?;
                let blocked_by_tags = Decode::decode(r)?;
                let flags = u8::decode(r)?;
                let bounce_count = flags >> 1;
                if bounce_count > 16 { return Err("invalid bounce count"); }
                let (bounce_restitution,bounce_loss,bounce_min_speed) = if bounce_count == 0 {
                    (1_i64 << 32, 0, 0)
                } else {
                    (Decode::decode(r)?, Decode::decode(r)?, Decode::decode(r)?)
                };
                Ok(Self {
                    circling_radius, blocked_by_tags, blocked_by_terrain: flags & 1 != 0,
                    bounce_count, bounce_restitution, bounce_loss, bounce_min_speed,
                    $($field: Decode::decode(r)?,)*
                })
            }
        }
    };
}
motion_fields! {
    min_speed_per_tick,
    thrust,
    drag,
    gravity,
    max_fall_speed,
    steering_gain,
    tracking,
    preferred_height,
    lift_rate,
    initial_aim,
    flight_time,
    arc_time_scale,
    lead_factor,
    launch_pivot,
    terrain_step,
    launch,
    launch_offset,
    launch_velocity,
    homing_delay,
    homing_altitude,
    scatter,
    lifetime,
    ground_contact,
    landing_radius,
    flight
}
