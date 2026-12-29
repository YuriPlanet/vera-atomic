// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-only, bounded-resolution terrain cache and event history.
use crate::{
    Camera, project, project_cell, project_entity, sidebar::SidebarDraw, visuals::VisualConfig,
};
use engine_render_proto::{
    RenderFramePacket, TerrainPacket,
    fx::{Cue, CueKind, Point},
};
use std::collections::VecDeque;
use std::sync::Arc;

mod fog;
mod signals;
#[cfg(test)]
use engine_render_proto::fx::CueFrame;
pub(super) use fog::point_visible;
struct Pulse {
    at: u64,
    point: Point,
    hit: Option<engine_render_proto::Handle>,
    shown: u64,
    color: [u8; 3],
    spin: f32,
}
mod terrain;
#[cfg(test)]
mod tests_fog;

const GRID: usize = 64;
const MAX_PULSES: usize = 128;
const PULSE_FRAMES: u64 = 40;

pub(crate) struct MinimapRects {
    pub outer: [f32; 4],
    pub content: [f32; 4],
    pub tactical: [f32; 4],
}

fn clip(rect: [f32; 4], bounds: [f32; 4]) -> Option<[f32; 4]> {
    let clipped = crate::ui_canvas::layout::intersect(rect, bounds);
    (clipped[0] < clipped[2] && clipped[1] < clipped[3]).then_some(clipped)
}

// Stable per-slot colors; no two of the supported 32 Houses share a fallback.
const HOUSE_FALLBACKS: [[u8; 3]; 32] = [
    [51, 230, 77],
    [255, 51, 51],
    [64, 140, 255],
    [255, 217, 51],
    [204, 77, 255],
    [26, 230, 230],
    [255, 140, 26],
    [230, 230, 230],
    [255, 102, 179],
    [128, 255, 26],
    [128, 77, 255],
    [0, 180, 140],
    [255, 77, 102],
    [128, 180, 255],
    [194, 153, 26],
    [255, 153, 204],
    [102, 194, 26],
    [179, 128, 255],
    [26, 153, 204],
    [204, 102, 51],
    [128, 230, 179],
    [255, 179, 102],
    [153, 153, 255],
    [194, 230, 102],
    [204, 77, 153],
    [77, 204, 153],
    [230, 179, 179],
    [128, 153, 77],
    [153, 102, 153],
    [77, 153, 153],
    [179, 128, 77],
    [153, 179, 204],
];

fn fallback_color(house: usize) -> [f32; 4] {
    let [r, g, b] = HOUSE_FALLBACKS[house % HOUSE_FALLBACKS.len()];
    [
        f32::from(r) / 255.0,
        f32::from(g) / 255.0,
        f32::from(b) / 255.0,
        1.0,
    ]
}

pub struct Minimap {
    min: [f32; 2],
    extent: [f32; 2],
    terrain: Vec<([f32; 2], [f32; 4])>,
    terrain_image: Option<Arc<crate::sprite::SpriteFrame>>,
    raster: terrain::Raster,
    fog_mask: Option<fog::Mask>,
    footprints: Vec<Vec<(i32, i32)>>,
    pulses: VecDeque<Pulse>,
    pulse_observer: Option<u32>,
    contacts: std::collections::HashMap<
        engine_render_proto::Handle,
        (engine_render_proto::ObservedKey, u64),
    >,
    radar_online: bool,
    offline_color: [f32; 4],
    cached: Option<([f32; 4], Vec<SidebarDraw>)>,
    projectile_templates: Vec<bool>,
    house_colors: [[f32; 4]; 32],
}

