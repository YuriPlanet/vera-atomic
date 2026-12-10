// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded observer-local visual state; never part of the simulation.
use crate::{
    session::SessionHost,
    sprite::{SpriteInstance, SpriteScene},
    terrain::TerrainIndex,
    visuals::{DebrisStyle, VisualAssets, VisualConfig, VisualError, VisualPose, VoxelOverrides},
};
use engine_map::{CellBounds, CellCoord};
use engine_render_proto::{
    Entity, Handle, Layer,
    fx::{Cue, CueKind, Point},
};
use std::collections::HashMap;

const MAX_DEBRIS: usize = 256;

#[derive(Clone, Copy)]
struct Fragment {
    template: u32,
    origin: [f32; 3],
    velocity: [f32; 3],
    frame: u64,
    duration: u16,
    facing: u16,
    spin: u16,
    tumble: bool,
    settle_ticks: u16,
    settle_template: Option<u32>,
    scale_percent: u16,
    surface: u16,
    landing: Option<(u16, [f32; 3])>,
    checked_tick: u16,
}

#[derive(Clone, Default)]
pub(super) struct Debris(Vec<Fragment>, Option<SurfaceIndex>);

#[derive(Clone, Default)]
struct SurfaceIndex(HashMap<(u16, i32, i32), Vec<SurfaceRect>>);

type SurfaceRect = ([i32; 4], i16);

pub(super) struct DrawContext<'a> {
    pub bounds: Option<CellBounds>,
    pub frame: u64,
    pub terrain: Option<&'a TerrainIndex>,
    pub host: Option<&'a SessionHost>,
}

impl SurfaceIndex {
    fn new(host: &SessionHost) -> Self {
        let mut result = Self::default();
        for span in &host.rules().surface_spans {
            for y in span.from.1.div_euclid(64)..=span.to.1.div_euclid(64) {
                for x in span.from.0.div_euclid(64)..=span.to.0.div_euclid(64) {
                    result.0.entry((span.surface_id, x, y)).or_default().push((
                        [span.from.0, span.from.1, span.to.0, span.to.1],
                        span.height,
                    ));
                }
            }
        }
        result
    }
    fn height(&self, surface: u16, cell: CellCoord) -> Option<i16> {
        self.0
            .get(&(surface, cell.x.div_euclid(64), cell.y.div_euclid(64)))?
            .iter()
            .find_map(|(r, height)| {
                ((r[0]..=r[2]).contains(&cell.x) && (r[1]..=r[3]).contains(&cell.y))
                    .then_some(*height)
            })
    }
}

impl Debris {
    pub(super) fn copy_transients(&mut self, previous: &Self) {
        self.0.clone_from(&previous.0);
        self.1 = None;
    }
    pub(super) fn count(&self) -> usize {
        self.0.len()
    }

    pub(super) fn retain_at(&mut self, frame: u64) {
        self.0.retain(|entry| {
            frame.saturating_sub(entry.frame)
                < entry.landing.map_or(
                    u64::from(entry.duration) + u64::from(entry.settle_ticks),
                    |(tick, _)| u64::from(tick) + u64::from(entry.settle_ticks),
                )
        });
    }

    pub(super) fn capture(
        &mut self,
        cue: &Cue,
        point: Point,
        style: DebrisStyle,
        allowance: usize,
    ) -> usize {
        let count = usize::from(style.count)
            .min(MAX_DEBRIS.saturating_sub(self.0.len()))
            .min(allowance);
        for index in 0..count {
            let seed = engine_math::mix_u64(
                cue.frame ^ u64::from(cue.sequence).rotate_left(32) ^ index as u64,
            );
            let angle = f32::from(seed as u16) * std::f32::consts::TAU / 65_536.0;
            let speed = f32::from(style.speed) / 256.0;
            self.0.push(Fragment {
                template: style.template,
                origin: super::world(point),
                velocity: [
                    angle.cos() * speed,
                    angle.sin() * speed,
                    speed * (1.0 + f32::from((seed >> 16) as u8) / 255.0),
                ],
                frame: cue.frame,
                duration: style.ticks,
                facing: seed as u16,
                spin: ((seed >> 32) as u16 % 2048) + 256,
                tumble: style.tumble,
                settle_ticks: style.settle_ticks,
                settle_template: style.settle_template,
                scale_percent: style.scale_percent,
                surface: cue_surface(cue),
                landing: None,
                checked_tick: 0,
            });
        }
        usize::from(style.count) - count
    }

