// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A listener in projected map pixels. Zoom and the sidebar affect the view, not the range.
use super::{AudioChannel, AudioConfig, AudioTrigger};
use crate::{Camera, HALF_WIDTH};

// Global prompts own this reserved UI sequence. A source at world (0,0) is still positional.
pub(crate) const GLOBAL_PROMPT: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Listener {
    center: [f32; 2],
    half: [f32; 2],
    range: f32,
    limit: f32,
}

pub(crate) fn source(trigger: AudioTrigger, channel: AudioChannel) -> Option<[f32; 2]> {
    if channel != AudioChannel::Effect || trigger.sequence == GLOBAL_PROMPT {
        return None;
    }
    let p = trigger.position;
    let cell = |v: i64| (v as f64 / crate::Q32) as f32;
    Some(crate::project(cell(p.x), cell(p.y), cell(p.z)))
}

use super::{Policy, SourceMode};
impl Listener {
    pub(crate) fn new(camera: &Camera, rect: [f32; 4], config: &AudioConfig) -> Option<Self> {
        let [l, t, r, b] = rect;
        if !(l < r && t < b && camera.zoom > 0.) {
            return None;
        }
        Some(Self {
            center: camera.world([(l + r) * 0.5, (t + b) * 0.5]),
            half: [(r - l) / (2. * camera.zoom), (b - t) / (2. * camera.zoom)],
            range: f32::from(config.spatial_range) * 2. * HALF_WIDTH,
            limit: f32::from(config.pan_limit) / 100.,
        })
    }

    #[cfg(test)]
    fn gains(self, source: Option<[f32; 2]>) -> Option<[f32; 2]> {
        self.mix(source, Policy::default())
    }
    pub(crate) fn mix(self, source: Option<[f32; 2]>, policy: Policy) -> Option<[f32; 2]> {
        if policy.mode == SourceMode::Global {
            return Some([1.; 2]);
        }
        let Some([x, y]) = source else {
            return Some([1.; 2]);
        };
        let dx = x - self.center[0];
        let outside = (dx.abs() - self.half[0])
            .max(2. * ((y - self.center[1]).abs() - self.half[1]))
            .max(0.);

        let range = if policy.range == 0 {
            self.range
        } else {
            f32::from(policy.range) * 2. * HALF_WIDTH
        };
        let distance = if policy.mode == SourceMode::Local {
            dx.abs().max(2. * (y - self.center[1]).abs())
        } else {
            outside
        };
        if distance > range {
            return None;
        }
        let volume = (1. - distance / range).max(f32::from(policy.min_volume) / 100.);
        if volume < 0.05 {
            return None;
        }
        let limit = policy.pan.map_or(self.limit, |p| f32::from(p) / 100.);
        let pan = (dx / (2. * self.half[0])).clamp(-limit, limit);
        Some([volume * (1. - pan.max(0.)), volume * (1. + pan.min(0.))])
    }
}

impl super::AudioScheduler {
    /// Discard distant effects before they can reserve logical voices or start cooldowns.
    pub(crate) fn advance_in_view(
        &mut self,
        frame: u64,
        cues: &[engine_render_proto::fx::Cue],
        extra: &[AudioTrigger],
        listener: Option<Listener>,
    ) -> super::AudioBatch {
        self.advance_filtered(frame, cues, extra, |config, t| {
            listener.is_none_or(|view| {
                config
                    .sound(t.sound)
                    .is_none_or(|s| view.mix(source(*t, s.channel), s.spatial).is_some())
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render_proto::fx::Point;
    #[test]
    fn tactical_center_edges_range_zoom_and_global_channels() {
        let camera = Camera {
            center: [100., 0.],
            size: [1000., 600.],
            zoom: 1.,
        };
        let view = Listener::new(&camera, [0., 0., 800., 600.], &AudioConfig::default()).unwrap();
        let at = |x, y| view.gains(Some([x, y]));
        assert_eq!(at(0., 0.), Some([1., 1.]));
        assert_eq!(at(-400., 0.), Some([1., 0.5]));
        assert_eq!(at(400., 300.), Some([0.5, 1.]));
        assert_eq!(at(0., 450.), Some([0.5; 2]));
        let far = at(700., 0.).unwrap();
        assert_eq!(far[1], 0.5);
        assert!(far[0] > 0. && far[0] < far[1]);
        assert_eq!(at(999., 0.), None);
        assert_eq!(at(0., 600.), None);
        let mut trigger = AudioTrigger {
            frame: 1,
            sequence: 1,
            sound: 0,
            position: Point {
                x: 100i64 << 32,
                y: 0,
                z: 0,
            },
        };
        assert_eq!(view.gains(source(trigger, AudioChannel::Effect)), None);
        for ch in [AudioChannel::Music, AudioChannel::Eva] {
            assert_eq!(view.gains(source(trigger, ch)), Some([1.; 2]));
        }
        trigger.sequence = GLOBAL_PROMPT;
        assert_eq!(
            view.gains(source(trigger, AudioChannel::Effect)),
            Some([1.; 2])
        );
        let zoom = Listener::new(
            &Camera { zoom: 2., ..camera },
            [0., 0., 800., 600.],
            &AudioConfig::default(),
        )
        .unwrap();
        assert_eq!(zoom.gains(Some([250., 0.])), Some([0.5, 1.]));
    }
}
