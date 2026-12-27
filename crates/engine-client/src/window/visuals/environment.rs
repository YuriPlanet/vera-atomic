// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Static surface candidates are indexed once. Only displayed resource cells
//! and authorized occupants can affect a sparkle at render time.

#[cfg(test)]
mod tests;
use super::{
    Camera, Geometry, SceneVisuals, TerrainIndex, Vertex, VisualConfig, cloak::CloakFades,
};
use crate::{
    project_cell,
    session::SessionHost,
    visuals::{Glint, SurfaceStyles, Twinkle},
};

use engine_math::mix_u64;
use engine_render_proto::{Handle, Layer, RenderFramePacket, ResourceCell, fog::FogCell};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    time::{Duration, Instant},
};

const BLOCK: f32 = 512.;
const MAX_PULSES: usize = 2048;
const MAX_CLIPS: usize = 512;
type Cell = [i32; 2];

#[derive(Clone, Copy)]
struct Sample {
    cell: Cell,
    screen: [f32; 2],
    seed: u64,
}

fn seed([x, y]: Cell) -> u64 {
    mix_u64(u64::from(x as u32) << 32 | u64::from(y as u32))
}
fn block(p: [f32; 2]) -> Cell {
    p.map(|v| (v / BLOCK).floor() as i32)
}

#[derive(Default)]
struct MapFx {
    water: HashMap<Cell, Vec<Sample>>,
    initial: HashSet<(Cell, u32)>,
}
impl MapFx {
    fn new(host: &SessionHost, styles: &SurfaceStyles) -> Self {
        let mut out = Self::default();
        if styles.water.is_some() {
            let map = host.map();
            for (pos, tile) in map.cells() {
                if tile.land_type != engine_schema::LandType::Water as u8
                    || map.additional_surface_cells_at(pos).next().is_some()
                    || map.is_playable(pos) == Some(false)
                {
                    continue;
                }
                let cell = [pos.x, pos.y];
                let screen = project_cell(pos.x, pos.y, tile.height);
                out.water.entry(block(screen)).or_default().push(Sample {
                    cell,
                    screen,
                    seed: seed(cell),
                });
            }
        }
        for (pos, id) in host.resource_origins() {
            let Some(t) = styles.resources.get(&id).and_then(|g| g.twinkle) else {
                continue;
            };
            let cell = [pos.x, pos.y];
            if seed(cell).is_multiple_of(u64::from(t.chance)) {
                out.initial.insert((cell, id));
            }
        }
        out
    }
}

#[derive(Default)]
pub(super) struct Environment {
    map: Option<MapFx>,
    resources: Vec<(Sample, u32)>,
    occupied: HashSet<Cell>,
    clock: Option<Instant>,
    elapsed: Duration,
    active: usize,
    pub(super) dropped: usize,
}

impl Environment {
    pub(super) fn reset_view(&mut self) {
        self.elapsed = Duration::ZERO;
        self.clock = None;
    }
    pub(super) fn begin(&mut self, host: Option<&SessionHost>, styles: Option<&SurfaceStyles>) {
        self.resources.clear();
        self.occupied.clear();
        self.active = 0;
        self.dropped = 0;
        if self.map.is_none()
            && let (Some(host), Some(styles)) = (host, styles)
            && (styles.water.is_some() || !styles.resources.is_empty())
        {
            self.map = Some(MapFx::new(host, styles));
        }
    }
    pub(super) fn resource(
        &mut self,
        r: &ResourceCell,
        cfg: &VisualConfig,
        frame: u64,
    ) -> Option<(Twinkle, u64)> {
        let style = cfg.environment.resources.get(&r.resource)?;
        let cell = [r.x, r.y];
        let seed = seed(cell);
        self.resources.push((
            Sample {
                cell,
                seed,
                screen: project_cell(r.x, r.y, r.height),
            },
            r.resource,
        ));
        let t = style.twinkle?;
        if !self.map.as_ref()?.initial.contains(&(cell, r.resource)) {
            return None;
        }
        let duration = cfg.animations.clips[t.clip].duration();
        let age = periodic_age(frame, seed, duration, t.delay)?;
        if self.active >= MAX_CLIPS {
            self.dropped += 1;
            return None;
        }
        self.active += 1;
        Some((t, age))
    }
    pub(super) fn mark_occupied(
        &mut self,
        frame: &RenderFramePacket,
        hidden: &BTreeSet<Handle>,
        cloak: &CloakFades,
    ) {
        if self.resources.is_empty() && self.map.as_ref().is_none_or(|m| m.water.is_empty()) {
            return;
        }
        for e in &frame.entities {
            if e.layer == Layer::Ground
                && !e.blueprint_pending
                && !hidden.contains(&e.handle)
                && !cloak.suppressed(e.handle)
            {
                self.occupied
                    .insert([(e.x >> 32) as i32, (e.y >> 32) as i32]);
            }
        }
    }
}

// Alternate two independently sampled delays. The sum defines a period so
// seeking and missed or repeated redraws never require replaying old ticks.
fn periodic_age(frame: u64, seed: u64, duration: u64, [min, max]: [u16; 2]) -> Option<u64> {
    let gap = |n| u64::from(min) + mix_u64(seed ^ n) % (1 + u64::from(max - min));
    let first = duration + gap(1);
    let time = frame % (first + duration + gap(2));
    let age = if time >= first { time - first } else { time };
    (age < duration).then_some(age)
}

