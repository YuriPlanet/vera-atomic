// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded observer-local visual state; never part of the simulation.
use crate::visuals::{
    FragmentArt as Part, FragmentImage as Image, FragmentLanding as Landing,
    FragmentMotion as Motion, FragmentSpread as Spread, FragmentVoxel as Voxel,
};
use crate::{
    session::SessionHost,
    sprite::{SpriteInstance, SpriteScene},
    terrain::TerrainIndex,
    visuals::{DebrisStyle, VisualAssets, VisualConfig, VisualError, VoxelOverrides},
};
use engine_map::{CellBounds, CellCoord};
use engine_render_proto::{
    Handle,
    fx::{Cue, CueKind, Point},
};
use std::collections::HashMap;

const MAX_DEBRIS: usize = 256;

#[derive(Clone, Copy)]
struct Fragment {
    settle_phase: super::phase::Phase,
    part: Part,
    origin: [f32; 3],
    position: [f32; 3],
    velocity: [f32; 3],
    frame: u64,
    facing: u16,
    spin: u16,
    settle_ticks: u16,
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
    pub fog: Option<&'a engine_render_proto::fog::FogView>,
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
    pub(super) fn copy_transients(&mut self, previous: &Self, same_clips: bool) {
        // Both materials may now reference the landing or trail catalog.
        self.0.clone_from(&previous.0);
        if !same_clips {
            self.0.retain(|e| {
                matches!(
                    e.part.image,
                    Image::Voxel {
                        voxel: Voxel::Visual(_),
                        ..
                    }
                ) && !matches!(e.part.landing, Landing::Clip(_))
                    && e.part.trail.is_none()
            });
        }
        self.1 = None;
    }
    pub(super) fn count(&self) -> usize {
        self.0.len()
    }

    pub(super) fn retime(&mut self, cfg: &VisualConfig, now: u64, rate: Option<usize>) {
        for entry in &mut self.0 {
            if let (Some((tick, _)), Landing::Clip(id)) = (entry.landing, entry.part.landing) {
                let age = now
                    .saturating_sub(entry.frame)
                    .saturating_sub(u64::from(tick));
                entry
                    .settle_phase
                    .retime_clip(age, &cfg.animations.clips[id], rate);
            }
        }
    }
    pub(super) fn refresh_landing_durations(&mut self, config: &VisualConfig) {
        for entry in &mut self.0 {
            if let Landing::Clip(id) = entry.part.landing {
                entry.settle_ticks = config.animations.clips[id].duration() as u16;
            }
        }
    }

    pub(super) fn retain_at(&mut self, frame: u64) {
        self.0.retain(|entry| {
            let age = frame.saturating_sub(entry.frame);
            if let Some((tick, _)) = entry.landing {
                entry
                    .settle_phase
                    .elapsed(age.saturating_sub(u64::from(tick)))
                    < u64::from(entry.settle_ticks)
            } else {
                age < u64::from(entry.part.motion.ticks) + u64::from(entry.settle_ticks)
            }
        });
    }

    pub(super) fn capture(
        &mut self,
        cue: &Cue,
        point: Point,
        style: DebrisStyle,
        config: &VisualConfig,
        allowance: usize,
    ) -> usize {
        let min = style.min_count;
        let requested = {
            min + (engine_math::mix_u64(cue.frame ^ u64::from(cue.sequence))
                % u64::from((style.count - min).max(1))) as u8
        };
        let choices = &config.animations.fragments.choices[style.choices];
        let count = usize::from(requested)
            .min(MAX_DEBRIS.saturating_sub(self.0.len()))
            .min(allowance);
        for index in 0..count {
            let seed = engine_math::mix_u64(
                cue.frame ^ u64::from(cue.sequence).rotate_left(32) ^ index as u64,
            );
            let part = choices[(seed % choices.len() as u64) as usize];
            let settle_ticks = match part.landing {
                Landing::Fade => 0,
                Landing::Rest { ticks, .. } => ticks,
                Landing::Clip(id) => config.animations.clips[id].duration() as u16,
            };
            let origin = super::world(point);
            let mut position = origin;
            position[2] += f32::from(part.motion.lift) / 256.;
            let spin = ((seed >> 32) as u16 % 2048) + 256;
            let spin = match part.image {
                Image::Voxel { spin_scale, .. } => (f32::from(spin) * spin_scale).round() as u16,
                Image::Sheet { .. } => spin,
            };
            self.0.push(Fragment {
                settle_phase: Default::default(),
                part,
                origin,
                position,
                velocity: launch(part.motion, seed),
                frame: cue.frame,
                facing: seed as u16,
                spin,
                settle_ticks,
                surface: cue_surface(cue),
                landing: None,
                checked_tick: 0,
            });
        }
        usize::from(requested) - count
    }

