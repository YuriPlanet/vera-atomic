// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared free-space integration, swept collision and pose publication.
use super::*;
use vector_collision::{ContactSurface, SweepResult};
use vector_motion::{Vector3, VectorKinematics, VectorParams, VectorState};

mod advance;
mod hash;
#[cfg(test)]
mod lifecycle_tests;
pub(crate) mod notifications;

/// Frame barrier at which a vector body advances.
#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MotionPhase {
    Body,
    Projectile,
}

/// Orthogonal source of the target used by the vector integrator.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum VectorGuidance {
    Inertial,
    Point(PointGuidance),
    TrackEntity(PointGuidance),
    Waypoints(WaypointGuidance),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct PointGuidance {
    pub aim: Position,
    pub aim_z: SimFixed,
    pub target: Option<SlotHandle>,
    /// Physical support of the aim sample. Airborne points have no node.
    pub aim_surface: Option<u16>,
    pub scatter_x: i64,
    pub scatter_y: i64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct PassRoute {
    pub target: CellCoord,
    pub return_edge: CellCoord,
    pub limit: u8,
    pub remaining: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct WaypointGuidance {
    pub pass: Option<PassRoute>,
    pub points: [CellCoord; MAX_WAYPOINTS],
    pub patrol: [u8; MAX_WAYPOINTS],
    pub head: u8,
    pub len: u8,
    pub arrivals: u64,
    pub cycles: u64,
    pub route: bool,
    pub approach_retry: bool,
    pub holding: CellCoord,
}

impl WaypointGuidance {
    pub(crate) fn new(pose: SpatialPose) -> Self {
        Self {
            pass: None,
            points: [CellCoord { x: 0, y: 0 }; MAX_WAYPOINTS],
            patrol: [u8::MAX; MAX_WAYPOINTS],
            head: 0,
            len: 0,
            arrivals: 0,
            cycles: 0,
            route: false,
            approach_retry: false,
            holding: pose.position.cell_floor(),
        }
    }
}

/// Policy applied when a swept body contacts the ground.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum GroundContactPolicy {
    LandToGrid,
    Impact,
    HoverClamp,
}

impl From<engine_schema::GroundContactPolicy> for GroundContactPolicy {
    fn from(policy: engine_schema::GroundContactPolicy) -> Self {
        match policy {
            engine_schema::GroundContactPolicy::LandToGrid => Self::LandToGrid,
            engine_schema::GroundContactPolicy::LandWhenIdle
            | engine_schema::GroundContactPolicy::HoverClamp => Self::HoverClamp,
        }
    }
}

/// Immutable launch context for an effect emitted when a body reaches a target.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LauncherContext {
    pub source: Option<SlotHandle>,
    pub caster_house: HouseId,
    pub origin_z: SimFixed,
    pub mirrored: bool,
    pub firepower: i64,
}

/// Canonical free-space state. Pose is stored once in EntityStore, not here.
#[derive(Clone, Copy, Debug)]
pub(crate) struct VectorBody {
    pub motion: VectorKinematics,
    pub profile: engine_schema::LocomotorId,
    pub age: u32,
    pub ground_facing: u16,
    pub phase: MotionPhase,
    pub guidance: VectorGuidance,
    pub ground_contact: GroundContactPolicy,
    pub explicit: bool,
    pub resume_on_landing: bool,
    pub blocked: bool,
    pub halted: bool,
    pub timed_out: bool,
    pub landing_cell: Option<CellCoord>,
    pub impact_target: Option<SlotHandle>,
    pub impact_cell: Option<CellCoord>,
    pub terminal: bool,
    pub spawned: bool,
    pub launcher: Option<LauncherContext>,
    pub service: Option<crate::air_flight::ServiceLease>,
    pub bounces_left: u8,
}

/// Transient, immutable-frame plan returned by one guidance policy.
pub(crate) struct VectorControl {
    pub vector: VectorState,
    pub params: Option<VectorParams>,
    pub target: Option<Vector3>,
    pub profile: engine_schema::LocomotorId,
    pub ignore: Option<SlotHandle>,
    pub sweep: bool,
    pub spawn: bool,
}

