// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{Clearance, ClearanceSource, MotionOptions, Recovery, Suspension};

pub(super) fn compile(
    r: &mut Reader<'_>,
    mode: Option<LocomotorMode>,
    motion: Option<&VectorMotionDef>,
) -> MotionOptions {
    let fields = &r.section.fields;
    let height = r.optional::<Fixed>("RideHeight");
    let acceleration = r.optional::<Fixed>("RideAcceleration");
    let damping = r.optional::<Fixed>("RideDamping");
    let suspension = match (height, acceleration, damping) {
        (Some(h), Some(a), Some(d)) => Some(Suspension {
            clearance: h.0,
            acceleration: a.0,
            damping: d.0,
        }),
        (None, None, None) => None,
        _ => {
            if let Some(field) = ["RideHeight", "RideAcceleration", "RideDamping"]
                .iter()
                .find_map(|k| fields.get(*k))
            {
                r.report(
                    field,
                    "RideHeight, RideAcceleration and RideDamping must be supplied together",
                );
            }
            None
        }
    };
    let rate = r.optional::<Fixed>("RecoveryDistancePerTick");
    let minimum = r.optional::<u16>("MinimumRecovery");
    if rate.is_none()
        && let Some(field) = fields.get("MinimumRecovery")
    {
        r.report(field, "MinimumRecovery requires RecoveryDistancePerTick");
    }
    let ahead = r.optional::<u16>("ClearanceAhead");
    let source = r
        .optional::<ClearanceSource>("ClearanceSource")
        .unwrap_or_default();
    if ahead.is_none()
        && let Some(field) = fields.get("ClearanceSource")
    {
        r.report(field, "ClearanceSource requires ClearanceAhead");
    }
    let opts = MotionOptions {
        suspension,
        straight_factor: r.optional::<Fixed>("StraightFactor").map(|v| v.0),
        recovery: rate.map(|v| Recovery {
            distance_per_tick: v.0,
            minimum: minimum.unwrap_or(0),
        }),
        lookahead: ahead.map(|v| Clearance {
            steps: u8::try_from(v).unwrap_or(0),
            source,
        }),
        departure_fraction: r.optional::<Fixed>("DepartureFraction").map(|v| v.0),
    };
    if !opts.valid(mode, motion)
        && let Some(field) = [
            "RideHeight",
            "StraightFactor",
            "RecoveryDistancePerTick",
            "ClearanceAhead",
            "DepartureFraction",
        ]
        .iter()
        .find_map(|k| fields.get(*k))
    {
        r.report(field,"invalid motion response: Ground ride height (0,16], acceleration (0,height], damping (0,1), StraightFactor (0,16], Teleport recovery rate (0,64], Flight requires positive lift and height, ClearanceAhead 1..16, DepartureFraction (0,1]");
    }
    opts
}
