// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-only, bounded-resolution terrain cache and event history.
use engine_client::{
    Camera, project, project_cell, project_entity, sidebar::SidebarDraw, visuals::VisualConfig,
};
use engine_render_proto::{
    RenderFramePacket, TerrainPacket,
    fx::{CueFrame, CueKind, Point},
};
use std::collections::VecDeque;
use std::sync::Arc;

#[path = "window_minimap/terrain.rs"]
mod terrain;

const GRID: usize = 64;
const MAX_PULSES: usize = 128;
const PULSE_FRAMES: u64 = 40;

fn clip(rect: [f32; 4], bounds: [f32; 4]) -> Option<[f32; 4]> {
    let clipped = engine_client::ui_canvas::layout::intersect(rect, bounds);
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
    terrain_image: Option<Arc<engine_client::sprite::SpriteFrame>>,
    pulses: VecDeque<(u64, [f32; 2])>,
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
        for cell in &terrain.cells {
            let p = project_cell(cell.x, cell.y, cell.height);
            let x = (((p[0] - min[0]) / extent[0] * GRID as f32) as usize).min(GRID - 1);
            let y = (((p[1] - min[1]) / extent[1] * GRID as f32) as usize).min(GRID - 1);
            let shade = (0.29 + f32::from(cell.height).clamp(-5.0, 8.0) * 0.018).clamp(0.12, 0.48);
            pixels[y * GRID + x] = Some(if cell.blocked {
                [shade * 0.7, shade * 0.7, shade * 0.65, 1.0]
            } else {
                [shade * 0.75, shade, shade * 0.68, 1.0]
            });
        }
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
            pulses: VecDeque::new(),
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
        self.terrain_image = terrain::texture(terrain, art, colors, self.min, self.extent);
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
        engine_client::ui_canvas::layout::contains(self.content_rect(rect), point)
    }

    /// Replace every slot on each update, so removing a mod cannot retain its colors.
    pub fn set_house_colors(&mut self, config: Option<&VisualConfig>) {
        self.house_colors = std::array::from_fn(|house| {
            let Some(ramp) = config.and_then(|visuals| visuals.house_colors(house as u32)) else {
                return fallback_color(house);
            };
            // Pick a bright, representative ramp entry without changing its hue.
            // The index breaks ties towards the brighter middle of a 16-entry ramp.
            let color = ramp
                .iter()
                .enumerate()
                .min_by_key(|(index, color)| {
                    let peak = i32::from(color.r.max(color.g).max(color.b));
                    ((peak - 192).abs(), index.abs_diff(10))
                })
                .expect("a house ramp has 16 entries")
                .1;
            [
                f32::from(color.r) / 255.0,
                f32::from(color.g) / 255.0,
                f32::from(color.b) / 255.0,
                f32::from(color.a) / 255.0,
            ]
        });
    }

    pub fn set_rules(&mut self, rules: &engine_schema::Rules) {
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

    fn screen(&self, rect: [f32; 4], world: [f32; 2]) -> [f32; 2] {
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

    pub fn observe(&mut self, cues: &CueFrame) {
        self.pulses
            .retain(|(frame, _)| cues.frame.saturating_sub(*frame) < PULSE_FRAMES);
        for cue in &cues.cues {
            let point = match cue.kind {
                CueKind::WeaponFired { aim, .. } => Some(aim.position),
                CueKind::ProjectileArrived { pose, .. }
                | CueKind::UnitProduced { pose, .. }
                | CueKind::BlueprintPlaced { pose, .. } => Some(pose.position),
                CueKind::EntityDestroyed { pose, .. } | CueKind::DamageApplied { pose, .. } => {
                    pose.map(|pose| pose.position)
                }
                CueKind::ProjectileLaunched { .. } => None,
            };
            if let Some(point) = point {
                if self.pulses.len() == MAX_PULSES {
                    self.pulses.pop_front();
                }
                self.pulses.push_back((cue.frame, project_point(point)));
            }
        }
    }

    pub fn draws(
        &mut self,
        outer: [f32; 4],
        rect: [f32; 4],
        tactical: [f32; 4],
        camera: &Camera,
        frame: &RenderFramePacket,
    ) -> Vec<SidebarDraw> {
        if rect[2] <= rect[0] || rect[3] <= rect[1] {
            return Vec::new();
        }
        let content = self.content_rect(rect);
        if self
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
        out.extend_from_slice(&self.cached.as_ref().expect("terrain cache").1);
        out.reserve(frame.entities.len() + self.pulses.len() * 4 + 4);
        for entity in &frame.entities {
            if self
                .projectile_templates
                .get(entity.template_id as usize)
                .copied()
                .unwrap_or(false)
            {
                continue;
            }
            let p = self.screen(rect, project_entity(entity));
            if let Some(marker) = clip([p[0] - 1.0, p[1] - 1.0, p[0] + 1.0, p[1] + 1.0], content) {
                out.push(SidebarDraw::Rect {
                    rect: marker,
                    color: self
                        .house_colors
                        .get(entity.house as usize)
                        .copied()
                        .unwrap_or_else(|| fallback_color(entity.house as usize)),
                });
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
        for &(at, point) in &self.pulses {
            let age = frame.frame.saturating_sub(at);
            if age >= PULSE_FRAMES {
                continue;
            }
            let p = self.screen(rect, point);
            let radius = 2.0 + (age as f32 / 4.0).min(7.0);
            outline(
                &mut out,
                content,
                [p[0] - radius, p[1] - radius, p[0] + radius, p[1] + radius],
                [1.0, 0.75, 0.1, 1.0],
            );
        }
        out
    }

    /// Reserve before constructing terrain and entity marker vectors.
    pub fn draws_budgeted(
        &mut self,
        outer: [f32; 4],
        rect: [f32; 4],
        tactical: [f32; 4],
        camera: &Camera,
        frame: &RenderFramePacket,
        budget: &mut engine_client::ui_canvas::budget::HudBudget,
    ) -> Vec<SidebarDraw> {
        let terrain = if self.terrain_image.is_some() {
            2
        } else {
            self.terrain.len().saturating_add(1)
        };
        let needed = terrain
            .saturating_add(frame.entities.len())
            .saturating_add(self.pulses.len().saturating_mul(4))
            .saturating_add(5);
        let granted = budget.take(needed);
        if granted < needed {
            return if granted > 0 {
                vec![SidebarDraw::Rect {
                    rect: outer,
                    color: [0.04, 0.04, 0.04, 1.0],
                }]
            } else {
                Vec::new()
            };
        }
        self.draws(outer, rect, tactical, camera, frame)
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
mod tests {
    use super::*;
    use engine_render_proto::Cell;

    #[test]
    fn opaque_bezel_precedes_map_and_markers_and_uses_same_hit_rect() {
        use engine_render_proto::{Entity, Handle, Layer};
        let mut map = Minimap::new(&TerrainPacket::default());
        let layout =
            engine_client::sidebar::hud_layout::HudLayout::new([800, 600], 240, true, true);
        let rect = layout.radar_outer.unwrap();
        let inner = layout.radar_inner.unwrap();
        assert_eq!(
            inner,
            [rect[0] + 4.0, rect[1] + 4.0, rect[2] - 4.0, rect[3] - 4.0]
        );
        assert!(!engine_client::sidebar::hud_layout::HudLayout::contains(
            inner,
            [rect[0] + 1.0, rect[1] + 1.0]
        ));
        let world = [0.0, 0.0];
        let screen = map.screen(inner, world);
        let back = map.world_at(inner, screen);
        assert!((back[0] - world[0]).abs() < 0.001 && (back[1] - world[1]).abs() < 0.001);
        let frame = RenderFramePacket {
            entities: vec![Entity {
                handle: Handle(1),
                x: 0,
                y: 0,
                z: 0,
                layer: Layer::Ground,
                surface_id: 0,
                facing: 0,
                house: 0,
                template_id: 0,
                blueprint_pending: false,
                health: None,
                turret_facing: None,
                teleport_seq: None,
            }],
            ..Default::default()
        };
        let camera = Camera {
            center: [0.0, 0.0],
            zoom: 1.0,
            size: [120.0, 120.0],
        };
        let draws = map.draws(rect, inner, layout.tactical, &camera, &frame);
        assert!(
            matches!(draws.first(), Some(SidebarDraw::Rect { rect: drawn, .. }) if *drawn == rect)
        );
        assert!(draws.iter().skip(1).any(
            |draw| matches!(draw, SidebarDraw::Rect { color, .. } if *color == map.house_colors[0])
        ));
    }

    #[test]
    fn projection_round_trips_and_drag_clamps() {
        let map = Minimap::new(&TerrainPacket {
            cells: vec![
                Cell {
                    x: -2,
                    y: 3,
                    height: 1,
                    blocked: false,
                },
                Cell {
                    x: 8,
                    y: 9,
                    height: 0,
                    blocked: true,
                },
            ],
        });
        let rect = [500.0, 4.0, 700.0, 140.0];
        let world = project_cell(-2, 3, 1);
        let back = map.world_at(rect, map.screen(rect, world));
        assert!((world[0] - back[0]).abs() < 0.001 && (world[1] - back[1]).abs() < 0.001);
        assert_eq!(map.world_at(rect, [-100.0, -100.0]), map.min);
        assert!(!engine_client::sidebar::hud_layout::HudLayout::contains(
            rect,
            [700.0, 30.0]
        ));
        assert!(map.terrain.len() <= GRID * GRID);
    }

    #[test]
    fn aspect_fit_uses_same_rectangle_for_draw_hit_and_inverse() {
        let map = Minimap::new(&TerrainPacket {
            cells: vec![
                Cell {
                    x: -8,
                    y: 3,
                    height: 0,
                    blocked: false,
                },
                Cell {
                    x: 8,
                    y: 9,
                    height: 0,
                    blocked: false,
                },
            ],
        });
        let rect = [0.0, 0.0, 400.0, 100.0];
        let content = map.content_rect(rect);
        assert!((content[2] - content[0]) < 400.0 || (content[3] - content[1]) < 100.0);
        assert!(!map.contains_map(rect, [0.0, 0.0]));
        let world = project_cell(0, 5, 0);
        let point = map.screen(rect, world);
        assert!(map.contains_map(rect, point));
        let inverse = map.world_at(rect, point);
        assert!((inverse[0] - world[0]).abs() < 0.001 && (inverse[1] - world[1]).abs() < 0.001);
        let zoomed = [20.0, 30.0, 220.0, 230.0];
        let inverse_zoomed = map.world_at(zoomed, map.screen(zoomed, world));
        assert!(
            (inverse_zoomed[0] - world[0]).abs() < 0.001
                && (inverse_zoomed[1] - world[1]).abs() < 0.001
        );
    }

    #[test]
    fn event_pulses_are_bounded_and_expire() {
        use engine_render_proto::{
            Handle, Layer,
            fx::{Cue, Pose},
        };
        let mut map = Minimap::new(&TerrainPacket::default());
        let cue = Cue {
            frame: 10,
            sequence: 0,
            kind: CueKind::EntityDestroyed {
                entity: Handle(1),
                template: 0,
                warhead: None,
                pose: Some(Pose {
                    position: Point { x: 0, y: 0, z: 0 },
                    layer: Layer::Ground,
                    surface_id: 0,
                }),
            },
        };
        map.observe(&CueFrame {
            frame: 10,
            cues: vec![cue; MAX_PULSES + 10],
            ..Default::default()
        });
        assert_eq!(map.pulses.len(), MAX_PULSES);
        map.observe(&CueFrame {
            frame: 10 + PULSE_FRAMES,
            ..Default::default()
        });
        assert!(map.pulses.is_empty());
    }

    #[test]
    fn fallback_colors_are_distinct_for_all_player_slots() {
        let map = Minimap::new(&TerrainPacket::default());
        for first in 0..32 {
            for second in first + 1..32 {
                assert_ne!(
                    map.house_colors[first], map.house_colors[second],
                    "slots {first} and {second}"
                );
            }
        }
        assert_ne!(map.house_colors[0], map.house_colors[8]);
    }

    #[test]
    fn configured_house_colors_drive_dots_and_reset_after_removal() {
        use engine_render_proto::{Entity, Handle, Layer};
        use engine_schema::compile_ini;
        let compiled = compile_ini("demo.ini", include_str!("demo.ini")).unwrap();
        let blue = vec!["0000ff"; 16].join(",");
        let red = vec!["ff0000"; 16].join(",");
        let text = format!("[House:0]\nColors={blue}\n[House:31]\nColors={red}\n");
        let config =
            VisualConfig::compile("colors.ini", &text, &compiled.rules, &compiled.symbols).unwrap();
        let empty =
            VisualConfig::compile("empty.ini", "", &compiled.rules, &compiled.symbols).unwrap();
        let mut map = Minimap::new(&TerrainPacket {
            cells: vec![Cell {
                x: 0,
                y: 0,
                height: 0,
                blocked: false,
            }],
        });
        let fallback = map.house_colors;
        map.set_house_colors(Some(&config));
        assert_eq!(map.house_colors[0], [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(map.house_colors[31], [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(map.house_colors[1], fallback[1]);
        let frame = RenderFramePacket {
            entities: vec![Entity {
                handle: Handle(1),
                x: 1_i64 << 31,
                y: 1_i64 << 31,
                z: 0,
                layer: Layer::Ground,
                surface_id: 0,
                facing: 0,
                house: 0,
                template_id: 0,
                blueprint_pending: false,
                health: None,
                turret_facing: None,
                teleport_seq: None,
            }],
            ..Default::default()
        };
        let camera = Camera {
            center: [0.0, 0.0],
            zoom: 1.0,
            size: [800.0, 600.0],
        };
        let rect = [500.0, 0.0, 700.0, 150.0];
        let draws = map.draws(rect, rect, [0.0, 0.0, 500.0, 600.0], &camera, &frame);
        assert!(draws.iter().any(
            |draw| matches!(draw, SidebarDraw::Rect { color, .. } if *color == [0.0, 0.0, 1.0, 1.0])
        ));
        map.set_house_colors(Some(&empty));
        assert_eq!(map.house_colors, fallback);
        map.set_house_colors(Some(&config));
        map.set_house_colors(None);
        assert_eq!(map.house_colors, fallback);
    }

    #[test]
    fn varying_ramp_selects_a_middle_bright_entry() {
        let compiled = engine_schema::compile_ini("demo.ini", include_str!("demo.ini")).unwrap();
        let ramp = (0..16)
            .map(|i| format!("0000{:02x}", i * 16))
            .collect::<Vec<_>>()
            .join(",");
        let config = VisualConfig::compile(
            "colors.ini",
            &format!("[House:0]\nColors={ramp}\n"),
            &compiled.rules,
            &compiled.symbols,
        )
        .unwrap();
        let mut map = Minimap::new(&TerrainPacket::default());
        map.set_house_colors(Some(&config));
        assert_eq!(map.house_colors[0], [0.0, 0.0, 192.0 / 255.0, 1.0]);
    }
}
