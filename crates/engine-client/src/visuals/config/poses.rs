// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Choose the authored motion, firing or death window independently per part.
use super::*;

impl VisualDef {
    #[cfg(feature = "window")]
    pub(crate) fn is_fog_memory_building(&self) -> bool {
        matches!(self.depth_mode, ShpDepthMode::Building(_))
    }

    /// Pick this part's firing window independently, falling back to global idle time.
    pub fn pose(&self, now: u64, firing_started: Option<u64>) -> VisualPose {
        self.pose_with_motion(now, firing_started, None)
    }

    pub fn pose_with_motion(
        &self,
        now: u64,
        firing_started: Option<u64>,
        moving_since: Option<u64>,
    ) -> VisualPose {
        self.pose_on_surface(now, firing_started, moving_since, false)
    }

    pub fn pose_on_surface(
        &self,
        now: u64,
        firing_started: Option<u64>,
        moving_since: Option<u64>,
        wet: bool,
    ) -> VisualPose {
        if let Some(sequence) = &self.infantry {
            let fire = sequence.firing_action(false, false, false, wet);
            if let Some(elapsed) = firing_started.and_then(|start| now.checked_sub(start)) {
                if let Some(layout) = sequence.layout(fire) {
                    if elapsed < layout.duration() {
                        return VisualPose::Action {
                            action: fire,
                            elapsed_frames: elapsed,
                        };
                    }
                } else if self.fire.is_some_and(|layout| elapsed < layout.duration()) {
                    return VisualPose::Firing {
                        elapsed_frames: elapsed,
                    };
                }
            }
            let walk = if wet && sequence.layout(17).is_some() {
                17
            } else {
                3
            };
            if let Some(elapsed) = moving_since.and_then(|start| now.checked_sub(start)) {
                if let Some(pose) = sequence.action_pose(walk, elapsed) {
                    return pose;
                }
                if self.moving.is_some() {
                    return VisualPose::Moving {
                        elapsed_frames: elapsed,
                    };
                }
            }
            let ready = if sequence.layout(28).is_some() {
                28
            } else if wet && sequence.layout(16).is_some() {
                16
            } else {
                0
            };
            if let Some(pose) = sequence.action_pose(ready, now) {
                return pose;
            }
        }
        if let Some(elapsed) = firing_started.and_then(|started| now.checked_sub(started))
            && let Some(fire) = self.fire
            && elapsed < fire.duration()
        {
            VisualPose::Firing {
                elapsed_frames: elapsed,
            }
        } else if self.has_move()
            && let Some(elapsed) = moving_since.and_then(|started| now.checked_sub(started))
        {
            VisualPose::Moving {
                elapsed_frames: elapsed,
            }
        } else {
            VisualPose::Idle {
                elapsed_frames: now,
            }
        }
    }

    pub fn has_move(&self) -> bool {
        self.moving.is_some()
            || self.infantry.as_ref().is_some_and(|sequence| {
                sequence.layout(3).is_some() || sequence.layout(17).is_some()
            })
    }

    pub fn death_duration(&self) -> Option<u64> {
        self.death_duration_for(None)
    }

    pub fn death_duration_for(&self, warhead: Option<u32>) -> Option<u64> {
        self.death_layout(warhead)
            .map(FrameLayout::duration)
            .or_else(|| {
                self.infantry.as_ref().and_then(|sequence| {
                    [11, 20]
                        .into_iter()
                        .filter_map(|action| sequence.layout(action).map(FrameLayout::duration))
                        .max()
                })
            })
    }

    pub(crate) fn death_layout(&self, warhead: Option<u32>) -> Option<FrameLayout> {
        warhead
            .and_then(|id| self.inf_death_warheads.get(&id).copied())
            .or(self.inf_death)
    }

    pub(crate) fn layouts(&self) -> impl Iterator<Item = FrameLayout> {
        [Some(self.idle), self.moving, self.fire, self.inf_death]
            .into_iter()
            .flatten()
            .chain(self.inf_death_warheads.values().copied())
            .chain(self.connectivity.as_ref().map(Connectivity::layout))
            .chain(
                self.infantry
                    .iter()
                    .flat_map(|sequence| sequence.actions.iter().copied().flatten()),
            )
    }
}
