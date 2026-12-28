// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Committed logical cues. Coordinates are captured in Q32.32 world cells.

use crate::{Handle, Layer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub x: i64,
    pub y: i64,
    pub z: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pose {
    pub position: Point,
    pub layer: Layer,
    pub surface_id: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChargePhase {
    Started,
    Ready,
    Interrupted,
}
/// One committed hit, with both sides of the health transition. Never infer
/// threshold crossings from two frames (healing and several hits can interleave).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    /// A hostile hit committed against this observer. Reveals no attacker.
    pub alerts_owner: bool,
    /// A hostile hit against an ally visible to this observer.
    pub alerts_ally: bool,
    pub warhead: Option<u32>,
    pub previous: i64,
    pub current: i64,
    pub maximum: i64,
}

/// Logical events carry identities and poses, never asset or audio decisions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CueKind {
    Assisted {
        source: Handle,
        source_template: u32,
        source_pose: Pose,
        ability: u32,
        facing: u16,
        receiver: Handle,
        destination: Pose,
    },
    Charge {
        source: Handle,
        source_template: u32,
        source_pose: Pose,
        ability: u32,
        phase: ChargePhase,
    },
    Distributed {
        source: Handle,
        source_template: u32,
        ability: u32,
        origin: Option<Handle>,
        source_pose: Pose,
        target: Option<Handle>,
        aim: Pose,
    },
    WeaponFired {
        /// Zero-based index of this committed shot in its operation.
        burst_index: u16,
        port: Option<u8>,
        source: Handle,
        source_template: u32,
        ability: u32,
        source_pose: Pose,
        facing: u16,
        target: Option<Handle>,
        aim: Pose,
    },
    ProjectileLaunched {
        projectile: Handle,
        template: u32,
        source: Handle,
        source_pose: Pose,
        source_facing: u16,
        target: Option<Handle>,
        pose: Pose,
        aim: Point,
    },
    ProjectileArrived {
        /// Land code at confirmed contact, independent of the flight pose.
        contact_land: Option<u8>,
        projectile: Handle,
        template: u32,
        pose: Pose,
        target: Option<Handle>,
    },
    EntityDestroyed {
        /// Present only for an observed direct contact and an identified mover.
        contact_source: Option<Handle>,
        ability: Option<u32>,
        entity: Handle,
        template: u32,
        pose: Option<Pose>,
        warhead: Option<u32>,
    },
    /// A successful topology replacement. Observer snapshots redact the old
    /// handle and pose after validating visibility; unrestricted captures retain them.
    EntityTransformed {
        old_entity: Option<Handle>,
        old_template: u32,
        old_pose: Option<Pose>,
        new_entity: Handle,
        new_template: u32,
        new_pose: Pose,
    },
    DamageApplied {
        entity: Handle,
        template: u32,
        pose: Option<Pose>,
        hit: Hit,
    },
    /// A committed non-projectile point emission. Carries no creator or intended target.
    Emitted {
        entity: Handle,
        template: u32,
        pose: Pose,
    },
    UnitProduced {
        entity: Handle,
        template: u32,
        pose: Pose,
        factory: Handle,
    },
    BlueprintPlaced {
        factory: Option<Handle>,
        entity: Handle,
        template: u32,
        pose: Pose,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cue {
    pub frame: u64,
    /// Zero-based order in the observed frame, including other cue kinds.
    pub sequence: u32,
    pub kind: CueKind,
}

/// A presentation-owned mapping of a logical cue to an audio asset ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioTrigger {
    pub frame: u64,
    pub sequence: u32,
    pub sound: u32,
    pub position: Point,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CueFrame {
    pub frame: u64,
    pub cues: Vec<Cue>,
    /// Empty unless a presentation-side audio mapping was supplied.
    pub audio_triggers: Vec<AudioTrigger>,
    /// Cues discarded at capture because its configured capacity was reached.
    pub dropped: usize,
}