/// A proposed frame result; the shared loop publishes all poses before events.
#[derive(Clone, Copy)]
pub(crate) struct VectorUpdate {
    pub entity: SlotHandle,
    pub body: VectorBody,
    pub old: SpatialPose,
    pub pose: SpatialPose,
    pub reached: bool,
    pub hit: Option<(SpatialPose, Option<SlotHandle>, CellCoord)>,
    /// Concrete surface snapshot captured at the instant of the swept hit.
    pub hit_contact: Option<SurfaceTarget>,
    pub support: Option<engine_map::SurfaceNode>,
    pub desired_altitude: Option<i64>,
    pub spawn: bool,
    pub deferred: bool,
    pub boundary: bool,
    pub boundary_hold: bool,
}

impl VectorBody {
    pub(crate) fn facing(&self) -> u16 {
        match self.guidance {
            VectorGuidance::Point(_) | VectorGuidance::TrackEntity(_) => {
                vector_motion::vector_facing(self.motion.facing, 0)
            }
            VectorGuidance::Inertial | VectorGuidance::Waypoints(_) => self.ground_facing,
        }
    }

    pub(crate) fn new(
        profile: engine_schema::LocomotorId,
        _pose: SpatialPose,
        motion: VectorKinematics,
        phase: MotionPhase,
        guidance: VectorGuidance,
        ground_contact: GroundContactPolicy,
    ) -> Self {
        Self {
            motion,
            profile,
            age: 0,
            ground_facing: 0,
            phase,
            guidance,
            ground_contact,
            explicit: false,
            resume_on_landing: false,
            blocked: false,
            halted: false,
            timed_out: false,
            landing_cell: None,
            impact_target: None,
            impact_cell: None,
            terminal: false,
            spawned: false,
            launcher: None,
            service: None,
            bounces_left: 0,
        }
    }
}

#[derive(Default)]
pub(crate) struct Scratch {
    slots: Vec<u32>,
    slot_bits: storage::BitSet,
    pub(crate) notification_roots: Vec<(u64, u32, usize, usize)>,
    boundaries: Vec<SlotHandle>,
    pub(crate) updates: Vec<VectorUpdate>,
}

pub(crate) struct Body {
    state: VectorState,
    reached: bool,
    origin: SpatialPose,
}

impl Body {
    pub(crate) fn advance(
        origin: SpatialPose,
        state: VectorState,
        params: Option<VectorParams>,
        target: Option<Vector3>,
        age: u32,
    ) -> Self {
        let (state, reached) = if let Some(params) = params {
            let step = vector_motion::step(state, params, target, age);
            (step.state, step.reached)
        } else {
            (state, false)
        };
        Self {
            state,
            reached,
            origin,
        }
    }

    pub(crate) fn pose(&self) -> SpatialPose {
        SpatialPose {
            position: Position {
                x: SimFixed::from_bits(self.state.position.x),
                y: SimFixed::from_bits(self.state.position.y),
            },
            z: SimFixed::from_bits(self.state.position.z),
            ..self.origin
        }
    }

    pub(crate) fn proposal(&self) -> (SpatialPose, VectorKinematics) {
        (self.pose(), self.state.kinematics())
    }
    pub(crate) fn reached(&self) -> bool {
        self.reached
    }
    pub(crate) fn set_position(&mut self, pose: SpatialPose) {
        self.state.position = Vector3 {
            x: pose.position.x.to_bits(),
            y: pose.position.y.to_bits(),
            z: pose.z.to_bits(),
        };
    }
    pub(crate) fn sweep(
        &mut self,
        sim: &Sim,
        proposed: SpatialPose,
        (profile, launch_z): (&engine_schema::VectorMotionDef, Option<SimFixed>),
        context: (&[SlotHandle], Option<SlotHandle>),
        budget: &mut usize,
        exhausted: &mut bool,
    ) -> SweepResult {
        let result = vector_collision::sweep_with_support(
            sim,
            self.origin,
            proposed,
            &profile.blocked_by_tags,
            profile
                .blocked_by_terrain
                .then_some((profile.terrain_step, launch_z)),
            context,
            budget,
        );
        match result {
            SweepResult::Exhausted => *exhausted = true,
            SweepResult::Hit { pose, .. } => self.set_position(pose),
            SweepResult::Support { pose, .. } => self.set_position(pose),
            SweepResult::Clear => {}
        }
        result
    }
}
