// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-only smoothing of the analytic ground gradient.
use crate::{
    presentation::can_interpolate,
    visuals::{VoxelOverrides, voxel::pose::ground_gradient},
};
use engine_render_proto::{Entity, Handle, Layer};
use std::collections::HashMap;

#[derive(Clone, Copy)]
struct Observation {
    entity: Entity,
    frame: u64,
    previous: [i16; 2],
    current: [i16; 2],
}

#[derive(Clone, Default)]
pub(super) struct GroundPoses {
    observations: HashMap<Handle, Observation>,
}

impl GroundPoses {
    pub fn observe(
        &mut self,
        entity: &Entity,
        frame: u64,
        ramp: Option<u8>,
    ) -> Option<([i16; 2], [i16; 2])> {
        if entity.layer != Layer::Ground {
            return None;
        }
        let target = ramp
            .and_then(|ramp| ground_gradient(ramp, entity.x, entity.y))
            .unwrap_or([0, 0]);
        let old = self.observations.get(&entity.handle).copied();
        if let Some(old) = old
            && old.frame == frame
            && can_interpolate(&old.entity, entity)
        {
            return Some((old.previous, old.current));
        }
        let previous = old
            .filter(|old| {
                old.frame.checked_add(1) == Some(frame)
                    && old.entity.template_id == entity.template_id
                    && can_interpolate(&old.entity, entity)
            })
            .map_or(target, |old| old.current);
        let current = std::array::from_fn(|i| {
            let delta = i32::from(target[i]) - i32::from(previous[i]);
            let step = if delta.abs() < 3 { delta } else { delta / 3 };
            (i32::from(previous[i]) + step) as i16
        });
        self.observations.insert(
            entity.handle,
            Observation {
                entity: *entity,
                frame,
                previous,
                current,
            },
        );
        Some((previous, current))
    }

    pub fn retain_frame(&mut self, frame: u64) {
        self.observations.retain(|_, value| value.frame == frame);
    }
}

pub(super) fn interpolate(previous: [i16; 2], current: [i16; 2], alpha: f32) -> [i16; 2] {
    let alpha = alpha.clamp(0.0, 1.0);
    std::array::from_fn(|i| {
        (f32::from(previous[i]) + (i32::from(current[i]) - i32::from(previous[i])) as f32 * alpha)
            .round() as i16
    })
}

pub(super) fn with_ground(
    mut overrides: VoxelOverrides,
    slope: Option<[i16; 2]>,
    rock: Option<[i16; 2]>,
) -> VoxelOverrides {
    overrides.ground_gradient = slope;
    overrides.body_rock = rock;
    overrides
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity() -> Entity {
        Entity {
            handle: Handle(1),
            x: ONE / 2,
            y: ONE / 2,
            z: 0,
            layer: Layer::Ground,
            surface_id: 0,
            facing: 0,
            house: 0,
            template_id: 0,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: Some(1),
        }
    }

    const ONE: i64 = 1_i64 << 32;

    #[test]
    fn slope_transitions_are_smoothed_and_teleports_snap() {
        let mut poses = GroundPoses::default();
        let mut unit = entity();
        assert_eq!(poses.observe(&unit, 1, Some(0)), Some(([0, 0], [0, 0])));
        let target = ground_gradient(1, unit.x, unit.y).unwrap();
        let (previous, current) = poses.observe(&unit, 2, Some(1)).unwrap();
        assert_eq!(previous, [0, 0]);
        assert!(current[0] > 0 && current[0] < target[0]);
        assert_eq!(interpolate(previous, current, 0.0), previous);
        assert_eq!(interpolate(previous, current, 1.0), current);
        assert!(interpolate(previous, current, 0.5)[0] < current[0]);
        let (_, next) = poses.observe(&unit, 3, Some(1)).unwrap();
        assert!(next[0] > current[0] && next[0] < target[0]);
        unit.teleport_seq = Some(2);
        assert_eq!(poses.observe(&unit, 4, Some(0)), Some(([0, 0], [0, 0])));
        unit.layer = Layer::Air;
        assert!(poses.observe(&unit, 5, Some(1)).is_none());
        poses.retain_frame(5);
        assert!(poses.observations.is_empty());
    }
}