    pub(super) fn append(
        &mut self,
        config: &VisualConfig,
        assets: &mut VisualAssets,
        sprites: &mut SpriteScene,
        context: DrawContext<'_>,
    ) -> Result<(), VisualError> {
        let DrawContext {
            bounds,
            frame,
            terrain,
            host,
        } = context;
        if self.1.is_none()
            && self
                .0
                .iter()
                .any(|entry| entry.settle_ticks != 0 && entry.surface != 0)
            && let Some(host) = host
        {
            self.1 = Some(SurfaceIndex::new(host));
        }
        for entry in &mut self.0 {
            if !assets.has_template(entry.template) {
                continue;
            }
            if config
                .definition(entry.template)
                .is_none_or(|def| !matches!(&def.kind, crate::visuals::VisualKind::Vxl { .. }))
            {
                continue;
            }
            let elapsed = frame.saturating_sub(entry.frame);
            if entry.settle_ticks != 0 && entry.landing.is_none() {
                let until = elapsed.min(u64::from(entry.duration.saturating_sub(1))) as u16;
                entry.landing = (entry.checked_tick.saturating_add(1)..=until).find_map(|tick| {
                    let mut position = flight(entry, f32::from(tick));
                    let floor = floor_height(
                        host,
                        self.1.as_ref(),
                        terrain,
                        entry.surface,
                        entry.origin,
                        position,
                    );
                    (position[2] <= floor).then(|| {
                        position[2] = floor;
                        (tick, position)
                    })
                });
                entry.checked_tick = until;
            }
            let landed = entry
                .landing
                .filter(|(tick, _)| elapsed >= u64::from(*tick));
            if let Some((tick, _)) = landed
                && elapsed >= u64::from(tick) + u64::from(entry.settle_ticks)
            {
                continue;
            }
            if landed.is_none() && elapsed >= u64::from(entry.duration) {
                continue;
            }
            let t = elapsed as f32;
            let position = landed.map_or_else(
                || {
                    let mut position = flight(entry, t);
                    if entry.settle_ticks == 0 {
                        position[2] = position[2].max(entry.origin[2]);
                    }
                    position
                },
                |(_, position)| position,
            );
            if bounds.is_none_or(|bounds| {
                bounds
                    .index(CellCoord {
                        x: position[0].floor() as i32,
                        y: position[1].floor() as i32,
                    })
                    .is_none()
            }) {
                continue;
            }
            let pose_tick = landed.map_or(elapsed, |(tick, _)| u64::from(tick));
            let entity = Entity {
                handle: Handle(u64::MAX),
                x: 0,
                y: 0,
                z: 0,
                layer: Layer::Ground,
                surface_id: 0,
                facing: entry
                    .facing
                    .wrapping_add(entry.spin.wrapping_mul(pose_tick as u16)),
                house: 0,
                template_id: landed
                    .and(entry.settle_template)
                    .filter(|&template| {
                        assets.has_template(template)
                            && config.definition(template).is_some_and(|def| {
                                matches!(def.kind, crate::visuals::VisualKind::Vxl { .. })
                                    && def.remap == crate::visuals::Remap::None
                            })
                    })
                    .unwrap_or(entry.template),
                blueprint_pending: false,
                health: None,
                turret_facing: None,
                teleport_seq: None,
            };
            let orientation = entry.tumble.then(|| {
                let rotation = entry.spin.wrapping_mul(pose_tick as u16);
                (
                    entity.facing & 0xff00,
                    (rotation & 0x3f00) as i16,
                    rotation as i16 & !255,
                )
            });
            let resolved = assets.resolve_frame_with_voxel(
                config,
                &entity,
                VisualPose::Idle {
                    elapsed_frames: elapsed,
                },
                None,
                false,
                VoxelOverrides {
                    orientation,
                    ground_gradient: None,
                    body_rock: None,
                    firer: None,
                    scale_percent: (entry.scale_percent != 100).then_some(entry.scale_percent),
                },
            )?;
            sprites.instances.push(SpriteInstance {
                entity: entity.handle,
                frame: resolved.frame,
                position,
                opacity: resolved.opacity
                    * if entry.settle_ticks == 0 {
                        1.0 - t / f32::from(entry.duration)
                    } else {
                        1.0
                    },
                tint: [1.0; 3],
                lighting: [1.0; 4],
                primary: false,
                pickable: false,
                pick_through: true,
                depth_offset: 0.0,
                ignore_fog: false,
            });
        }
        Ok(())
    }
}

