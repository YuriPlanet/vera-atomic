// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Presentation-only map and point-light calculations.
//!
//! Intensities and RGB multipliers remain separate until a material is shaded.
//! The default profile is the identity, preserving existing unlit scenes.

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lighting {
    pub ambient: f32,
    pub rgb: [f32; 3],
    pub ground: f32,
    pub level: f32,
}

impl Default for Lighting {
    fn default() -> Self {
        Self {
            ambient: 1.0,
            rgb: [1.0; 3],
            ground: 0.0,
            level: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightSample {
    pub intensity: f32,
    pub tint: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointLight {
    /// Position in map cells; visibility is authored in leptons (256 per cell).
    pub position: [f32; 2],
    pub visibility: f32,
    pub intensity: f32,
    pub tint: [f32; 3],
}

/// Spatial buckets bound the candidates visited by each terrain/object sample.
#[derive(Default)]
pub struct LightGrid {
    pub(crate) smooth_terrain: bool,
    // Cell-local sources have no spill across cell boundaries. Sampling these
    // directly avoids testing every neighbouring source in dense fields.
    local: HashMap<(i32, i32), Vec<PointLight>>,
    buckets: HashMap<(i32, i32), Vec<PointLight>>,
}

impl LightGrid {
    /// Filter the terrain field, independently of actor and sprite illumination.
    pub fn with_terrain_smoothing(mut self, enabled: bool) -> Self {
        self.smooth_terrain = enabled;
        self
    }
    pub fn new(lights: &[PointLight]) -> Self {
        let mut grid = Self::default();
        for &light in lights {
            if !light.visibility.is_finite()
                || !(0.0..=8192.0).contains(&light.visibility)
                || light.visibility == 0.0
                || light.position.iter().any(|value| !value.is_finite())
                || !light.intensity.is_finite()
                || light.tint.iter().any(|value| !value.is_finite())
            {
                continue;
            }
            if light.visibility <= 128.0 && light.position.iter().all(|x| *x - x.floor() == 0.5) {
                grid.local
                    .entry((
                        light.position[0].floor() as i32,
                        light.position[1].floor() as i32,
                    ))
                    .or_default()
                    .push(light);
                continue;
            }
            let radius = light.visibility / 256.0;
            let min = light.position.map(|v| ((v - radius) / 16.0).floor() as i32);
            let max = light.position.map(|v| ((v + radius) / 16.0).floor() as i32);
            for y in min[1]..=max[1] {
                for x in min[0]..=max[0] {
                    grid.buckets.entry((x, y)).or_default().push(light);
                }
            }
        }
        grid
    }

    pub fn sample(&self, profile: Lighting, cell: [f32; 2], elevation: i16) -> LightSample {
        let key = (
            (cell[0] / 16.0).floor() as i32,
            (cell[1] / 16.0).floor() as i32,
        );
        let lights = self.buckets.get(&key).into_iter().flatten();
        if self.local.is_empty() {
            return profile.sample_sources(cell, elevation, lights);
        }
        let local = (cell[0].floor() as i32, cell[1].floor() as i32);
        profile.sample_sources(
            cell,
            elevation,
            lights.chain(self.local.get(&local).into_iter().flatten()),
        )
    }
}

impl Lighting {
    /// Sample a cell before any object-only brightness adjustments.
    pub fn sample(self, cell: [f32; 2], elevation: i16, lights: &[PointLight]) -> LightSample {
        self.sample_sources(cell, elevation, lights)
    }
    fn sample_sources<'a>(
        self,
        cell: [f32; 2],
        elevation: i16,
        lights: impl IntoIterator<Item = &'a PointLight>,
    ) -> LightSample {
        let mut intensity = self.ambient - self.ground + self.level * f32::from(elevation);
        let mut tint = self.rgb;
        for light in lights {
            if light.visibility <= 0.0 {
                continue;
            }
            let distance = (cell[0] - light.position[0]).hypot(cell[1] - light.position[1]) * 256.0;
            let weight = (1.0 - distance / light.visibility).clamp(0.0, 1.0);
            intensity += light.intensity * weight;
            for (target, added) in tint.iter_mut().zip(light.tint) {
                *target += added * weight;
            }
        }
        LightSample {
            intensity: intensity.clamp(0.0, 2.0),
            tint: tint.map(|v| v.clamp(0.0, 2.0)),
        }
    }

    /// ExtraLight uses thousandths. Only the light added for each pair of
    /// elevation steps above the cell is multiplied by the airborne scale.
    pub fn object_sample(
        self,
        mut sample: LightSample,
        extra: i32,
        airborne: Option<(f32, f32)>,
    ) -> LightSample {
        let steps = airborne.map_or(0.0, |(height, scale)| {
            (height.max(0.0) / (2.0 * 13.0 / 32.0)).floor() * scale
        });
        sample.intensity =
            (sample.intensity + extra as f32 / 1000.0 + steps * self.level).clamp(0.0, 2.0);
        sample
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn point_light_and_aircraft_keep_independent_channels() {
        let map = Lighting {
            ambient: 0.5,
            level: 0.1,
            ..Lighting::default()
        };
        let lamp = PointLight {
            position: [0.0, 0.0],
            visibility: 512.0,
            intensity: 0.4,
            tint: [0.2, 0.0, 0.0],
        };
        let sample = map.sample([1.0, 0.0], 0, &[lamp]);
        assert!((sample.intensity - 0.7).abs() < 0.00001);
        assert!((sample.tint[0] - 1.1).abs() < 0.00001);
        let air = map.object_sample(sample, 100, Some((26.0 / 32.0, 1.0)));
        assert!((air.intensity - 0.9).abs() < 0.00001);
        assert_eq!(air.tint, sample.tint);
        for (height, scale, expected) in [
            (-1., 0.8, 0.8),
            (25. / 32., 0.8, 0.8),
            (26. / 32., 0.8, 0.88),
            (52. / 32., 0.6, 0.92),
            (100., 2., 2.),
        ] {
            let light = map.object_sample(sample, 100, Some((height, scale)));
            assert!((light.intensity - expected).abs() < 0.00001);
            assert_eq!(light.tint, sample.tint);
        }
        assert_eq!(map.sample([2.0, 0.0], 0, &[lamp]).intensity, 0.5);
    }

    #[test]
    fn grid_limits_candidates_in_sparse_scenes() {
        let lights: Vec<_> = (0..5000)
            .map(|x| PointLight {
                position: [x as f32 * 32.0, 0.5],
                visibility: 256.0,
                intensity: 0.1,
                tint: [0.0; 3],
            })
            .collect();
        let grid = LightGrid::new(&lights);
        assert!(grid.buckets.get(&(0, 0)).unwrap().len() < 5);
        assert_eq!(
            grid.sample(Lighting::default(), [0.0, 0.5], 0),
            Lighting::default().sample([0.0, 0.5], 0, &lights)
        );
    }
}
