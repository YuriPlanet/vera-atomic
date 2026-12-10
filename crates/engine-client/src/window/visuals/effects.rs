// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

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
use std::collections::BTreeMap;

const MAX_SMUDGES: usize = 512;

#[derive(Clone)]
pub(super) enum Shape {
    Light {
        center: [f32; 3],
        radius: f32,
    },
    Flare {
        center: [f32; 3],
        radius: f32,
    },
    Beam {
        from: [f32; 3],
        to: [f32; 3],
    },
    Particle {
        origin: [f32; 3],
        velocity: [f32; 3],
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
    template: u32,
    art_name: Option<String>,
    sequence: u32,
    depth: u32,
    image: Option<std::sync::Arc<crate::sprite::SpriteFrame>>,
}

#[derive(Default)]
pub(super) struct Smudges(BTreeMap<(i32, i32), Smudge>, super::smudge_art::Materials);

impl Smudges {
    pub fn copy_from(&mut self, previous: &Self, config: Option<&crate::visuals::VisualConfig>) {
        self.0.clone_from(&previous.0);
        self.1.clear();
        for smudge in self.0.values_mut() {
            let name = config.and_then(|config| config.smudge_art_name(smudge.template));
            if smudge.art_name.as_deref() != name {
                smudge.depth = 0;
                smudge.art_name = name.map(str::to_owned);
            }
            smudge.image = None;
        }
    }

