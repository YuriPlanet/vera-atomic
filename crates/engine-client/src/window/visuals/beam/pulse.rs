// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A world-space pulse changes height along a directed ray. Its centreline and
//! depth use the same three-dimensional samples, including ramps and air shots.
use super::{BeamStyle, Geometry, Point, Segment, line, project};

const MAX_SEGMENTS: usize = 512;

struct Wave {
    ray: Segment,
    segments: usize,
    cycles: f32,
    growth: f32,
    amplitude: f32,
}

impl Wave {
    fn new(ray: Segment, style: BeamStyle, age: u64) -> Option<Self> {
        let length = ray
            .from
            .iter()
            .zip(ray.to)
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f32>()
            .sqrt()
            * 256.;
        if !length.is_finite() || length <= f32::EPSILON {
            return None;
        }
        let cycles = (length / f32::from(style.wavelength)).max(f32::from(style.cycles));
        // Short beams still need enough samples to keep the minimum number
        // of waves recognizable. Long custom ranges share a per-ray ceiling.
        let segments = if style.spacing == 0 {
            usize::from(style.segments)
        } else {
            (length / f32::from(style.spacing))
                .ceil()
                .max((cycles * 8.).ceil()) as usize
        }
        .clamp(1, MAX_SEGMENTS);
        let period = u64::from(style.ticks);
        Some(Self {
            ray,
            segments,
            cycles,
            growth: (age % period) as f32 / period as f32,
            amplitude: f32::from(style.amplitude) / 256.,
        })
    }

    fn sample(&self, i: usize) -> (Point, f32) {
        let t = i as f32 / self.segments as f32;
        let wave = if i == 0 || i == self.segments {
            0.
        } else {
            (t * self.cycles * std::f32::consts::TAU).sin() * self.growth
        };
        let mut world: [f32; 3] = std::array::from_fn(|axis| {
            self.ray.from[axis] + (self.ray.to[axis] - self.ray.from[axis]) * t
        });
        world[2] += wave * self.amplitude;
        let screen = project(world[0], world[1], world[2]);
        let lift = self.ray.lift[0] + (self.ray.lift[1] - self.ray.lift[0]) * t;
        let brightness = if self.amplitude > 0. {
            0.5 + wave.abs() * 0.5
        } else {
            1.
        };
        (
            Point {
                world,
                screen,
                lift,
            },
            brightness,
        )
    }
}

pub(super) fn draw(g: &mut Geometry<'_>, ray: Segment, style: BeamStyle, age: u64, opacity: f32) {
    let Some(wave) = Wave::new(ray, style, age) else {
        return;
    };
    let mut a = wave.sample(0).0;
    for i in 1..=wave.segments {
        if g.world_effect_remaining() < 6 {
            break;
        }
        let (b, brightness) = wave.sample(i);
        let color = |channels: [u8; 3]| {
            let [r, g, b] = channels.map(|c| f32::from(c) * brightness / 255.);
            [r, g, b, opacity]
        };
        let width = f32::from(style.width) * 0.5;
        line(g, &[a, b], color(style.color), width, 0.);
        if style.core != style.color {
            line(g, &[a, b], color(style.core), width * 0.4, 0.);
        }
        a = b;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::skirmish::pack::{compiled_pack, scenario_file};
    use crate::visuals::VisualConfig;

    #[test]
    fn authored_pulse_tracks_range_eight_directions_and_its_last_visible_tick() {
        let pack = compiled_pack();
        let ini = VisualConfig::read(scenario_file("visuals.ini")).unwrap();
        let config =
            VisualConfig::compile("visuals.ini", &ini, &pack.rules, &pack.symbols).unwrap();
        let style = config.beam_styles["beam_pulseray"];
        assert_eq!(style.color, [0, 255, 0]);
        assert_eq!(style.core, style.color);
        assert!(!style.fade);
        assert_eq!(
            (style.width, style.ticks, style.amplitude, style.spacing),
            (1, 15, 40, 10)
        );
        assert!(Wave::new(([0.; 3], [0.; 3]).into(), style, 1).is_none());
        for direction in 0..8 {
            let (sin, cos) = (direction as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            for (distance, peaks) in [(180., 2), (1080., 6)] {
                let to = [cos * distance / 256., sin * distance / 256., 0.];
                let ray = Segment::from(([0.; 3], to));
                let mut prior = 0.;
                for age in 0..15 {
                    let wave = Wave::new(ray, style, age).unwrap();
                    let mut max = 0_f32;
                    let mut rising = 0;
                    let mut positive = false;
                    for i in 0..=wave.segments {
                        let (p, brightness) = wave.sample(i);
                        let height = p.world[2] * 256.;
                        max = max.max(height.abs());
                        assert!((brightness - (0.5 + height.abs() / 80.)).abs() < 0.0001);
                        if height > 0.001 && !positive {
                            rising += 1;
                        }
                        positive = height > 0.001;
                    }
                    assert_eq!(wave.sample(0).0.world, ray.from);
                    assert_eq!(wave.sample(wave.segments).0.world, ray.to);
                    if age == 0 {
                        assert_eq!(max, 0.);
                    } else {
                        assert!(max > prior);
                        assert_eq!(rising, peaks);
                    }
                    prior = max;
                }
                assert!((36.0..37.4).contains(&prior));
            }
        }
    }
}