    pub(super) fn append(
        &mut self,
        config: &VisualConfig,
        assets: &mut VisualAssets,
        sprites: &mut SpriteScene,
        context: DrawContext<'_>,
        pool: &mut super::animation_pool::Pool,
    ) -> Result<usize, VisualError> {
        let mut drops = 0;
        let first_trail = pool.len();
        let DrawContext {
            fog,
            bounds,
            frame,
            terrain,
            host,
        } = context;
        if self.1.is_none()
            && self.0.iter().any(|entry| entry.surface != 0)
            && let Some(host) = host
        {
            self.1 = Some(SurfaceIndex::new(host));
        }
        for entry in &mut self.0 {
            let elapsed = frame.saturating_sub(entry.frame);
            if entry.landing.is_none() {
                let until =
                    elapsed.min(u64::from(entry.part.motion.ticks.saturating_sub(1))) as u16;
                let surface = entry.surface;
                let origin = entry.origin;
                for tick in (entry.checked_tick + 1)..=until {
                    entry.checked_tick = tick;
                    let previous_z = entry.position[2];
                    if entry.step(|position| {
                        let base =
                            floor_height(host, self.1.as_ref(), terrain, surface, origin, position);
                        let cell = CellCoord {
                            x: position[0].floor() as i32,
                            y: position[1].floor() as i32,
                        };
                        if surface != 0
                            || previous_z <= base
                            || position[2] >= previous_z
                            || fog.is_some_and(|f| {
                                f.get(cell.x, cell.y) != engine_render_proto::fog::FogCell::Visible
                            })
                        {
                            return base;
                        }
                        let Some(h) = host else {
                            return base;
                        };
                        h.map()
                            .additional_surface_cells_at(cell)
                            .filter(|item| h.sim().surface_enabled(item.node))
                            .map(|item| f32::from(item.terrain.height) * (13.0 / 32.0))
                            .filter(|&z| z <= previous_z)
                            .fold(base, f32::max)
                    }) {
                        entry.landing = Some((tick, entry.position));
                        if let Landing::Clip(id) = entry.part.landing
                            && elapsed - u64::from(tick) < u64::from(entry.settle_ticks)
                            && bounds.is_some_and(|area| {
                                area.index(CellCoord {
                                    x: entry.position[0].floor() as i32,
                                    y: entry.position[1].floor() as i32,
                                })
                                .is_some()
                            })
                        {
                            pool.start_clip(
                                &config.animations.clips[id].name,
                                frame,
                                u32::from(entry.facing),
                                entry.position,
                            );
                        }
                        break;
                    }
                    if let Some((clip, interval)) = entry.part.trail
                        && (entry.frame + u64::from(tick)).is_multiple_of(u64::from(interval))
                        && elapsed - u64::from(tick) < config.animations.clips[clip].duration()
                    {
                        drops += pool.emit(
                            clip,
                            entry.frame + u64::from(tick),
                            entry.position,
                            u32::from(entry.facing),
                        );
                    }
                }
            }
            let landed = entry
                .landing
                .filter(|(tick, _)| elapsed >= u64::from(*tick));
            if let Some((tick, _)) = landed
                && entry.settle_phase.elapsed(elapsed - u64::from(tick))
                    >= u64::from(entry.settle_ticks)
            {
                continue;
            }
            if landed.is_none() && elapsed >= u64::from(entry.part.motion.ticks) {
                continue;
            }
            let position = entry.position;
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
            use crate::sprite::DisplayBand;
            let mut band = if landed.is_some() {
                DisplayBand::Ground
            } else {
                DisplayBand::Air
            };
            let resolved = match (landed, entry.part.landing, entry.part.image) {
                (Some((tick, _)), Landing::Clip(id), _) => {
                    band = config.animations.clips[id]
                        .visual
                        .display_layer
                        .unwrap_or(DisplayBand::Air);
                    let age = entry.settle_phase.elapsed(elapsed - u64::from(tick));
                    assets.resolve_animation(config, id, age)?
                }
                (_, _, Image::Sheet { clip, delay }) => {
                    band = config.animations.clips[clip]
                        .visual
                        .display_layer
                        .unwrap_or(band);
                    let ticks = delay[0] + entry.facing % (delay[1] - delay[0] + 1);
                    assets.resolve_animation(config, clip, elapsed / u64::from(ticks))?
                }
                (
                    _,
                    rest,
                    Image::Voxel {
                        voxel,
                        tumble,
                        scale_percent,
                        ..
                    },
                ) => {
                    let available = |id| {
                        assets.has_template(id)
                            && config.definition(id).is_some_and(|def| {
                                matches!(def.kind, crate::visuals::VisualKind::Vxl { .. })
                                    && def.remap == crate::visuals::Remap::None
                            })
                    };
                    let voxel = match (landed, rest) {
                        (
                            Some(_),
                            Landing::Rest {
                                template: Some(id), ..
                            },
                        ) if available(id) => Voxel::Visual(id),
                        _ if matches!(voxel,Voxel::Visual(id) if !available(id)) => continue,
                        _ => voxel,
                    };
                    let pose_tick = landed.map_or(elapsed, |(tick, _)| u64::from(tick));
                    let rotation = entry.spin.wrapping_mul(pose_tick as u16);
                    let facing = entry.facing.wrapping_add(rotation);
                    let orientation = tumble.then_some({
                        (
                            facing & 0xff00,
                            (rotation & 0x3f00) as i16,
                            rotation as i16 & !255,
                        )
                    });
                    assets.resolve_fragment(
                        config,
                        voxel,
                        elapsed,
                        facing,
                        VoxelOverrides {
                            orientation,
                            scale_percent: (scale_percent != 100).then_some(scale_percent),
                            ..Default::default()
                        },
                    )?
                }
            };
            sprites.instances.push(SpriteInstance {
                entity: Handle(u64::MAX),
                frame: resolved.frame,
                position,
                opacity: resolved.opacity
                    * if entry.settle_ticks == 0 {
                        1.0 - elapsed as f32 / f32::from(entry.part.motion.ticks)
                    } else {
                        1.0
                    },
                tint: [1.0; 3],
                lighting: [1.0; 4],
                primary: false,
                pickable: false,
                pick_through: true,
                band,
                depth_offset: 0.0,
                color_mask: [0; 3],
                ignore_fog: false,
            });
        }
        pool.draw_from(first_trail, frame, config, assets, sprites)?;
        Ok(drops)
    }
}

