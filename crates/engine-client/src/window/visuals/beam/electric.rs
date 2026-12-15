// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Fork a single moving world-space spine. A fork peels away only on the short
//! branches. Child endpoints are shared exactly, including at a depth boundary.
use super::{BeamStyle, Geometry, Point, Segment, mix_u64, project};

const STRANDS: usize = 8;
const LEVELS: u8 = 8;
type Positions = [[f32; 3]; STRANDS];

pub(super) fn length(ray: Segment) -> f32 {
    std::array::from_fn::<_, 3, _>(|i| (ray.from[i] - ray.to[i]).powi(2))
        .iter()
        .sum::<f32>()
        .sqrt()
}
pub(super) fn padding(ray: Segment, style: BeamStyle) -> f32 {
    let offset = length(ray) * f32::from(style.displacement) / 256.;
    // Bound the wave (2), cumulative jitter (4) and fork displacement (1)
    // on all three axes in projected pixels.
    7. * offset
        * (2. * crate::HALF_HEIGHT + project(0., 0., 1.)[1].abs()).max(2. * crate::HALF_WIDTH)
        + f32::from(style.width)
}

struct Bolt {
    style: BeamStyle,
    fork_at: f32,
    wave: [f32; 3],
    random: u64,
    colors: [[f32; 4]; 3],
}

impl Bolt {
    fn jitter(&mut self, spread: f32, discrete: bool) -> f32 {
        self.random = mix_u64(self.random.wrapping_add(0x9e3779b97f4a7c15));
        if discrete {
            return ((self.random % 3) as f32 - 1.) * 2. * spread;
        }
        (f32::from(self.random as u16) / 32767.5 - 1.) * spread
    }

    fn subdivide(
        &mut self,
        geometry: &mut Geometry<'_>,
        a: &Positions,
        b: &Positions,
        lift: [f32; 2],
        span: f32,
        level: u8,
    ) {
        if geometry.world_effect_remaining() < 6 {
            return;
        }
        let count = usize::from(self.style.strands);
        if level == LEVELS || span <= f32::from(self.style.spacing) {
            // Draw forks, then the bright core for each span. A single 1px
            // stroke per strand keeps the final pass from bleaching the forks.
            for i in (1..count).chain(std::iter::once(0)) {
                if geometry.world_effect_remaining() < 6 {
                    return;
                }
                let point = |world: [f32; 3], lift| Point {
                    screen: project(world[0], world[1], world[2]),
                    world,
                    lift,
                };
                let p = [point(a[i], lift[0]), point(b[i], lift[1])];
                super::line(
                    geometry,
                    &p,
                    self.colors[i.min(2)],
                    f32::from(self.style.width) * 0.5,
                    0.,
                );
            }
            return;
        }
        let spread = span * f32::from(self.style.displacement) / (256. * 256.);
        let mut mid = [[0.; 3]; STRANDS];
        for i in 0..count {
            for axis in 0..3 {
                let shift = if level == 0 { self.wave[axis] } else { 0. };
                let close = i != 0 && span > self.fork_at;
                let jitter =
                    self.jitter(spread, i == 0 && span <= f32::from(self.style.spacing) * 2.);
                mid[i][axis] = if close {
                    mid[0][axis] + jitter * 0.5
                } else {
                    (a[i][axis] + b[i][axis]) * 0.5 + shift + jitter
                };
            }
        }
        let avg = (lift[0] + lift[1]) * 0.5;
        self.subdivide(geometry, a, &mid, [lift[0], avg], span * 0.5, level + 1);
        self.subdivide(geometry, &mid, b, [avg, lift[1]], span * 0.5, level + 1);
    }
}
pub(super) fn draw(
    geometry: &mut Geometry<'_>,
    ray: Segment,
    style: BeamStyle,
    seed: u64,
    age: u64,
    alpha: f32,
) {
    let len = length(ray);
    if len <= 0. || !len.is_finite() || alpha <= 0. {
        return;
    }
    let phase = (mix_u64(seed) % 257) as f32 + age as f32;
    let amp = len * f32::from(style.displacement) / 256.;
    let sine = |i: f32| amp * (phase * std::f32::consts::PI / (7. + i)).sin();
    let wave = [
        sine(3.) + sine(0.),
        sine(5.) + sine(1.),
        amp + 0.5 * (sine(4.) + sine(2.)),
    ];
    let colors = [style.core, style.color, style.fork].map(|rgb| {
        let [r, g, b] = rgb.map(|v| {
            let c = f32::from(v) / 255.;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        });
        [r, g, b, alpha]
    });
    let mut bolt = Bolt {
        style,
        fork_at: len * f32::from(style.coupling),
        wave,
        random: mix_u64(seed ^ age.rotate_left(31)),
        colors,
    };
    bolt.subdivide(
        geometry,
        &[ray.from; STRANDS],
        &[ray.to; STRANDS],
        ray.lift,
        len * 256.,
        0,
    );
}