impl Minimap {
    pub fn new(terrain: &TerrainPacket) -> Self {
        let camera = Camera::fit(terrain, [1.0, 1.0]);
        let mut min = [f32::INFINITY; 2];
        let mut max = [f32::NEG_INFINITY; 2];
        for cell in &terrain.cells {
            let p = project_cell(cell.x, cell.y, cell.height);
            for axis in 0..2 {
                min[axis] = min[axis].min(p[axis]);
                max[axis] = max[axis].max(p[axis]);
            }
        }
        if terrain.cells.is_empty() {
            min = camera.center;
            max = [min[0] + 1.0, min[1] + 1.0];
        }
        min[0] -= 30.0;
        min[1] -= 15.0;
        max[0] += 30.0;
        max[1] += 15.0;
        let extent = [(max[0] - min[0]).max(1.0), (max[1] - min[1]).max(1.0)];
        let mut pixels = vec![None; GRID * GRID];
        let mut owners = vec![0; GRID * GRID];
        let cells = terrain.cells.iter().map(|cell| [cell.x, cell.y]).collect();
        for (index, cell) in terrain.cells.iter().enumerate() {
            let p = project_cell(cell.x, cell.y, cell.height);
            let x = (((p[0] - min[0]) / extent[0] * GRID as f32) as usize).min(GRID - 1);
            let y = (((p[1] - min[1]) / extent[1] * GRID as f32) as usize).min(GRID - 1);
            owners[y * GRID + x] = index as u32 + 1;
            let shade = (0.29 + f32::from(cell.height).clamp(-5.0, 8.0) * 0.018).clamp(0.12, 0.48);
            pixels[y * GRID + x] = Some(if cell.blocked {
                [shade * 0.7, shade * 0.7, shade * 0.65, 1.0]
            } else {
                [shade * 0.75, shade, shade * 0.68, 1.0]
            });
        }
        let raster = terrain::fallback(&pixels, owners, cells);
        let terrain = pixels
            .into_iter()
            .enumerate()
            .filter_map(|(index, color)| {
                color.map(|color| {
                    (
                        [
                            index as f32 % GRID as f32 / GRID as f32,
                            (index / GRID) as f32 / GRID as f32,
                        ],
                        color,
                    )
                })
            })
            .collect();
        Self {
            min,
            extent,
            terrain,
            terrain_image: None,
            raster,
            fog_mask: None,
            footprints: Vec::new(),
            pulses: VecDeque::new(),
            pulse_observer: None,
            contacts: Default::default(),
            radar_online: true,
            offline_color: [0.005_181_517, 0.009_134_059, 0.014_443_844, 1.0],
            cached: None,
            projectile_templates: Vec::new(),
            house_colors: std::array::from_fn(fallback_color),
        }
    }

    /// Retain only a compact texture; no archive or TMP source remains live.
    pub fn set_terrain_art(
        &mut self,
        terrain: &TerrainPacket,
        art: &engine_render_proto::terrain_art::TerrainArt,
        colors: &[[[u8; 3]; 2]],
    ) {
        let raster = terrain::texture(terrain, art, colors, self.min, self.extent);
        self.terrain_image = raster.as_ref().map(|value| Arc::clone(&value.image));
        self.raster = raster.unwrap_or_else(|| Self::new(terrain).raster);
        self.fog_mask = None;
        self.cached = None;
    }

    pub fn clear_pulses(&mut self) {
        self.pulses.clear();
    }

    /// Aspect-fit the projected playable map into the declared radar rectangle.
    pub fn content_rect(&self, rect: [f32; 4]) -> [f32; 4] {
        let width = (rect[2] - rect[0]).max(0.0);
        let height = (rect[3] - rect[1]).max(0.0);
        let scale = (width / self.extent[0]).min(height / self.extent[1]);
        let size = [self.extent[0] * scale, self.extent[1] * scale];
        let left = rect[0] + (width - size[0]) * 0.5;
        let top = rect[1] + (height - size[1]) * 0.5;
        [left, top, left + size[0], top + size[1]]
    }

    pub fn contains_map(&self, rect: [f32; 4], point: [f32; 2]) -> bool {
        crate::ui_canvas::layout::contains(self.content_rect(rect), point)
    }

    /// Replace every slot on each update, so removing a mod cannot retain its colors.
    pub(super) fn player_color(&self, house: usize) -> [f32; 4] {
        self.house_colors[house]
    }

