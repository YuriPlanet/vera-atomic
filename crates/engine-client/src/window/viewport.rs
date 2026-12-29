// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! The window reports physical pixels. DPI changes must never scale mouse coordinates twice.
use super::{App, profile_path};
use crate::{Camera, ui_canvas::DisplayPreferences};
use std::{
    io,
    time::{Duration, Instant},
};
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    window::{Fullscreen, Window, WindowAttributes},
};

#[derive(Default)]
pub(super) struct Viewport {
    pub minimized: bool,
    pending: Option<DisplayTrial>,
    pub window_pos: Option<PhysicalPosition<i32>>,
}

struct DisplayTrial {
    previous: DisplayPreferences,
    deadline: Instant,
}

impl Viewport {
    pub fn seconds_left(&self, now: Instant) -> Option<u64> {
        self.pending.as_ref().map(|test| {
            test.deadline
                .saturating_duration_since(now)
                .as_millis()
                .div_ceil(1000) as u64
        })
    }
    pub fn confirming(&self) -> bool {
        self.pending.is_some()
    }
}

pub(super) fn load_preferences(default: DisplayPreferences) -> DisplayPreferences {
    let Some(path) = profile_path("display.ini") else {
        return default;
    };
    if path.metadata().is_ok_and(|m| m.len() <= 4096)
        && let Ok(text) = std::fs::read_to_string(&path)
    {
        match default.with_overrides("display.ini", &text) {
            Ok(cfg) => return cfg,
            Err(error) => eprintln!("display settings ignored: {error}"),
        }
    }
    default
}

pub(super) fn store_preferences(prefs: DisplayPreferences) -> io::Result<()> {
    let path = profile_path("display.ini")
        .ok_or_else(|| io::Error::other("profile directory not available"))?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&tmp, prefs.encode())?;
    std::fs::rename(tmp, path)
}

pub(super) fn tactical_midpoint(camera: &Camera, rect: [f32; 4]) -> [f32; 2] {
    camera.world([(rect[0] + rect[2]) * 0.5, (rect[1] + rect[3]) * 0.5])
}

fn resize_projection(camera: &mut Camera, size: [u32; 2]) {
    let old_height = camera.size[1];
    camera.size = size.map(|n| n as f32);
    camera.zoom *= camera.size[1] / old_height;
}

impl App {
    pub(super) fn window_attributes(&self) -> WindowAttributes {
        let settings = self.canvas.config.display;
        let [w, h] = settings.window_size.unwrap_or(self.window_size);
        Window::default_attributes()
            .with_title(self.title())
            .with_inner_size(PhysicalSize::new(w, h))
            .with_min_inner_size(PhysicalSize::new(320, 200))
            .with_fullscreen(settings.borderless.then_some(Fullscreen::Borderless(None)))
    }

    pub(super) fn base_zoom(&self) -> f32 {
        let h = self
            .camera
            .map_or(self.window_size[1] as f32, |c| c.size[1]);
        h / f32::from(self.canvas.config.world_height)
    }

    pub(super) fn invalidate_viewport(&mut self) {
        self.display_camera = None;
        self.clear_pointer_capture();
        self.canvas.invalidate_presented();
        if let Some(sidebar) = &mut self.sidebar {
            sidebar.invalidate_canvas_presented();
        }
    }

    /// Preserve the point at the center of the tactical rectangle as well as player zoom.
    pub(super) fn resize_viewport(&mut self, size: [u32; 2]) -> Result<(), String> {
        self.finish_present(true)?;
        let center = self
            .camera
            .as_ref()
            .zip(self.hud_layout())
            .map(|(c, l)| tactical_midpoint(c, l.tactical));
        self.invalidate_viewport();
        self.display.minimized = size.contains(&0);
        if self.display.minimized {
            return Ok(());
        }
        if let Some(gpu) = &mut self.gpu {
            gpu.device_mut().resize(size[0], size[1]);
        }
        if let Some(camera) = &mut self.camera {
            resize_projection(camera, size);
            self.refresh_canvas()?;
            if let Some(point) = center {
                self.center_tactical(point)
            }
        }
        Ok(())
    }

