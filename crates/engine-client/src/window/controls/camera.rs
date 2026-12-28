// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Wall-clock camera motion never enters simulation frames or orders.
use crate::window::App;
use std::time::Instant;

#[derive(Clone, Copy)]
pub(in crate::window) struct Zoom {
    relative: f32,
    anchor: [f32; 2],
}

impl App {
    pub(super) fn queue_zoom(&mut self, amount: f32) {
        if !amount.is_finite() || amount == 0. {
            return;
        }
        let base = self.base_zoom();
        let Some(camera) = self.camera else {
            return;
        };
        let current = camera.zoom / base;
        let settings = self.hotkeys.camera;
        let from = self
            .controls
            .zoom
            .filter(|z| (z.relative - current) * amount > 0.)
            .map_or(current, |z| z.relative);
        let factor = 1.2_f32.powf(amount * f32::from(settings.zoom_speed) / 100.);
        let relative = crate::Camera::relative_zoom(from * factor);
        self.controls.zoom = Some(Zoom {
            relative,
            anchor: std::array::from_fn(|i| self.cursor[i] / camera.size[i].max(1.)),
        });
        self.controls.follow = None;
        if !settings.smooth_zoom {
            self.advance_zoom(0.);
        }
    }

    fn advance_zoom(&mut self, elapsed: f32) {
        let base = self.base_zoom();
        let (Some(target), Some(camera)) = (self.controls.zoom, &mut self.camera) else {
            return;
        };
        let current = camera.zoom / base;
        let delta = (target.relative / current).ln();
        let finish = !self.hotkeys.camera.smooth_zoom || delta.abs() < 0.0001;
        let ratio = if finish {
            self.controls.zoom = None;
            target.relative / current
        } else {
            (delta * (1. - (-20. * elapsed).exp())).exp()
        };
        let point = std::array::from_fn(|i| target.anchor[i] * camera.size[i]);
        camera.zoom_at(point, ratio, base);
    }

    pub(in crate::window) fn tick_camera(&mut self, now: Instant) {
        let elapsed = now
            .saturating_duration_since(self.last_camera_tick)
            .as_secs_f32()
            .min(0.1);
        self.last_camera_tick = now;
        if !self.focused
            || self.input_dialog()
            || self.canvas.modal()
            || self.canvas.presented_modal()
        {
            self.controls.zoom = None;
            return;
        }
        self.advance_zoom(elapsed);
        if self.cursor_inside
            && let Some(vector) = self
                .controls
                .pointer
                .and_then(|press| press.scroll_vector(self.cursor))
            && let Some(camera) = &mut self.camera
        {
            self.controls.follow = None;
            // The speed is proportional to displacement from the original
            // press, not to the number or size of cursor events per frame.
            let speed = f32::from(self.hotkeys.camera.scroll_speed) * 0.08;
            for (center, offset) in camera.center.iter_mut().zip(vector) {
                *center += offset * speed * elapsed / camera.zoom;
            }
        }
    }
}