fn cue_surface(cue: &Cue) -> u16 {
    match cue.kind {
        CueKind::Distributed {
            source_pose: pose, ..
        }
        | CueKind::Assisted {
            source_pose: pose, ..
        }
        | CueKind::Charge {
            source_pose: pose, ..
        }
        | CueKind::WeaponFired {
            source_pose: pose, ..
        }
        | CueKind::ProjectileLaunched { pose, .. }
        | CueKind::ProjectileArrived { pose, .. }
        | CueKind::Emitted { pose, .. }
        | CueKind::UnitProduced { pose, .. }
        | CueKind::BlueprintPlaced { pose, .. } => pose.surface_id,
        CueKind::EntityDestroyed { pose, .. } | CueKind::DamageApplied { pose, .. } => {
            pose.map_or(0, |pose| pose.surface_id)
        }
        CueKind::EntityTransformed { new_pose, .. } => new_pose.surface_id,
    }
}

fn launch(motion: Motion, seed: u64) -> [f32; 3] {
    let [low, high] = motion.vertical;
    let speed = motion.horizontal;
    let velocity = match motion.spread {
        Spread::Axes => {
            let axis = |n: u16| {
                if speed == 0 {
                    0.
                } else {
                    f32::from(n % (2 * speed)) - f32::from(speed)
                }
            };
            [
                axis((seed >> 16) as u16),
                axis((seed >> 32) as u16),
                low + f32::from(((seed >> 48) as u16) % ((high - low) as u16 + 1)),
            ]
        }
        Spread::Radial => {
            let angle = f32::from(seed as u16) * std::f32::consts::TAU / 65536.;
            [
                angle.cos() * f32::from(speed),
                angle.sin() * f32::from(speed),
                low + (high - low) * f32::from((seed >> 16) as u8) / 255.,
            ]
        }
    };
    velocity.map(|v| v / 256.)
}

impl Fragment {
    fn step(&mut self, floor: impl FnOnce([f32; 3]) -> f32) -> bool {
        let m = self.part.motion;
        if let Some(limit) = m.max_fall_speed {
            // The shared integrator subtracts gravity before advancing.
            self.velocity[2] = self.velocity[2].max((m.gravity - f32::from(limit)) / 256.);
        }
        super::particles::integrate(
            &mut self.position,
            &mut self.velocity,
            m.gravity,
            m.elasticity,
            m.rest_speed,
            floor,
        ) == super::particles::Contact::Landed
    }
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
    use engine_render_proto::Layer;
    use engine_render_proto::fx::{CueKind, Pose};