    pub(super) fn apply_display(&mut self, prefs: DisplayPreferences) -> io::Result<()> {
        let old = self.canvas.config.display;
        if prefs == old {
            return Ok(());
        }
        let mode_changed =
            old.borderless != prefs.borderless || old.window_size != prefs.window_size;
        let mut previous = old;
        if mode_changed
            && !previous.borderless
            && let Some(camera) = self.camera
        {
            previous.window_size = Some(camera.size.map(|x| x as u32));
        }
        let result = self.set_display(prefs).and_then(|_| {
            if mode_changed {
                self.display.pending = Some(DisplayTrial {
                    previous,
                    deadline: Instant::now() + Duration::from_secs(12),
                });
                self.clear_pointer_capture();
                Ok(())
            } else {
                store_preferences(prefs)
            }
        });
        if result.is_err() {
            self.set_display(previous)?;
        }
        result
    }

    pub(super) fn finish_display_trial(&mut self, keep: bool) {
        let Some(trial) = self.display.pending.take() else {
            return;
        };
        self.clear_pointer_capture();
        if keep {
            match store_preferences(self.canvas.config.display) {
                Ok(()) => return,
                Err(error) => self.settings_error(error),
            }
        }
        if let Err(error) = self.set_display(trial.previous) {
            self.settings_error(error);
        }
    }

    fn set_display(&mut self, prefs: DisplayPreferences) -> io::Result<()> {
        let old = self.canvas.config.display;
        self.canvas.config.display = prefs;
        if old.ui != prefs.ui || old.borderless != prefs.borderless {
            let center = self
                .camera
                .as_ref()
                .zip(self.hud_layout())
                .map(|(c, l)| tactical_midpoint(c, l.tactical));
            self.invalidate_viewport();
            self.canvas.invalidate_layout();
            self.refresh_canvas().map_err(io::Error::other)?;
            if let Some(p) = center {
                self.center_tactical(p)
            }
        }
        if let Some(gpu) = &self.gpu {
            let window = &gpu.window;
            if old.borderless != prefs.borderless {
                if prefs.borderless {
                    self.display.window_pos = window.outer_position().ok();
                    window.set_fullscreen(Some(Fullscreen::Borderless(window.current_monitor())));
                } else {
                    window.set_fullscreen(None);
                    if let Some(pos) = self.display.window_pos.take()
                        && window.available_monitors().any(|m| {
                            let start = m.position();
                            let size = m.size();
                            (start.x..start.x.saturating_add_unsigned(size.width)).contains(&pos.x)
                                && (start.y..start.y.saturating_add_unsigned(size.height))
                                    .contains(&pos.y)
                        })
                    {
                        window.set_outer_position(pos);
                    }
                }
            }
            if !prefs.borderless && (old.borderless || old.window_size != prefs.window_size) {
                let [w, h] = prefs.window_size.unwrap_or(self.window_size);
                if let Some(actual) = window.request_inner_size(PhysicalSize::new(w, h)) {
                    self.resize_viewport([actual.width, actual.height])
                        .map_err(io::Error::other)?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::display::center_on_tactical;

    #[test]
    fn display_trial_expires_independently_of_game_pause() {
        let now = Instant::now();
        let mut view = Viewport::default();
        assert_eq!(view.seconds_left(now), None);
        view.pending = Some(DisplayTrial {
            previous: DisplayPreferences::default(),
            deadline: now + Duration::from_secs(12),
        });
        assert_eq!(
            view.seconds_left(now + Duration::from_millis(1010)),
            Some(11)
        );
        assert_eq!(view.seconds_left(now + Duration::from_secs(12)), Some(0));
        assert_eq!(view.seconds_left(now + Duration::from_secs(20)), Some(0));
    }

    #[test]
    fn physical_height_preserves_tactical_center_and_user_zoom() {
        let mut cam = Camera {
            center: [1812., 3020.],
            size: [1920., 1080.],
            zoom: 1.5 * 1.25,
        };
        let rect = [0., 0., 1752., 1048.];
        let center = tactical_midpoint(&cam, rect);
        let upper_left = cam.world([0., 0.]);
        for [w, h] in [
            [2560, 1440],
            [3840, 2160],
            [3440, 1440],
            [5120, 1440],
            [1920, 1080],
        ] {
            resize_projection(&mut cam, [w, h]);
            let ratio = h as f32 / 1080.;
            let rect = [0., 0., w as f32 - 168. * ratio, 1048. * ratio];
            cam.center = center_on_tactical(&cam, rect, center);
            let actual = tactical_midpoint(&cam, rect);
            for axis in 0..2 {
                assert!((actual[axis] - center[axis]).abs() * cam.zoom < 0.01);
            }
            let extra = (w as f32 - 1920. * ratio) * 0.5;
            let top = cam.world([extra, 0.]);
            for axis in 0..2 {
                assert!((top[axis] - upper_left[axis]).abs() * cam.zoom < 0.01);
            }
        }
    }
}