fn cue_surface(cue: &Cue) -> u16 {
    match cue.kind {
        CueKind::WeaponFired {
            source_pose: pose, ..
        }
        | CueKind::ProjectileLaunched { pose, .. }
        | CueKind::ProjectileArrived { pose, .. }
        | CueKind::UnitProduced { pose, .. }
        | CueKind::BlueprintPlaced { pose, .. } => pose.surface_id,
        CueKind::EntityDestroyed { pose, .. } | CueKind::DamageApplied { pose, .. } => {
            pose.map_or(0, |pose| pose.surface_id)
        }
        CueKind::EntityTransformed { new_pose, .. } => new_pose.surface_id,
    }
}

fn flight(entry: &Fragment, t: f32) -> [f32; 3] {
    [
        entry.origin[0] + entry.velocity[0] * t,
        entry.origin[1] + entry.velocity[1] * t,
        entry.origin[2] + entry.velocity[2] * t - 0.015 * t * t,
    ]
}

fn floor_height(
    host: Option<&SessionHost>,
    surfaces: Option<&SurfaceIndex>,
    terrain: Option<&TerrainIndex>,
    surface: u16,
    origin: [f32; 3],
    position: [f32; 3],
) -> f32 {
    let cell = CellCoord {
        x: position[0].floor() as i32,
        y: position[1].floor() as i32,
    };
    if surface != 0 {
        if let Some(host) = host {
            let node = engine_map::SurfaceNode {
                surface: engine_map::SurfaceId(surface),
                cell,
            };
            if let Some(cell) = host.map().surface_cell(node) {
                return f32::from(cell.height) * (13.0 / 32.0);
            }
        }
        if let Some(height) = surfaces.and_then(|index| index.height(surface, cell)) {
            return f32::from(height) * (13.0 / 32.0);
        }
        if host.is_none()
            && cell.x == origin[0].floor() as i32
            && cell.y == origin[1].floor() as i32
        {
            return origin[2];
        }
    }
    terrain
        .filter(|terrain| terrain.contains_cell(cell.x, cell.y))
        .map_or(origin[2], |terrain| {
            f32::from(terrain.height(cell.x, cell.y)) * (13.0 / 32.0)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render_proto::fx::{CueKind, Pose};

    #[test]
    fn debris_ini_rejects_unreachable_wreck_and_invalid_controls() {
        let rules =
            engine_schema::compile_ini("r", "[Entity:Tree]\n[Entity:Part]\n[Entity:Wreck]\n")
                .unwrap();
        let prefix = "[VisualEffects:Tree]\nDebris.Trigger=EntityDestroyed\nDebris.Visual=Part\n";
        let visuals = "[Visual:Part]\nKind=VXL\nImage=x.vxl\nHVA=x.hva\nPalette=x.pal\n[Visual:Wreck]\nKind=VXL\nImage=x.vxl\nHVA=x.hva\nPalette=x.pal\n";
        for fields in [
            "Debris.SettleVisual=Wreck\n",
            "Debris.Scale=0\n",
            "Debris.Scale=401\n",
            "Debris.Tumble=maybe\n",
            "Debris.SettleTicks=601\n",
        ] {
            assert!(
                VisualConfig::compile(
                    "v",
                    &format!("{prefix}{fields}{visuals}"),
                    &rules.rules,
                    &rules.symbols
                )
                .is_err(),
                "{fields}"
            );
        }
        assert!(VisualConfig::compile("v", &format!("{prefix}Debris.SettleVisual=Wreck\nDebris.SettleTicks=1\nDebris.Scale=35\n{visuals}"), &rules.rules, &rules.symbols).is_ok());
    }

    #[test]
    fn bridge_floor_uses_surface_index_before_ground_and_no_host_keeps_origin() {
        use engine_render_proto::{Cell, TerrainPacket};
        let terrain = TerrainIndex::new(&TerrainPacket {
            cells: vec![Cell {
                x: 1,
                y: 2,
                height: 1,
                blocked: false,
            }],
        });
        let mut surfaces = SurfaceIndex::default();
        surfaces.0.insert((7, 0, 0), vec![([1, 2, 1, 2], 5)]);
        let pos = [1.5, 2.5, 3.];
        assert_eq!(
            floor_height(None, Some(&surfaces), Some(&terrain), 7, pos, pos),
            5. * 13. / 32.
        );
        assert_eq!(floor_height(None, None, Some(&terrain), 7, pos, pos), 3.);
        assert_eq!(
            floor_height(None, None, Some(&terrain), 0, pos, pos),
            13. / 32.
        );
    }

    #[test]
    fn voxel_debris_has_a_bounded_lifetime_and_pool() {
        let rules =
            engine_schema::compile_ini("rules.ini", "[Entity:Tree]\n[Entity:Debris]\n").unwrap();
        let text = "[VisualEffects:Tree]\nDebris.Trigger=EntityDestroyed\nDebris.Visual=Debris\nDebris.Count=8\nDebris.Ticks=30\n[Visual:Debris]\nKind=VXL\nImage=x.vxl\nHVA=x.hva\nPalette=unittem.pal\n";
        let config =
            VisualConfig::compile("visuals.ini", text, &rules.rules, &rules.symbols).unwrap();
        let point = Point { x: 0, y: 0, z: 0 };
        let kind = CueKind::EntityDestroyed {
            entity: Handle(1),
            template: rules.symbols.template("Tree").unwrap().0,
            pose: Some(Pose {
                position: point,
                layer: Layer::Ground,
                surface_id: 0,
            }),
            warhead: None,
        };
        let style = config.debris(&kind).unwrap();
        let mut debris = Debris::default();
        let mut shared_limit = Debris::default();
        assert_eq!(
            shared_limit.capture(
                &Cue {
                    frame: 1,
                    sequence: 0,
                    kind
                },
                point,
                style,
                3
            ),
            5
        );
        assert_eq!(shared_limit.count(), 3);
        for sequence in 0..32 {
            let cue = Cue {
                frame: 1,
                sequence,
                kind,
            };
            assert_eq!(debris.capture(&cue, point, style, usize::MAX), 0);
        }
        assert_eq!(debris.0.len(), MAX_DEBRIS);
        assert_eq!(
            debris.capture(
                &Cue {
                    frame: 1,
                    sequence: 33,
                    kind
                },
                point,
                style,
                usize::MAX
            ),
            8
        );
        debris.retain_at(30);
        assert_eq!(debris.0.len(), MAX_DEBRIS);
        debris.retain_at(31);
        assert!(debris.0.is_empty());
    }
}