    #[test]
    fn debris_ini_rejects_unreachable_wreck_and_invalid_controls() {
        let rules =
            engine_schema::compile_ini("r", "[Entity:Tree]\n[Entity:Part]\n[Entity:Wreck]\n")
                .unwrap();
        let prefix = "[FragmentMotion:Spin]\nSpread=Radial\nHorizontal=16\nVertical=19.84,35.84\nGravity=7.68\nTicks=30\n[VisualEffects:Tree]\nDebris.Trigger=EntityDestroyed\nDebris.Visual=Part\nDebris.Motion=Spin\n";
        let visuals = "[Visual:Part]\nKind=VXL\nImage=x.vxl\nHVA=x.hva\nPalette=x.pal\n[Visual:Wreck]\nKind=VXL\nImage=x.vxl\nHVA=x.hva\nPalette=x.pal\n";
        for fields in [
            "Debris.SettleVisual=Wreck\n",
            "Debris.Scale=0\n",
            "Debris.Scale=401\n",
            "Debris.Tumble=maybe\n",
            "Debris.SpinScale=NaN\n",
            "Debris.SpinScale=-1\n",
            "Debris.SpinScale=9\n",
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
        let text = "[VisualEffects:Tree]\nDebris.Trigger=EntityDestroyed\nDebris.Visual=Debris\nDebris.Count=8\nDebris.Motion=Spin\n[FragmentMotion:Spin]\nSpread=Radial\nHorizontal=16\nVertical=19.84,35.84\nGravity=7.68\nTicks=30\n[Visual:Debris]\nKind=VXL\nImage=x.vxl\nHVA=x.hva\nPalette=unittem.pal\n";
        let config =
            VisualConfig::compile("visuals.ini", text, &rules.rules, &rules.symbols).unwrap();
        let point = Point { x: 0, y: 0, z: 0 };
        let kind = CueKind::EntityDestroyed {
            contact_source: None,
            ability: None,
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
                &config,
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
            assert_eq!(debris.capture(&cue, point, style, &config, usize::MAX), 0);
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
                &config,
                usize::MAX
            ),
            8
        );
        debris.retain_at(30);
        assert_eq!(debris.0.len(), MAX_DEBRIS);
        debris.retain_at(31);
        assert!(debris.0.is_empty());
    }

