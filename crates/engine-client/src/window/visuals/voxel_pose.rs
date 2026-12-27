// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only motion presentation observations, scoped to full handles.
use crate::{
    presentation::can_interpolate,
    visuals::{
        VisualConfig, VisualDef, VoxelOverrides,
        voxel::pose::{Quaternion, velocity_orientation},
    },
};
use engine_render_proto::{
    Entity, Handle, RenderFramePacket,
    fx::{Cue, CueKind},
};
use std::collections::HashMap;
#[cfg(test)]
mod motion_tests;
#[cfg(test)]
mod receiver_tests;
#[cfg(test)]
mod surface_tests;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Firer {
    pub template: u32,
    pub house: u32,
}

#[derive(Clone, Copy)]
struct Observation {
    entity: Entity,
    frame: u64,
    previous: Option<Quaternion>,
    current: Option<Quaternion>,
    firer: Option<Firer>,
}

#[derive(Clone, Default)]
pub(super) struct VoxelTracker {
    entries: HashMap<Handle, Observation>,
}

/// Facing is authoritative. Two consecutive visible samples are required for banking.
fn flight_pose(
    entity: &Entity,
    previous: Option<Entity>,
    (threshold, pitch, roll): (i64, i16, i16),
) -> Quaternion {
    let yaw = f32::from(entity.facing) * std::f32::consts::TAU / 65536.0;
    if entity.layer == engine_render_proto::Layer::Air
        && let Some(old) = previous.filter(|old| old.layer == entity.layer)
    {
        let dx = (i128::from(entity.x) - i128::from(old.x)) as f64;
        let dy = (i128::from(entity.y) - i128::from(old.y)) as f64;
        if dx.hypot(dy) > threshold as f64 {
            let turn = entity.facing.wrapping_sub(old.facing) as i16;
            return Quaternion::yaw_pitch(yaw, f32::from(pitch).to_radians())
                .with_roll(f32::from(roll * turn.signum()).to_radians());
        }
    }
    Quaternion::yaw_pitch(yaw, 0.0)
}

