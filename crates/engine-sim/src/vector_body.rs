// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Shared free-space integration, swept collision and pose publication.
use super::*;
use vector_collision::SweepResult;
use vector_motion::{Vector3, VectorKinematics, VectorParams, VectorState};

#[cfg(test)]
mod lifecycle_tests;

pub(super) struct Body {
    state: VectorState,
    reached: bool,
    origin: SpatialPose,
}

impl Body {
    pub(super) fn advance(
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

    pub(super) fn pose(&self) -> SpatialPose {
        SpatialPose {
            position: Position {
                x: SimFixed::from_bits(self.state.position.x),
                y: SimFixed::from_bits(self.state.position.y),
            },
            z: SimFixed::from_bits(self.state.position.z),
            ..self.origin
        }
    }

    pub(super) fn state(&self) -> VectorState {
        self.state
    }
    pub(super) fn proposal(&self) -> (SpatialPose, VectorKinematics) {
        (self.pose(), self.state.kinematics())
    }
    pub(super) fn reached(&self) -> bool {
        self.reached
    }
    pub(super) fn set_position(&mut self, pose: SpatialPose) {
        self.state.position = Vector3 {
            x: pose.position.x.to_bits(),
            y: pose.position.y.to_bits(),
            z: pose.z.to_bits(),
        };
    }
    pub(super) fn set_velocity(&mut self, velocity: Vector3) {
        self.state.velocity = velocity;
    }
    pub(super) fn sweep(
        &mut self,
        sim: &Sim,
        proposed: SpatialPose,
        profile: &engine_schema::VectorMotionDef,
        ignored: &[SlotHandle],
        budget: &mut usize,
        exhausted: &mut bool,
    ) -> SweepResult {
        let result = vector_collision::sweep(
            sim,
            self.origin,
            proposed,
            &profile.blocked_by_tags,
            profile.blocked_by_terrain,
            ignored,
            budget,
        );
        match result {
            SweepResult::Exhausted => *exhausted = true,
            SweepResult::Hit { pose, .. } => self.set_position(pose),
            SweepResult::Clear => {}
        }
        result
    }
}