    #[test]
    fn fragment_motion_and_impact_are_independent_of_material() {
        let c = engine_schema::compile_ini("r", "[Entity:X]\n[Entity:Y]\n[Entity:Part]").unwrap();
        let text = "[FragmentMotion:Common]\nSpread=Axes\nHorizontal=25\nVertical=25,44\nGravity=1.4\nLift=10\nTicks=120\n\
            [FragmentSet:Metal]\nChip=Common,1,4,Chip,Chip,2\n\
            [Animation:Chip]\nImage=s.shp\nPalette=a.pal\nFrames=15\nTicksPerFrame=1\n\
            [VisualEffects:X]\nDebris.Trigger=EntityDestroyed\nDebris.Set=Metal\nDebris.Count=1\n\
            [VisualEffects:Y]\nDebris.Trigger=EntityDestroyed\nDebris.Visual=Part\nDebris.Motion=Common\nDebris.SpinScale=0.3\nDebris.Landing=Chip\nDebris.Trail=Chip,2\nDebris.Count=1\n\
            [Visual:Part]\nKind=VXL\nImage=x.vxl\nHVA=x.hva\nPalette=x.pal\n";
        let compile = |input: &str| VisualConfig::compile("v", input, &c.rules, &c.symbols);
        let cfg = compile(text).unwrap();
        assert!(c.symbols.template("Metal").is_none());
        let mut debris = Debris::default();
        for name in ["X", "Y"] {
            let kind = CueKind::EntityDestroyed {
                contact_source: None,
                entity: Handle(1),
                template: c.symbols.template(name).unwrap().0,
                pose: None,
                ability: None,
                warhead: None,
            };
            debris.capture(
                &Cue {
                    frame: 7,
                    sequence: 1,
                    kind,
                },
                Point { x: 0, y: 0, z: 0 },
                cfg.debris(&kind).unwrap(),
                &cfg,
                usize::MAX,
            );
        }
        let (sheet, voxel) = (&debris.0[0], &debris.0[1]);
        assert_ne!(sheet.part.image, voxel.part.image);
        assert_eq!(voxel.spin, (f32::from(sheet.spin) * 0.3).round() as u16);
        assert_eq!(sheet.part.landing, voxel.part.landing);
        assert_eq!(sheet.part.trail, voxel.part.trail);
        let (mut sheet, mut voxel) = (*sheet, *voxel);
        assert_eq!(sheet.position[2], 10. / 256.);
        for _ in 0..120 {
            assert_eq!(sheet.step(|_| 0.), voxel.step(|_| 0.));
            assert_eq!(sheet.position, voxel.position);
        }
        let mut hull = voxel;
        hull.position = [0., 0., 6.];
        hull.velocity = [0.; 3];
        hull.part.motion.gravity = 6.;
        hull.part.motion.max_fall_speed = Some(100);
        for _ in 0..18 {
            assert!(!hull.step(|_| 1.));
            assert!(hull.velocity[2] >= -100. / 256.);
        }
        assert_eq!(hull.velocity[2], -100. / 256.);
        assert!((0..10).any(|_| hull.step(|_| 1.)));
        assert_eq!(hull.position[2], 1.);
        let mut wheel = sheet;
        wheel.position = [0., 0., 10. / 256.];
        wheel.velocity = [6. / 256., 0., 30. / 256.];
        wheel.part.motion.elasticity = 0.8;
        wheel.part.motion.rest_speed = 2.5;
        let mut contacts = 0;
        for _ in 0..150 {
            let done = wheel.step(|_| 0.);
            assert!(wheel.position[2] >= 0.);
            if done {
                break;
            }
            if wheel.position[2] == 0. {
                assert!(wheel.velocity[2] > 0.);
                contacts += 1;
            }
        }
        assert!(contacts >= 2);
        assert!(wheel.velocity[0] < 6. / 256.);
        for (key, bad) in [
            ("Spread=Axes", "Spread=Invalid"),
            ("Vertical=25,44", "Vertical=0,NaN"),
            ("Gravity=1.4", "Gravity=-1"),
            ("Gravity=1.4", "Gravity=0\nElasticity=0.8"),
            ("Gravity=1.4", "Gravity=1.4\nElasticity=1.1"),
            ("Gravity=1.4", "Gravity=1.4\nRestSpeed=2.5"),
            ("Ticks=120", "Ticks=0"),
            ("Debris.Set=Metal", "Debris.Set=Part"),
            ("Debris.Motion=Common", "Debris.Motion=Missing"),
            (
                "Debris.Landing=Chip",
                "Debris.Landing=Chip\nDebris.SettleTicks=4",
            ),
            ("Debris.Trail=Chip,2", "Debris.Trail=Chip,0"),
        ] {
            assert!(compile(&text.replace(key, bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn sheet_parts_share_the_cap_land_and_expire() {
        let c = engine_schema::compile_ini("r", "[Entity:X]").unwrap();
        let text = "[VisualEffects:X]\nDebris.Trigger=EntityDestroyed\nDebris.Set=Parts\nDebris.Count=12\nDebris.MinCount=7\n[FragmentMotion:Throw]\nSpread=Axes\nHorizontal=25\nVertical=25,44\nGravity=1.4\nLift=10\nTicks=300\n[FragmentSet:Parts]\nChunk=Throw,1,4,Chunk,Chunk,2\n[Animation:Chunk]\nImage=s.shp\nPalette=a.pal\nFrames=15\nTicksPerFrame=1";
        let cfg = VisualConfig::compile("v", text, &c.rules, &c.symbols).unwrap();
        assert!(
            VisualConfig::compile(
                "v",
                &text.replace("1,4,Chunk", "4,1,Chunk"),
                &c.rules,
                &c.symbols
            )
            .is_err()
        );
        let kind = CueKind::EntityDestroyed {
            contact_source: None,
            entity: Handle(1),
            template: c.symbols.template("X").unwrap().0,
            pose: None,
            ability: None,
            warhead: None,
        };
        let mut debris = Debris::default();
        for sequence in 0..100 {
            let old = debris.count();
            let skipped = debris.capture(
                &Cue {
                    kind,
                    frame: 1,
                    sequence,
                },
                Point { x: 0, y: 0, z: 0 },
                cfg.debris(&kind).unwrap(),
                &cfg,
                usize::MAX,
            );
            assert!((7..12).contains(&(debris.count() - old + skipped)));
        }
        assert_eq!(debris.count(), MAX_DEBRIS);
        for part in &debris.0 {
            let mut flying = *part;
            assert!(!flying.step(|_| 0.) && flying.position[2] > 0.);
            assert!((1..70).any(|_| flying.step(|_| 0.)));
            assert_eq!(flying.position[2], 0.);
            assert!(part.part.trail.is_some());
        }
        debris.retain_at(320);
        assert_eq!(debris.count(), 0);
    }
}