impl VoxelTracker {
    #[cfg(test)]
    fn observe(&mut self, config: &VisualConfig, frame: &RenderFramePacket, cues: &[Cue]) {
        self.observe_frame(config, frame, cues, None);
    }
    pub(super) fn observe_frame(
        &mut self,
        config: &VisualConfig,
        frame: &RenderFramePacket,
        cues: &[Cue],
        host: Option<&crate::session::SessionHost>,
    ) {
        let sim = host
            .map(|h| h.sim())
            .filter(|sim| sim.frame() == frame.frame);
        if !config.needs_voxel_tracking() {
            self.entries.retain(|_, item| item.frame == frame.frame);
            return;
        }
        // An owner is admitted only if that source is visible in this packet.
        // Full handles prevent a reused source slot from supplying another owner.
        let mut launches = HashMap::new();
        if cues.iter().any(|cue| {
            let CueKind::ProjectileLaunched {
                projectile,
                template,
                ..
            } = cue.kind
            else {
                return false;
            };
            cue.frame == frame.frame
                && config
                    .definition(template)
                    .and_then(|def| def.voxel_pose)
                    .is_some_and(|pose| pose.firers_palette)
                && frame
                    .entities
                    .iter()
                    .any(|entity| entity.handle == projectile && entity.template_id == template)
        }) {
            let owners: HashMap<_, _> = frame
                .entities
                .iter()
                .filter_map(|entity| {
                    Some((
                        entity.handle,
                        Firer {
                            template: entity.template_id,
                            house: entity.identity.known_house()?,
                        },
                    ))
                })
                .collect();
            for cue in cues {
                if cue.frame != frame.frame {
                    continue;
                }
                if let CueKind::ProjectileLaunched {
                    projectile,
                    template,
                    source,
                    ..
                } = cue.kind
                    && config
                        .definition(template)
                        .and_then(|def| def.voxel_pose)
                        .is_some_and(|pose| pose.firers_palette)
                    && let Some(owner) = owners.get(&source)
                {
                    launches.insert(projectile, (template, *owner));
                }
            }
        }
        for entity in &frame.entities {
            let Some(settings) = config
                .definition(entity.template_id)
                .and_then(|def| def.voxel_pose)
                .filter(|settings| settings.tracks_orientation() || settings.firers_palette)
            else {
                continue;
            };
            if let Some(old) = self.entries.get_mut(&entity.handle)
                && old.frame == frame.frame
                && old.entity.observed_key() == entity.observed_key()
                && old.entity.teleport_seq == entity.teleport_seq
            {
                if let Some((template, firer)) = launches.get(&entity.handle)
                    && *template == entity.template_id
                {
                    old.firer = Some(*firer);
                }
                continue;
            }
            let identity = self.entries.get(&entity.handle).copied().filter(|old| {
                old.entity.observed_key() == entity.observed_key()
                    && old.frame.checked_add(1) == Some(frame.frame)
            });
            let old = identity.filter(|old| can_interpolate(&old.entity, entity));
            let motion = || {
                old.and_then(|old| {
                    if old.entity.x == entity.x
                        && old.entity.y == entity.y
                        && old.entity.z != entity.z
                    {
                        let yaw = old.current.map_or(
                            f32::from(entity.facing) * std::f32::consts::TAU / 65536.0,
                            |rotation| rotation.angles().0 * std::f32::consts::TAU,
                        );
                        let pitch = if entity.z > old.entity.z {
                            std::f32::consts::FRAC_PI_2
                        } else {
                            -std::f32::consts::FRAC_PI_2
                        };
                        Some(Quaternion::yaw_pitch(yaw, pitch))
                    } else {
                        velocity_orientation(
                            [old.entity.x, old.entity.y, old.entity.z],
                            [entity.x, entity.y, entity.z],
                        )
                    }
                })
            };
            let current = if let Some(tilt) = settings.flight_tilt {
                Some(flight_pose(entity, old.map(|o| o.entity), tilt))
            } else if settings.velocity {
                sim.filter(|_| entity.identity.identified())
                    .and_then(|sim| {
                        sim.held_direction(engine_sim::EntityId::from_wire(entity.handle.0)?)
                    })
                    .and_then(|d| velocity_orientation([0; 3], d))
                    .or_else(motion)
                    .or_else(|| old.and_then(|old| old.current))
            } else {
                None
            };
            let previous =
                current.and_then(|current| old.and_then(|old| old.current).or(Some(current)));
            let firer = launches
                .get(&entity.handle)
                .filter(|(template, _)| *template == entity.template_id)
                .map(|(_, firer)| *firer)
                .or_else(|| identity.and_then(|old| old.firer));
            self.entries.insert(
                entity.handle,
                Observation {
                    entity: *entity,
                    frame: frame.frame,
                    previous,
                    current,
                    firer,
                },
            );
        }
        self.entries.retain(|_, item| item.frame == frame.frame);
    }

    pub fn orientation(&self, handle: Handle, alpha: f32) -> Option<(u16, i16, i16)> {
        let entry = self.entries.get(&handle)?;
        Some(
            entry
                .previous
                .unwrap_or(entry.current?)
                .slerp(entry.current?, alpha)
                .quantized(),
        )
    }

    pub fn firer(&self, handle: Handle) -> Option<Firer> {
        self.entries.get(&handle)?.firer
    }

    pub fn overrides(
        &self,
        def: &VisualDef,
        entity: &Entity,
        facing: u16,
        previous: Option<u16>,
        alpha: f32,
    ) -> VoxelOverrides {
        let Some(settings) = def.voxel_pose else {
            return VoxelOverrides::default();
        };
        let orientation = if settings.tracks_orientation() {
            self.orientation(entity.handle, if settings.slerp { alpha } else { 1.0 })
        } else if settings.slerp {
            previous.map(|old| {
                let angle = |heading: u16| {
                    Quaternion::yaw_pitch(f32::from(heading) * std::f32::consts::TAU / 65536.0, 0.0)
                };
                angle(old).slerp(angle(facing), alpha).quantized()
            })
        } else {
            None
        };
        VoxelOverrides {
            orientation,
            firer: self
                .firer(entity.handle)
                .map(|value| (value.template, value.house)),
            ..Default::default()
        }
    }
}