fn pulse(g: &Glint, ms: u64, seed: u64) -> Option<([f32; 2], [f32; 4])> {
    let rate = u64::from(g.rate[0]) + mix_u64(seed) % (u64::from(g.rate[1] - g.rate[0]) + 1);
    let wait = mix_u64(seed ^ 9) % (u64::from(g.wait_ms) + 1);
    let period = wait + 8192_u64.div_ceil(rate);
    let age = (ms % period).checked_sub(wait)?;
    let t = 1. - (age * rate).abs_diff(4096) as f32 / 4096.;
    let rand = mix_u64(seed ^ (ms / period));
    let offset = [(rand & 63) as f32 - 31., ((rand >> 6) & 31) as f32 - 15.];
    let mut color = [0u8; 3];
    for (i, out) in color[..3].iter_mut().enumerate() {
        let noise = ((rand >> (16 + i * 8)) & 255) % (u64::from(g.noise) + 1);
        let start = f32::from(g.base[i]);
        let end = f32::from(g.peak[i]) - noise as f32;
        *out = (start + (end - start) * t).round() as u8;
    }
    Some((offset, crate::geometry::linear_rgba(color)))
}

impl SceneVisuals {
    pub(in crate::window) fn presentation_ms(&self, tick: u64) -> u64 {
        let env = &self.environment;
        if env.clock.is_some() {
            env.elapsed.as_millis() as u64
        } else {
            tick.saturating_mul(1000).div_ceil(15)
        }
    }
    pub(in crate::window) fn surface_cycle(&self, tick: u64) -> Option<crate::gpu::TerrainPhase> {
        let animation = self.config()?.terrain_animation()?;
        let ms = self.presentation_ms(tick);
        let palette = animation.water.map(|a| {
            let ticks = ms.saturating_mul(15) / 1000;
            let span = u64::from(a.end) - u64::from(a.start) + 1;
            (a.start, a.end, ((ticks / u64::from(a.ticks)) % span) as u32)
        });
        let shore = animation.shore.map(|s| crate::gpu::ShorePhase {
            time_ms: (ms % u64::from(s.period_ms)) as u16,
            period_ms: s.period_ms,
            reach: s.reach,
            gain: s.gain,
        });
        Some(crate::gpu::TerrainPhase { palette, shore })
    }
    pub(in crate::window) fn advance_environment(&mut self, now: Instant, paused: bool) {
        let env = &mut self.environment;
        if let Some(last) = env.clock.replace(now)
            && !paused
        {
            env.elapsed += now.saturating_duration_since(last);
        }
    }
    pub(in crate::window) fn append_environment(
        &self,
        geom: &mut Geometry<'_>,
        camera: &Camera,
        frame: &RenderFramePacket,
        terrain: &TerrainIndex,
    ) {
        let Some(cfg) = self.config() else {
            return;
        };
        let env = &self.environment;
        let styles = &cfg.environment;
        if frame
            .fog
            .as_ref()
            .is_some_and(|fog| Some(fog.observer) != frame.observer)
        {
            return;
        }

        if styles.water.is_none() && env.resources.is_empty() {
            return;
        }
        let ms = self.presentation_ms(frame.frame);
        let min = camera.world([0.; 2]).map(|p| p - 33.);
        let max = camera.world(camera.size).map(|p| p + 33.);
        let budget = MAX_PULSES.min(geom.world_effect_remaining() / 6);
        let mut count = 0;
        let mut emit = |s: &Sample, g: &Glint, resource: bool| {
            if count >= budget || (0..2).any(|i| s.screen[i] < min[i] || s.screen[i] > max[i]) {
                return;
            }
            let [x, y] = s.cell;
            if frame
                .fog
                .as_ref()
                .is_some_and(|fog| fog.get(x, y) == FogCell::Unexplored)
                || env.occupied.contains(&s.cell)
            {
                return;
            }
            let Some(([u, v], color)) = pulse(g, ms, s.seed) else {
                return;
            };
            let center = [s.screen[0] + u, s.screen[1] + v];
            let screen = camera.screen(center).map(f32::floor);
            if (0..2).any(|i| screen[i] < 0. || screen[i] >= camera.size[i]) {
                return;
            }
            let p = camera.world([screen[0] + 0.5, screen[1] + 0.5]);
            let Some(depth) = terrain.depth_on_cell(x, y, p) else {
                return;
            };
            let depth = depth + if resource { 3. } else { 0.1 };
            let quad = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]].map(|[dx, dy]| Vertex {
                position: camera.world([screen[0] + dx, screen[1] + dy]),
                depth,
                color,
            });
            geom.append_world_effect(
                &[quad[0], quad[1], quad[2], quad[0], quad[2], quad[3]],
                &[[x as f32 + 0.5, y as f32 + 0.5]; 6],
            );
            count += 1;
        };
        for (cell, id) in &env.resources {
            if let Some(g) = styles.resources.get(id) {
                emit(cell, g, true);
            }
        }
        if let (Some(g), Some(map)) = (&styles.water, &env.map) {
            let lo = block(min);
            let hi = block(max);
            for y in lo[1]..=hi[1].min(lo[1].saturating_add(128)) {
                for x in lo[0]..=hi[0].min(lo[0].saturating_add(128)) {
                    if let Some(chunk) = map.water.get(&[x, y]) {
                        for cell in chunk {
                            emit(cell, g, false);
                        }
                    }
                }
            }
        }
    }
}
