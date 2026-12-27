// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

mod marks;

use super::{SceneVisuals, world};
use crate::{
    Camera, HALF_HEIGHT, HALF_WIDTH,
    geometry::{Geometry, Vertex},
    project, project_cell,
    terrain::TerrainIndex,
    visuals::{ParticleStyle, SmudgeStyle},
};
use engine_math::mix_u64;
use engine_render_proto::fx::{Cue, Point};
use std::collections::{BTreeMap, BTreeSet};

const MAX_SMUDGES: usize = 512;

#[derive(Clone, Copy)]
pub(super) struct Source {
    pub handle: engine_render_proto::Handle,
    pub template: u32,
    pub ability: u32,
    pub previous: [f32; 3],
    pub last: u64,
}

#[derive(Clone)]
pub(super) enum Shape {
    Flare {
        center: [f32; 3],
        radius: f32,
    },
    Beam {
        from: [f32; 3],
        to: [f32; 3],
    },
    StyledBeam {
        from: [f32; 3],
        to: [f32; 3],
        style: crate::visuals::BeamStyle,
        source: Option<Source>,
        lift: [f32; 2],
        seed: u64,
    },
    GroundTint {
        cell: (i32, i32),
        style: crate::visuals::BeamStyle,
    },
    Particle {
        origin: [f32; 3],
        velocity: [f32; 3],
        motion: Option<super::particles::State>,
    },
}

#[derive(Clone)]
pub(super) struct Effect {
    pub shape: Shape,
    pub color: [f32; 3],
    pub frame: u64,
    pub duration: u64,
}

impl Effect {
    pub fn opacity(&self, frame: u64) -> f32 {
        1.0 - frame.saturating_sub(self.frame) as f32 / self.duration as f32
    }

    pub fn particle(cue: &Cue, point: Point, style: ParticleStyle, index: u8) -> Self {
        let value = mix_u64(cue.frame ^ u64::from(cue.sequence).rotate_left(32) ^ u64::from(index));
        let angle = f32::from(value as u16) * std::f32::consts::TAU / 65_536.0;
        let (sin, cos) = angle.sin_cos();
        let variation = f32::from((value >> 16) as u8) / 255.0;
        let speed = f32::from(style.speed_leptons) / 256.0;
        Self {
            shape: Shape::Particle {
                origin: world(point),
                motion: None,
                velocity: [cos * speed, sin * speed, speed * (0.5 + variation)],
            },
            color: style.color.map(|channel| f32::from(channel) / 255.0),
            frame: cue.frame,
            duration: u64::from(style.ticks),
        }
    }
}

#[derive(Clone)]
struct Smudge {
    frame: u64,
    style: SmudgeStyle,
    template: Option<u32>,
    art_name: Option<String>,
    sequence: u32,
    depth: u32,
    image: Option<std::sync::Arc<crate::sprite::SpriteFrame>>,
}

#[derive(Default)]
pub(super) struct Smudges {
    cells: BTreeMap<(i32, i32), Smudge>,
    materials: super::smudge_art::Materials,
    oldest: BTreeSet<(u64, u32, (i32, i32))>,
}

impl Smudges {
    pub fn copy_from(&mut self, previous: &Self, config: Option<&crate::visuals::VisualConfig>) {
        self.cells.clone_from(&previous.cells);
        self.oldest.clone_from(&previous.oldest);
        self.materials.clear();
        self.cells.retain(|cell, smudge| {
            smudge.image = None;
            let Some(template) = smudge.template else {
                let keep = config.is_some_and(|config| {
                    smudge
                        .art_name
                        .as_ref()
                        .is_some_and(|art| config.smudge_catalog.contains_key(art))
                });
                if !keep {
                    self.oldest.remove(&(smudge.frame, smudge.sequence, *cell));
                }
                return keep;
            };
            let name = config.and_then(|config| config.smudge_art_name(template));
            if smudge.art_name.as_deref() != name {
                smudge.depth = 0;
                smudge.art_name = name.map(str::to_owned);
            }
            true
        });
    }

    pub fn retain_at(&mut self, now: u64) {
        self.cells.retain(|&cell, mark| {
            if mark.style.opacity(now.saturating_sub(mark.frame)) > 0. {
                return true;
            }
            self.oldest.remove(&(mark.frame, mark.sequence, cell));
            false
        });
        self.materials.retain_live();
    }

