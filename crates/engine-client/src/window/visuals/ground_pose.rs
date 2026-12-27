// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-only smoothing of the analytic ground gradient.
use crate::{
    presentation::can_interpolate,
    visuals::{VoxelOverrides, voxel::pose::ground_gradient},
};
use engine_map::{CellCoord, StaticMap, SurfaceId, SurfaceNode, matching_edge, sample_ramp};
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
        contact: Option<(&StaticMap, i64)>,
    ) -> Option<([i16; 2], [i16; 2])> {
        if entity.layer != Layer::Ground {
            return None;
        }
        let old = self.observations.get(&entity.handle).copied();
        if let Some(old) = old
            && old.frame == frame
            && can_interpolate(&old.entity, entity)
        {
            return Some((old.previous, old.current));
        }
        let target = contact
            .filter(|(_, radius)| *radius > 0)
            .and_then(|(map, radius)| contact_gradient(map, entity, radius))
            .or_else(|| ramp.and_then(|ramp| ground_gradient(ramp, entity.x, entity.y)))
            .unwrap_or([0, 0]);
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

const ONE: i64 = 1 << 32;

/// Measure the contact plane across the hull, not across a cliff or a gap.
/// The half-cell radius bound allows at most one neighbor on each axis.
fn contact_gradient(map: &StaticMap, entity: &Entity, radius: i64) -> Option<[i16; 2]> {
    let surface = SurfaceId(entity.surface_id);
    let cell = CellCoord {
        x: entity.x.div_euclid(ONE) as i32,
        y: entity.y.div_euclid(ONE) as i32,
    };
    let center = map.surface_cell(SurfaceNode { surface, cell })?;
    let local = [entity.x.rem_euclid(ONE), entity.y.rem_euclid(ONE)];
    if center.ramp == 0 && local.iter().all(|&u| (radius..=ONE - radius).contains(&u)) {
        return Some([0, 0]);
    }
    let mut gradient = [0; 2];
    for axis in 0..2 {
        let sample = |distance: i64| {
            let mut point = local;
            point[axis] += distance;
            let mut plane = center;
            let mut offset = distance;
            if !(0..=ONE).contains(&point[axis]) {
                let negative = point[axis] < 0;
                let step = if negative { -1 } else { 1 };
                let neighbor = if axis == 0 {
                    cell.x.checked_add(step).map(|x| CellCoord { x, ..cell })
                } else {
                    cell.y.checked_add(step).map(|y| CellCoord { y, ..cell })
                };
                let adjacent =
                    neighbor.and_then(|cell| map.surface_cell(SurfaceNode { surface, cell }));
                if let Some(other) = adjacent.filter(|other| {
                    matching_edge(
                        (center.height, center.ramp),
                        (other.height, other.ramp),
                        axis + 2 * usize::from(negative),
                    )
                }) {
                    point[axis] -= i64::from(step) * ONE;
                    plane = other;
                } else {
                    point[axis] = point[axis].clamp(0, ONE);
                    offset = point[axis] - local[axis];
                }
            }
            let z = sample_ramp(
                plane.height,
                plane.ramp,
                point[0],
                point[1],
                engine_math::TERRAIN_LEVEL_Q32,
            )?
            .height;
            Some((offset, z))
        };
        let (lo, z0) = sample(-radius)?;
        let (hi, z1) = sample(radius)?;
        let slope = (z1 - z0) * 8192 / (hi - lo);
        gradient[axis] = i16::try_from(if axis == 0 { slope } else { -slope }).ok()?;
    }
    Some(gradient)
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
    height_above_ground: Option<u32>,
) -> VoxelOverrides {
    overrides.height_above_ground = height_above_ground;
    overrides.ground_gradient = slope;
    overrides.body_rock = rock;
    overrides
}

/// Displace the visible parts together. The receiver, wake and grid lease stay put.
pub(super) fn flotation(
    entity: &Entity,
    frame: &engine_render_proto::RenderFramePacket,
    host: Option<&crate::session::SessionHost>,
    def: &crate::visuals::VisualDef,
) -> f32 {
    let Some(style) = def.vehicle_motion.and_then(|m| m.float) else {
        return 0.;
    };
    if entity.layer != Layer::Ground {
        return 0.;
    }
    if let Some(test) = style.condition
        && let Some(observer) = frame.observer
        && entity.identity.controlled_by(observer)
        && !host
            .zip(engine_sim::EntityId::from_wire(entity.handle.0))
            .is_some_and(|(h, id)| {
                h.sim()
                    .observe_entity_condition(engine_sim::HouseId(observer), id, test, &mut 256)
                    .unwrap_or(false)
            })
    {
        return 0.;
    }
    let period = u64::from(style.period.max(1));
    let phase = frame.frame.wrapping_add(entity.handle.0) % period;
    (f32::from(style.height)
        + f32::from(style.amplitude) * (std::f32::consts::TAU * phase as f32 / period as f32).sin())
        / 256.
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
            identity: engine_render_proto::Identity::trusted(0),
            template_id: 0,
            blueprint_pending: false,
            health: None,
            turret_facing: None,
            teleport_seq: Some(1),
        }
    }

    #[test]
    fn finite_hull_crosses_both_seams_but_never_bridges_a_cliff() {
        let map = StaticMap::from_cells(
            [(0, 0, 0), (1, 0, 1), (2, 1, 0), (3, 5, 0)]
                .map(|(x, height, ramp)| {
                    (
                        CellCoord { x, y: 0 },
                        engine_map::TerrainCell {
                            height,
                            ramp,
                            edges: 15,
                            blocked: false,
                            land_type: 0,
                        },
                    )
                })
                .to_vec(),
        )
        .unwrap();
        let slope = ground_gradient(1, 0, 0).unwrap()[0];
        let read = |x| contact_gradient(&map, &Entity { x, ..entity() }, ONE / 4).unwrap();
        assert_eq!(read(ONE / 2), [0, 0]);
        assert_eq!(read(ONE), [slope / 2, 0]);
        assert_eq!(read(ONE + ONE / 2), [slope, 0]);
        assert_eq!(read(2 * ONE), [slope / 2, 0]);
        assert_eq!(read(3 * ONE - 1), [0, 0]);
        assert_eq!(read(3 * ONE), [0, 0]);
        for seam in [ONE, 2 * ONE] {
            assert!((read(seam - 1)[0] - read(seam + 1)[0]).abs() <= 1);
        }
    }

    #[test]
    fn slope_transitions_are_smoothed_and_teleports_snap() {
        let mut poses = GroundPoses::default();
        let mut unit = entity();
        assert_eq!(
            poses.observe(&unit, 1, Some(0), None),
            Some(([0, 0], [0, 0]))
        );
        let target = ground_gradient(1, unit.x, unit.y).unwrap();
        let (previous, current) = poses.observe(&unit, 2, Some(1), None).unwrap();
        assert_eq!(previous, [0, 0]);
        assert!(current[0] > 0 && current[0] < target[0]);
        assert_eq!(interpolate(previous, current, 0.0), previous);
        assert_eq!(interpolate(previous, current, 1.0), current);
        assert!(interpolate(previous, current, 0.5)[0] < current[0]);
        let (_, next) = poses.observe(&unit, 3, Some(1), None).unwrap();
        assert!(next[0] > current[0] && next[0] < target[0]);
        unit.teleport_seq = Some(2);
        assert_eq!(
            poses.observe(&unit, 4, Some(0), None),
            Some(([0, 0], [0, 0]))
        );
        unit.layer = Layer::Air;
        assert!(poses.observe(&unit, 5, Some(1), None).is_none());
        poses.retain_frame(5);
        assert!(poses.observations.is_empty());
    }
}