    pub fn set_house_colors(&mut self, config: Option<&VisualConfig>) {
        let rgba = config.map_or([16, 24, 32, 255], VisualConfig::radar_offline);
        self.offline_color = crate::geometry::linear_rgba([rgba[0], rgba[1], rgba[2]]);
        self.house_colors = std::array::from_fn(|house| {
            let Some([r, g, b]) =
                config.and_then(|visuals| visuals.representative_color(house as u32))
            else {
                return fallback_color(house);
            };
            [
                f32::from(r) / 255.,
                f32::from(g) / 255.,
                f32::from(b) / 255.,
                1.,
            ]
        });
    }

    pub fn set_rules(&mut self, rules: &engine_schema::Rules) {
        self.footprints = rules
            .templates()
            .iter()
            .map(|t| t.footprint.clone())
            .collect();
        self.projectile_templates = rules
            .templates()
            .iter()
            .map(|template| {
                template
                    .locomotor
                    .and_then(|id| rules.locomotors.get(id.0 as usize))
                    .is_some_and(|locomotor| {
                        locomotor.mode == Some(engine_schema::LocomotorMode::Ballistic)
                    })
            })
            .collect();
    }

    pub(super) fn screen(&self, rect: [f32; 4], world: [f32; 2]) -> [f32; 2] {
        let rect = self.content_rect(rect);
        [
            rect[0] + (world[0] - self.min[0]) / self.extent[0] * (rect[2] - rect[0]),
            rect[1] + (world[1] - self.min[1]) / self.extent[1] * (rect[3] - rect[1]),
        ]
    }

    /// Clamp drags to the map edge even when the pointer leaves the panel.
    pub fn world_at(&self, rect: [f32; 4], point: [f32; 2]) -> [f32; 2] {
        let rect = self.content_rect(rect);
        let x = ((point[0] - rect[0]) / (rect[2] - rect[0]).max(1.0)).clamp(0.0, 1.0);
        let y = ((point[1] - rect[1]) / (rect[3] - rect[1]).max(1.0)).clamp(0.0, 1.0);
        [
            self.min[0] + x * self.extent[0],
            self.min[1] + y * self.extent[1],
        ]
    }

    #[cfg(test)]
    pub(super) fn observe(
        &mut self,
        cues: &CueFrame,
        frame: &RenderFramePacket,
        style: Option<&crate::visuals::TacticalStyle>,
    ) {
        self.observe_events(cues.frame, &cues.cues, frame, style);
    }
    pub(super) fn observe_events(
        &mut self,
        tick: u64,
        cues: &[Cue],
        frame: &RenderFramePacket,
        style: Option<&crate::visuals::TacticalStyle>,
    ) {
        if self.pulse_observer != frame.observer || !frame.radar_enabled || !self.radar_online {
            self.contacts.clear();
            self.pulses.clear();
        }
        self.pulse_observer = frame.observer;
        self.radar_online = frame.radar_enabled;
        if !frame.radar_enabled {
            return;
        }
        if frame
            .fog
            .as_ref()
            .is_some_and(|view| frame.observer != Some(view.observer))
        {
            self.contacts.clear();
            self.pulses.clear();
            return;
        }
        self.pulses.retain(|p| tick.saturating_sub(p.at) < p.shown);
        for cue in cues
            .iter()
            .filter(|cue| style.is_none_or(|s| s.removals.accepts(&cue.kind)))
        {
            let radar_event = matches!(
                cue.kind,
                CueKind::Emitted { template, .. }
                    if style.is_some_and(|s| s.radar_events.contains(&template))
            );
            let point = match cue.kind {
                CueKind::WeaponFired { source_pose, .. } => Some(source_pose.position),
                CueKind::ProjectileArrived { pose, .. }
                | CueKind::UnitProduced { pose, .. }
                | CueKind::BlueprintPlaced { pose, .. } => Some(pose.position),
                CueKind::Emitted { pose, .. } if radar_event => Some(pose.position),
                CueKind::EntityDestroyed { pose, .. } | CueKind::DamageApplied { pose, .. } => {
                    pose.map(|pose| pose.position)
                }
                CueKind::Distributed { .. }
                | CueKind::Assisted { .. }
                | CueKind::Charge { .. }
                | CueKind::Emitted { .. }
                | CueKind::ProjectileLaunched { .. }
                | CueKind::EntityTransformed { .. } => None,
            };
            if let Some(point) = point {
                if !fog::point_visible(frame.fog.as_ref(), point) {
                    continue;
                }
                if style.is_some()
                    && matches!(
                        cue.kind,
                        CueKind::UnitProduced { .. } | CueKind::EntityDestroyed { .. }
                    )
                {
                    continue;
                }
                let hit = match cue.kind {
                    // Allied-base alerts carry a locator and voice only.
                    CueKind::DamageApplied { hit, .. } if hit.alerts_ally && !hit.alerts_owner => {
                        continue;
                    }
                    CueKind::DamageApplied { entity, .. } => Some(entity),
                    _ => None,
                };
                let shown = style.map_or(PULSE_FRAMES, |s| s.pulse_ticks);
                self.push_pulse(Pulse {
                    at: cue.frame,
                    point,
                    hit,
                    shown,
                    color: style.map_or([255, 191, 25], |s| s.pulse_color),
                    spin: style.map_or(0., |s| f32::from(s.spin) / 1000.),
                });
            }
        }
    }