    pub fn retain_at(&mut self, now: u64) {
        self.0
            .retain(|_, smudge| now.saturating_sub(smudge.frame) < u64::from(smudge.style.ticks));
        self.1.retain_live();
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
        if self.0.len() >= MAX_SMUDGES && !self.0.contains_key(&cell) {
            return false;
        }
        if self
            .0
            .get(&cell)
            .is_some_and(|old| (cue.frame, cue.sequence) <= (old.frame, old.sequence))
        {
            return true;
        }
        let depth = self.0.get(&cell).map_or(0, |old| {
            if (art_name.is_some() && old.art_name.as_deref() == art_name)
                || (art_name.is_none() && old.art_name.is_none() && old.template == template)
            {
                old.depth.saturating_add(1)
            } else {
                0
            }
        });
        self.0.insert(
            cell,
            Smudge {
                frame: cue.frame,
                style,
                template,
                art_name: art_name.map(str::to_owned),
                sequence: cue.sequence,
                depth,
                image: None,
            },
        );
        true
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
            .0
            .values()
            .filter_map(|smudge| smudge.image.as_ref())
            .map(|image| image.width as usize * image.height as usize)
            .sum();
        let mut work = 4_000_000usize;
        for (&(x, y), smudge) in &mut self.0 {
            if fog
                .is_some_and(|view| view.get(x, y) == engine_render_proto::fog::FogCell::Unexplored)
            {
                continue;
            }
            if smudge.image.is_none()
                && let Some(resolved) =
                    assets.resolve_smudge(config, smudge.template, smudge.depth)?
            {
                let count = resolved.frame.width as usize * resolved.frame.height as usize;
                let cost = count.saturating_mul(
                    usize::from(smudge.style.width) * usize::from(smudge.style.height),
                );
                if pixels.saturating_add(count) <= 4_000_000 && cost <= work {
                    smudge.image = Some(self.1.intern(super::smudge_art::on_surface(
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
                    opacity: (1.0
                        - now.saturating_sub(smudge.frame) as f32 / f32::from(smudge.style.ticks))
                    .max(0.0),
                    tint: [1.0; 3],
                    lighting: [1.0; 4],
                    primary: false,
                    pickable: false,
                    pick_through: true,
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
    for (&cell, smudge) in &visuals.smudges.0 {
        if smudge.image.is_none() {
            draw_smudge(geometry, camera, terrain, cell, smudge, frame);
        }
    }
    for effect in &visuals.effects {
        let [r, g, b] = effect.color;
        let color = [r, g, b, effect.opacity(frame)];
        match effect.shape {
            Shape::Light {
                center: [x, y, z],
                radius,
            } => {
                let depth = geometry.depth_at([x, y, z]) + 0.25 * (15.0 / (13.0 / 32.0));
                let vertices =
                    light_vertices(project(x, y, z + 0.25), radius, [r, g, b, color[3] * 0.25]);
                geometry.append_effect(&vertices, depth);
            }
            Shape::Flare {
                center: [x, y, z],
                radius,
            } => {
                let depth = geometry.depth_at([x, y, z]) + 0.25 * (15.0 / (13.0 / 32.0));
                draw_diamond(geometry, project(x, y, z + 0.25), radius, color, depth);
            }
            Shape::Beam { from, to } => draw_beam(geometry, from, to, color),
            Shape::Particle { origin, velocity } => {
                let position =
                    particle_position(origin, velocity, frame.saturating_sub(effect.frame), alpha);
                draw_diamond(
                    geometry,
                    project(position[0], position[1], position[2]),
                    2.0,
                    color,
                    geometry.depth_at(position),
                );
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
    let age = now.saturating_sub(smudge.frame) as f32 / f32::from(smudge.style.ticks);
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
    let Some(inside) = vertex(center, (1.0 - age).max(0.0) * 0.82) else {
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

fn light_vertices([x, y]: [f32; 2], radius: f32, color: [f32; 4]) -> [Vertex; 12] {
    let rim = [
        [x - radius, y],
        [x, y - radius * 0.5],
        [x + radius, y],
        [x, y + radius * 0.5],
    ];
    std::array::from_fn(|index| {
        let corner = index / 3;
        let (position, color) = match index % 3 {
            0 => ([x, y], color),
            1 => (rim[corner], [color[0], color[1], color[2], 0.0]),
            _ => (rim[(corner + 1) % 4], [color[0], color[1], color[2], 0.0]),
        };
        Vertex {
            position,
            color,
            depth: 0.0,
        }
    })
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

fn draw_beam(geometry: &mut Geometry<'_>, from: [f32; 3], to: [f32; 3], color: [f32; 4]) {
    let [ax, ay] = project(from[0], from[1], from[2]);
    let [bx, by] = project(to[0], to[1], to[2]);
    let [dx, dy] = [bx - ax, by - ay];
    let length = dx.hypot(dy);
    if length < 0.1 {
        return;
    }
    let [nx, ny] = [-dy / length, dx / length];
    let segments = ((length / 20.0).ceil() as u32).clamp(1, 16);
    for i in 0..segments {
        let start = i as f32 / segments as f32;
        let end = (i + 1) as f32 / segments as f32;
        let middle = (start + end) * 0.5;
        let [x0, y0] = [ax + dx * start, ay + dy * start];
        let [x1, y1] = [ax + dx * end, ay + dy * end];
        let depth = geometry.depth_at(std::array::from_fn(|axis| {
            from[axis] + (to[axis] - from[axis]) * middle
        }));
        append_quad(
            geometry,
            [
                [x0 - nx, y0 - ny],
                [x0 + nx, y0 + ny],
                [x1 + nx, y1 + ny],
                [x1 - nx, y1 - ny],
            ],
            color,
            depth,
        );
    }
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
    use super::light_vertices;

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
                entity: Handle(1),
                template: 0,
                pose: None,
            },
        };
        let mut marks = Smudges::default();
        assert!(marks.insert(point, &cue, style, 0, None));
        assert!(marks.insert(point, &cue, style, 0, None));
        assert_eq!(marks.0[&(0, 0)].depth, 0);
        cue.sequence += 1;
        assert!(marks.insert(point, &cue, style, 0, None));
        assert_eq!(marks.0[&(0, 0)].depth, 1);
        cue.frame = 2;
        assert!(marks.insert(point, &cue, style, 1, None));
        assert_eq!(marks.0[&(0, 0)].depth, 0);
        marks.retain_at(6);
        assert_eq!(marks.0.len(), 1);
        marks.retain_at(7);
        assert!(marks.0.is_empty());
    }

    #[test]
    #[ignore = "requires a working hardware or software GPU adapter"]
    fn smudge_respects_observer_fog_pixels() {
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
            template: 0,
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

    #[test]
    fn light_fades_from_center_to_the_configured_isometric_radius() {
        let vertices = light_vertices([10.0, 20.0], 30.0, [1.0, 0.5, 0.25, 0.25]);
        assert_eq!(vertices.len(), 12);
        assert!(
            vertices
                .iter()
                .step_by(3)
                .all(|v| v.position == [10.0, 20.0] && v.color[3] == 0.25)
        );
        assert!(
            vertices
                .iter()
                .enumerate()
                .filter(|(i, _)| i % 3 != 0)
                .all(|(_, v)| v.color[3] == 0.0)
        );
        assert_eq!(vertices[1].position, [-20.0, 20.0]);
        assert_eq!(vertices[2].position, [10.0, 5.0]);
        assert_eq!(vertices[5].position, [40.0, 20.0]);
        assert_eq!(vertices[8].position, [10.0, 35.0]);
    }
}