    pub fn insert(
        &mut self,
        point: Point,
        cue: &Cue,
        style: SmudgeStyle,
        template: u32,
        art_name: Option<&str>,
    ) -> bool {
        let cell = ((point.x >> 32) as i32, (point.y >> 32) as i32);

        self.record(
            cell,
            (cue.frame, cue.sequence),
            style,
            Some(template),
            art_name,
        )
    }

    fn record(
        &mut self,
        cell: (i32, i32),
        (frame, sequence): (u64, u32),
        style: SmudgeStyle,
        template: Option<u32>,
        art_name: Option<&str>,
    ) -> bool {
        if self
            .cells
            .get(&cell)
            .is_some_and(|old| (frame, sequence) <= (old.frame, old.sequence))
        {
            return true;
        }
        let depth = self.cells.get(&cell).map_or(0, |old| {
            if (art_name.is_some() && old.art_name.as_deref() == art_name)
                || (art_name.is_none() && old.art_name.is_none() && old.template == template)
            {
                old.depth.saturating_add(1)
            } else {
                0
            }
        });
        let mut dropped = false;
        if let Some(old) = self.cells.get(&cell) {
            self.oldest.remove(&(old.frame, old.sequence, cell));
        } else if self.cells.len() == MAX_SMUDGES
            && let Some((_, _, old_cell)) = self.oldest.pop_first()
        {
            self.cells.remove(&old_cell);
            dropped = true;
        }
        self.oldest.insert((frame, sequence, cell));
        self.cells.insert(
            cell,
            Smudge {
                frame,
                style,
                template,
                art_name: art_name.map(str::to_owned),
                sequence,
                depth,
                image: None,
            },
        );
        !dropped
    }