    #[cfg(test)]
    pub fn draws(
        &mut self,
        outer: [f32; 4],
        rect: [f32; 4],
        tactical: [f32; 4],
        camera: &Camera,
        frame: &RenderFramePacket,
    ) -> Vec<SidebarDraw> {
        self.draws_with_memory(outer, rect, tactical, camera, frame, None)
    }

    fn draws_with_memory(
        &mut self,
        outer: [f32; 4],
        rect: [f32; 4],
        tactical: [f32; 4],
        camera: &Camera,
        frame: &RenderFramePacket,
        visuals: Option<&crate::window::visuals::SceneVisuals>,
    ) -> Vec<SidebarDraw> {
        if rect[2] <= rect[0] || rect[3] <= rect[1] {
            return Vec::new();
        }
        if self.pulse_observer != frame.observer {
            self.pulses.clear();
            self.pulse_observer = frame.observer;
        }
        if !frame.radar_enabled {
            self.pulses.clear();
            self.radar_online = false;
            return vec![SidebarDraw::Rect {
                rect: outer,
                color: self.offline_color,
            }];
        }
        if frame
            .fog
            .as_ref()
            .is_some_and(|view| frame.observer != Some(view.observer))
        {
            self.pulses.clear();
            return vec![SidebarDraw::Rect {
                rect: outer,
                color: [0.0, 0.0, 0.0, 1.0],
            }];
        }
        let content = self.content_rect(rect);
        if frame.fog.is_none()
            && self
                .cached
                .as_ref()
                .is_none_or(|(bounds, _)| *bounds != rect)
        {
            let mut terrain = Vec::with_capacity(self.terrain.len() + 2);
            terrain.push(SidebarDraw::Rect {
                rect,
                color: [0.025, 0.035, 0.025, 1.0],
            });
            if let Some(image) = &self.terrain_image {
                terrain.push(SidebarDraw::Texture {
                    rect: content,
                    clip: rect,
                    image: Arc::clone(image),
                });
            } else {
                let pixel = [
                    (content[2] - content[0]) / GRID as f32,
                    (content[3] - content[1]) / GRID as f32,
                ];
                for &(p, color) in &self.terrain {
                    let x = content[0] + p[0] * (content[2] - content[0]);
                    let y = content[1] + p[1] * (content[3] - content[1]);
                    if let Some(cell) = clip(
                        [x, y, x + pixel[0].max(1.0), y + pixel[1].max(1.0)],
                        content,
                    ) {
                        terrain.push(SidebarDraw::Rect { rect: cell, color });
                    }
                }
            }
            self.cached = Some((rect, terrain));
        }
        let mut out = vec![SidebarDraw::Rect {
            rect: outer,
            color: [0.35, 0.38, 0.36, 1.0],
        }];
        if let Some(view) = &frame.fog {
            out.push(SidebarDraw::Rect {
                rect,
                color: [0.0, 0.0, 0.0, 1.0],
            });
            out.push(SidebarDraw::Texture {
                rect: content,
                clip: rect,
                image: self.fog_base(view),
            });
        } else {
            out.extend_from_slice(&self.cached.as_ref().expect("terrain cache").1);
        }
        out.reserve(frame.entities.len() + self.pulses.len() * 4 + 4);
        if let (Some(fog), Some(visuals)) = (&frame.fog, visuals) {
            for building in visuals.remembered_buildings() {
                if fog.get(building.cell[0], building.cell[1])
                    != engine_render_proto::fog::FogCell::Fog
                    || 1_u32
                        .checked_shl(building.house)
                        .is_none_or(|bit| fog.allied_houses & bit != 0)
                {
                    continue;
                }
                let p = self.screen(
                    rect,
                    project(
                        building.position[0],
                        building.position[1],
                        building.position[2],
                    ),
                );
                if let Some(marker) =
                    clip([p[0] - 1.0, p[1] - 1.0, p[0] + 1.0, p[1] + 1.0], content)
                {
                    let mut color = self
                        .house_colors
                        .get(building.house as usize)
                        .copied()
                        .unwrap_or_else(|| fallback_color(building.house as usize));
                    for channel in &mut color[..3] {
                        *channel *= 0.5;
                    }
                    out.push(SidebarDraw::Rect {
                        rect: marker,
                        color,
                    });
                }
            }
        }
        let flashing = self
            .pulses
            .iter()
            .filter(|p| frame.frame.saturating_sub(p.at) % 10 < 5)
            .filter_map(|p| p.hit)
            .collect::<std::collections::BTreeSet<_>>();
        for entity in &frame.entities {
            if entity.blueprint_pending {
                continue;
            }
            if frame.fog.as_ref().is_some_and(|fog| {
                fog.get((entity.x >> 32) as i32, (entity.y >> 32) as i32)
                    != engine_render_proto::fog::FogCell::Visible
            }) {
                continue;
            }
            if self
                .projectile_templates
                .get(entity.template_id as usize)
                .copied()
                .unwrap_or(false)
            {
                continue;
            }
            let footprint = self
                .footprints
                .get(entity.template_id as usize)
                .filter(|v| v.len() > 1)
                .map_or(&[(0, 0)][..], Vec::as_slice);
            for &(dx, dy) in footprint {
                let [x, y] = project_entity(entity);
                let p = self.screen(
                    rect,
                    [x + 30. * (dx - dy) as f32, y + 15. * (dx + dy) as f32],
                );
                if let Some(marker) =
                    clip([p[0] - 1.0, p[1] - 1.0, p[0] + 1.0, p[1] + 1.0], content)
                {
                    out.push(SidebarDraw::Rect {
                        rect: marker,
                        color: if entity.identity.identified() && flashing.contains(&entity.handle)
                        {
                            [1.; 4]
                        } else {
                            match entity.identity.display_house() {
                                Some(house) => self
                                    .house_colors
                                    .get(house as usize)
                                    .copied()
                                    .unwrap_or_else(|| fallback_color(house as usize)),
                                None => {
                                    let [r, g, b] = crate::geometry::UNOWNED_RGB;
                                    [r, g, b, 1.]
                                }
                            }
                        },
                    });
                }
            }
        }
        let a = self.screen(rect, camera.world([tactical[0], tactical[1]]));
        let b = self.screen(rect, camera.world([tactical[2], tactical[3]]));
        outline(
            &mut out,
            content,
            [a[0], a[1], b[0], b[1]],
            [1.0, 1.0, 1.0, 1.0],
        );
        for &Pulse {
            at,
            point,
            shown,
            color,
            spin,
            ..
        } in &self.pulses
        {
            let age = frame.frame.saturating_sub(at);
            if age >= shown {
                continue;
            }
            if !fog::point_visible(frame.fog.as_ref(), point) {
                continue;
            }
            let p = self.screen(rect, project_point(point));
            let t = age as f32 / shown as f32;
            let radius = 8. + 12. * (1. - t).powi(3);
            let flash: f32 = if age % 10 < 5 { 0. } else { 0.35 };
            let [r, g, b] = color.map(|v| (f32::from(v) / 255.).max(flash));
            for i in 0..4 {
                let (s, c) = (age as f32 * spin + i as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
                let x = p[0] + radius * c;
                let y = p[1] + radius * s;
                if let Some(rect) = clip([x - 1.5, y - 1.5, x + 1.5, y + 1.5], content) {
                    out.push(SidebarDraw::Rect {
                        rect,
                        color: [r, g, b, 1. - t],
                    });
                }
            }
        }
        if let Some(view) = &frame.fog {
            out.push(SidebarDraw::Texture {
                rect: content,
                clip: rect,
                image: self.fog_mask(view),
            });
        }
        out
    }

    /// Reserve before constructing terrain and entity marker vectors.
    pub fn draws_budgeted(
        &mut self,
        rects: MinimapRects,
        camera: &Camera,
        frame: &RenderFramePacket,
        budget: &mut crate::ui_canvas::budget::HudBudget,
        visuals: Option<&crate::window::visuals::SceneVisuals>,
    ) -> Vec<SidebarDraw> {
        let MinimapRects {
            outer,
            content: rect,
            tactical,
        } = rects;
        if !frame.radar_enabled {
            self.pulses.clear();
            self.radar_online = false;
            return if budget.take(1) == 1 {
                vec![SidebarDraw::Rect {
                    rect: outer,
                    color: self.offline_color,
                }]
            } else {
                Vec::new()
            };
        }
        if frame
            .fog
            .as_ref()
            .is_some_and(|view| frame.observer != Some(view.observer))
        {
            self.pulses.clear();
            return if budget.take(1) == 1 {
                vec![SidebarDraw::Rect {
                    rect: outer,
                    color: [0.0, 0.0, 0.0, 1.0],
                }]
            } else {
                Vec::new()
            };
        }
        let terrain = if self.terrain_image.is_some() {
            2
        } else {
            self.terrain.len().saturating_add(1)
        };
        let remembered = if frame.fog.is_some() {
            visuals.map_or(0, |visuals| visuals.remembered_buildings().count())
        } else {
            0
        };
        let needed = (if frame.fog.is_some() { 3 } else { terrain })
            .saturating_add(
                frame
                    .entities
                    .iter()
                    .map(|e| {
                        self.footprints
                            .get(e.template_id as usize)
                            .map_or(1, |f| f.len().max(1))
                    })
                    .sum::<usize>(),
            )
            .saturating_add(remembered)
            .saturating_add(self.pulses.len().saturating_mul(4))
            .saturating_add(5);
        let granted = budget.take(needed);
        if granted < needed {
            return if granted > 0 {
                vec![SidebarDraw::Rect {
                    rect: outer,
                    color: if frame.fog.is_some() {
                        [0.0, 0.0, 0.0, 1.0]
                    } else {
                        [0.04, 0.04, 0.04, 1.0]
                    },
                }]
            } else {
                Vec::new()
            };
        }
        self.draws_with_memory(outer, rect, tactical, camera, frame, visuals)
    }
}

fn project_point(point: Point) -> [f32; 2] {
    let q = 4_294_967_296.0_f64;
    project(
        (point.x as f64 / q) as f32,
        (point.y as f64 / q) as f32,
        (point.z as f64 / q) as f32,
    )
}

fn outline(out: &mut Vec<SidebarDraw>, clip: [f32; 4], rect: [f32; 4], color: [f32; 4]) {
    for line in [
        [rect[0], rect[1], rect[2], rect[1] + 1.0],
        [rect[0], rect[3] - 1.0, rect[2], rect[3]],
        [rect[0], rect[1], rect[0] + 1.0, rect[3]],
        [rect[2] - 1.0, rect[1], rect[2], rect[3]],
    ] {
        let line = [
            line[0].max(clip[0]),
            line[1].max(clip[1]),
            line[2].min(clip[2]),
            line[3].min(clip[3]),
        ];
        if line[0] < line[2] && line[1] < line[3] {
            out.push(SidebarDraw::Rect { rect: line, color });
        }
    }
}

#[cfg(test)]
mod tests;