    pub fn append_art(
        &mut self,
        config: &crate::visuals::VisualConfig,
        assets: &mut crate::visuals::VisualAssets,
        scene: &mut crate::sprite::SpriteScene,
        terrain: &TerrainIndex,
        now: u64,
        fog: Option<&engine_render_proto::fog::FogView>,
    ) -> Result<(), crate::visuals::VisualError> {
        let mut pixels: usize = self
            .cells
            .values()
            .filter_map(|smudge| smudge.image.as_ref())
            .map(|image| image.width as usize * image.height as usize)
            .sum();
        let mut work = 4_000_000usize;
        for (&(x, y), smudge) in &mut self.cells {
            if fog
                .is_some_and(|view| view.get(x, y) == engine_render_proto::fog::FogCell::Unexplored)
            {
                continue;
            }
            if smudge.image.is_none()
                && let Some(resolved) = {
                    let (config, mut assets) = assets.at(config, x, y);
                    match (smudge.template, smudge.art_name.as_deref()) {
                        (Some(template), _) => {
                            assets.resolve_smudge(config, template, smudge.depth)?
                        }
                        (None, Some(name)) => assets.resolve_mark(config, name, smudge.depth)?,
                        (None, None) => None,
                    }
                }
            {
                let count = resolved.frame.width as usize * resolved.frame.height as usize;
                let cost = count.saturating_mul(
                    usize::from(smudge.style.width) * usize::from(smudge.style.height),
                );
                if pixels.saturating_add(count) <= 4_000_000 && cost <= work {
                    smudge.image = Some(self.materials.intern(super::smudge_art::on_surface(
                        &resolved.frame,
                        terrain,
                        (x, y),
                        (smudge.style.width, smudge.style.height),
                    )));
                    pixels += count;
                    work -= cost;
                }
            }
            if let Some(image) = &smudge.image {
                let position = super::smudge_art::position(terrain, x, y);
                scene.instances.push(crate::sprite::SpriteInstance {
                    entity: engine_render_proto::Handle(u64::MAX),
                    frame: std::sync::Arc::clone(image),
                    position,
                    opacity: smudge.style.opacity(now.saturating_sub(smudge.frame)),
                    tint: [1.0; 3],
                    lighting: [1.0; 4],
                    primary: false,
                    pickable: false,
                    pick_through: true,
                    band: Default::default(),
                    depth_offset: 0.0,
                    color_mask: [0; 3],
                    ignore_fog: false,
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
pub fn append_effects(
    geometry: &mut Geometry<'_>,
    camera: &Camera,
    terrain: &TerrainIndex,
    visuals: &SceneVisuals,
    frame: u64,
) {
    append_effects_interpolated(geometry, camera, terrain, visuals, frame, 1.0);
}

/// Particle motion interpolates only across the caller's consecutive observations.
pub fn append_effects_interpolated(
    geometry: &mut Geometry<'_>,
    camera: &Camera,
    terrain: &TerrainIndex,
    visuals: &SceneVisuals,
    frame: u64,
    alpha: f32,
) {
    let alpha = if alpha.is_finite() {
        alpha.clamp(0.0, 1.0)
    } else {
        1.0
    };
    for &(ray, style, seed) in &visuals.frame_beams {
        super::beam::draw_in_view(geometry, camera, ray, style, seed, frame, 1.);
    }
    for (&cell, smudge) in &visuals.smudges.cells {
        if smudge.template.is_some() && smudge.image.is_none() {
            draw_smudge(geometry, camera, terrain, cell, smudge, frame);
        }
    }
    let mut ground_cells = 0;
    for effect in &visuals.effects {
        let [r, g, b] = effect.color;
        if frame < effect.frame {
            continue;
        }
        let color = [r, g, b, effect.opacity(frame)];
        match effect.shape {
            Shape::Flare {
                center: [x, y, z],
                radius,
            } => {
                let depth = geometry.depth_at([x, y, z]) + 0.25 * (15.0 / (13.0 / 32.0));
                draw_diamond(geometry, project(x, y, z + 0.25), radius, color, depth);
            }
            Shape::Beam { from, to } => super::beam::legacy(geometry, camera, from, to, color),
            Shape::StyledBeam {
                from,
                to,
                style,
                source,
                lift,
                seed,
            } => super::beam::draw_in_view(
                geometry,
                camera,
                super::beam::Segment {
                    from: source.map_or(from, |s| {
                        std::array::from_fn(|i| s.previous[i] + alpha * (from[i] - s.previous[i]))
                    }),
                    to,
                    lift,
                },
                style,
                seed,
                frame.saturating_sub(effect.frame),
                if style.fade { color[3] } else { 1. },
            ),
            Shape::GroundTint { cell, style } => super::beam::ground(
                geometry,
                camera,
                terrain,
                cell,
                style,
                color[3],
                &mut ground_cells,
            ),
            Shape::Particle {
                origin,
                velocity,
                ref motion,
            } => {
                let (point, size) = if let Some(state) = motion {
                    if state.spec.animation.is_some() {
                        continue;
                    }
                    let age = frame.saturating_sub(effect.frame);
                    let tint = state.tint(age).unwrap_or([r, g, b]);
                    let opacity = if state.spec.colors.is_empty() {
                        color[3]
                    } else {
                        1.
                    };
                    let p = std::array::from_fn(|i| {
                        state.previous[i] + (origin[i] - state.previous[i]) * alpha
                    });
                    (
                        (p, [tint[0], tint[1], tint[2], opacity]),
                        f32::from(state.spec.size),
                    )
                } else {
                    (
                        (
                            particle_position(
                                origin,
                                velocity,
                                frame.saturating_sub(effect.frame),
                                alpha,
                            ),
                            color,
                        ),
                        2.,
                    )
                };
                let (p, c) = point;
                let a = project(p[0], p[1], p[2]);
                let corners = [[0., -size], [size, 0.], [0., size], [-size, 0.]];
                let vertices = [0, 1, 2, 0, 2, 3].map(|i| Vertex {
                    position: [a[0] + corners[i][0], a[1] + corners[i][1]],
                    color: c,
                    depth: geometry.depth_at(p),
                });
                let fog = vertices.map(|v| super::beam::fog_corner(p, v.position));
                geometry.append_world_effect(&vertices, &fog);
            }
        }
    }
}

fn particle_position(origin: [f32; 3], velocity: [f32; 3], age: u64, alpha: f32) -> [f32; 3] {
    let elapsed = if age == 0 {
        0.0
    } else {
        age as f32 - 1.0 + alpha
    };
    std::array::from_fn(|axis| origin[axis] + velocity[axis] * elapsed)
}

fn draw_smudge(
    geometry: &mut Geometry<'_>,
    camera: &Camera,
    terrain: &TerrainIndex,
    (x, y): (i32, i32),
    smudge: &Smudge,
    now: u64,
) {
    let light = if let Some(fog) = geometry.fog.as_ref() {
        match fog.view.get(x, y) {
            engine_render_proto::fog::FogCell::Unexplored => return,
            engine_render_proto::fog::FogCell::Fog
                if fog.view.mode != engine_render_proto::fog::FogMode::ShroudOnly =>
            {
                1.0 - fog.fog_opacity.clamp(0.0, 1.0)
            }
            _ => 1.0,
        }
    } else {
        1.0
    };
    let center = project_cell(x, y, terrain.height(x, y));
    // The decal remains on its impact cell even beside cliffs and map holes.
    let radius = (f32::from(smudge.style.radius_leptons) / 256.0).min(0.49);
    let rx = 2.0 * radius * HALF_WIDTH;
    let ry = 2.0 * radius * HALF_HEIGHT;
    let screen = camera.screen(center);
    if screen[0] + rx * camera.zoom < 0.0
        || screen[0] - rx * camera.zoom >= camera.size[0]
        || screen[1] + ry * camera.zoom < 0.0
        || screen[1] - ry * camera.zoom >= camera.size[1]
    {
        return;
    }

    let [r, g, b] = smudge
        .style
        .color
        .map(|channel| f32::from(channel) / 255.0 * light);
    let vertex = |position, opacity| {
        terrain.depth_on_cell(x, y, position).map(|depth| Vertex {
            position,
            color: [r, g, b, opacity],
            depth: depth + 0.05,
        })
    };
    let Some(inside) = vertex(
        center,
        smudge.style.opacity(now.saturating_sub(smudge.frame)) * 0.82,
    ) else {
        return;
    };
    let [sx, sy] = center;
    let outline = [[sx - rx, sy], [sx, sy - ry], [sx + rx, sy], [sx, sy + ry]];
    let outside = outline.map(|position| vertex(position, 0.0));
    for index in 0..outside.len() {
        if let (Some(a), Some(b)) = (outside[index], outside[(index + 1) % outside.len()]) {
            geometry.append_surface_effect(&[inside, a, b]);
        }
    }
}

fn draw_diamond(
    geometry: &mut Geometry<'_>,
    [x, y]: [f32; 2],
    radius: f32,
    color: [f32; 4],
    depth: f32,
) {
    append_quad(
        geometry,
        [
            [x - radius, y],
            [x, y - radius],
            [x + radius, y],
            [x, y + radius],
        ],
        color,
        depth,
    );
}

pub(super) fn append_quad(
    geometry: &mut Geometry<'_>,
    corners: [[f32; 2]; 4],
    color: [f32; 4],
    depth: f32,
) {
    let vertices = [0, 1, 2, 0, 2, 3].map(|i| Vertex {
        position: corners[i],
        color,
        depth: 0.0,
    });
    geometry.append_effect(&vertices, depth);
}

#[cfg(test)]
mod light_tests {

    #[test]
    fn smudge_repeated_hits_accumulate_once_and_expire() {
        use super::*;
        use engine_render_proto::{Handle, fx::CueKind};
        let point = Point { x: 0, y: 0, z: 0 };
        let style = SmudgeStyle {
            radius_leptons: 40,
            ticks: 5,
            color: [1; 3],
            width: 1,
            height: 1,
        };
        let mut cue = Cue {
            frame: 1,
            sequence: 1,
            kind: CueKind::DamageApplied {
                hit: engine_render_proto::fx::Hit {
                    alerts_owner: true,
                    alerts_ally: false,
                    warhead: None,
                    previous: 10,
                    current: 9,
                    maximum: 10,
                },
                entity: Handle(1),
                template: 0,
                pose: None,
            },
        };
        let mut marks = Smudges::default();
        assert!(marks.insert(point, &cue, style, 0, None));
        assert!(marks.insert(point, &cue, style, 0, None));
        assert_eq!(marks.cells[&(0, 0)].depth, 0);
        cue.sequence += 1;
        assert!(marks.insert(point, &cue, style, 0, None));
        assert_eq!(marks.cells[&(0, 0)].depth, 1);
        cue.frame = 2;
        assert!(marks.insert(point, &cue, style, 1, None));
        assert_eq!(marks.cells[&(0, 0)].depth, 0);
        marks.retain_at(6);
        assert_eq!(marks.cells.len(), 1);
        marks.retain_at(7);
        assert!(marks.cells.is_empty());
        assert!(marks.oldest.is_empty());
        let style = SmudgeStyle { ticks: 0, ..style };
        for i in 0..MAX_SMUDGES {
            cue.frame += 1;
            assert!(marks.insert(
                Point {
                    x: (i as i64) << 32,
                    ..point
                },
                &cue,
                style,
                0,
                None
            ));
        }
        marks.retain_at(u64::MAX);
        assert_eq!(marks.cells.len(), MAX_SMUDGES);
        assert_eq!(style.opacity(u64::MAX), 1.);
        cue.frame += 1;
        assert!(marks.insert(point, &cue, style, 0, None));
        cue.frame += 1;
        assert!(!marks.insert(Point { x: -1, ..point }, &cue, style, 0, None));
        assert_eq!(marks.cells.len(), MAX_SMUDGES);
        assert_eq!(marks.oldest.len(), MAX_SMUDGES);
        assert_eq!(marks.cells[&(0, 0)].depth, 1);
        assert!(!marks.cells.contains_key(&(1, 0)));
        assert!(marks.cells.contains_key(&(-1, 0)));
    }

    #[test]
    #[ignore = "requires a working hardware or software GPU adapter"]
    fn gpu_smudge_respects_observer_fog_pixels() {
        use super::*;
        use crate::{
            geometry::{self, CacheStats, FogRender, StaticGeometry},
            gpu::render_offscreen,
            sprite::SpriteScene,
        };
        use engine_render_proto::{
            Cell, RenderFramePacket, TerrainPacket,
            fog::{FogMode, FogView},
        };
        use std::collections::BTreeSet;
        let packet = TerrainPacket {
            cells: vec![Cell {
                x: 0,
                y: 0,
                height: 0,
                blocked: false,
            }],
        };
        let terrain = StaticGeometry::new(&packet, &CacheStats::default());
        let index = TerrainIndex::new(&packet);
        let camera = Camera {
            center: project_cell(0, 0, 0),
            zoom: 1.0,
            size: [80.0; 2],
        };
        let scene = SpriteScene::default();
        let frame = RenderFramePacket::default();
        let smudge = Smudge {
            frame: 0,
            style: SmudgeStyle {
                radius_leptons: 120,
                ticks: 60,
                color: [255, 255, 255],
                width: 1,
                height: 1,
            },
            template: Some(0),
            art_name: None,
            sequence: 0,
            depth: 0,
            image: None,
        };
        let render = |state: Option<u8>, mode: FogMode, show: bool| {
            let mut geometry = geometry::build_with_sprites(
                &camera,
                &index,
                &terrain,
                (&frame, &[], &scene),
                &BTreeSet::new(),
                None,
                &[],
            );
            if let Some(state) = state {
                geometry.set_fog(Some(FogRender::new(
                    FogView {
                        observer: 0,
                        allied_houses: 1,
                        mode,
                        min: [0, 0],
                        width: 1,
                        height: 1,
                        cells: vec![state].into(),
                    },
                    [32, 64, 96],
                    0.5,
                )));
            }
            if show {
                draw_smudge(&mut geometry, &camera, &index, (0, 0), &smudge, 0);
            }
            pollster::block_on(render_offscreen(&camera, &terrain, &geometry)).unwrap()
        };
        let p = |pixels: &[u8]| pixels[(40 * 80 + 40) * 4];
        let unobserved = render(Some(0), FogMode::ShroudAndFog, false);
        let hidden = render(Some(0), FogMode::ShroudAndFog, true);
        assert_eq!(
            hidden, unobserved,
            "smudge must not disclose unexplored terrain"
        );
        let clear = render(Some(2), FogMode::ShroudAndFog, true);
        let fog = render(Some(1), FogMode::ShroudAndFog, true);
        let fog_without = render(Some(1), FogMode::ShroudAndFog, false);
        assert!(
            p(&fog) > p(&fog_without) && p(&fog) < p(&clear),
            "fog retains and dims smudge"
        );
        let shroud_only = render(Some(1), FogMode::ShroudOnly, true);
        assert_eq!(p(&shroud_only), p(&clear));
        let disabled = render(None, FogMode::ShroudAndFog, true);
        assert_eq!(p(&disabled), p(&clear));
    }

    #[test]
    fn particles_interpolate_between_observed_ticks() {
        let origin = [1.0, 2.0, 3.0];
        let speed = [0.5, -1.0, 2.0];
        assert_eq!(super::particle_position(origin, speed, 1, 0.0), origin);
        assert_eq!(
            super::particle_position(origin, speed, 1, 0.5),
            [1.25, 1.5, 4.0]
        );
        assert_eq!(
            super::particle_position(origin, speed, 1, 1.0),
            [1.5, 1.0, 5.0]
        );
        assert_eq!(super::particle_position(origin, speed, 0, 0.0), origin);
    }
}
