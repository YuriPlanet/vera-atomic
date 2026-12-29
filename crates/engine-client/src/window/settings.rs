// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Local commands shared by the authored controls and their value labels.
use super::App;
use crate::ui_canvas::{Action, Button, DisplayPreferences};
use std::{
    io,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::window) enum Setting {
    Mode,
    Size,
    Ui,
    Font,
    Pointer,
    Smooth,
    ZoomSpeed,
    ScrollSpeed,
    VxlFxaa,
    BackgroundRecording,
    ActionLines,
    Tooltips,
    Rate,
    Reset,
}

impl Setting {
    pub(in crate::window) fn parse(name: &str) -> Option<Self> {
        [
            ("WindowMode", Self::Mode),
            ("WindowSize", Self::Size),
            ("UiScale", Self::Ui),
            ("FontScale", Self::Font),
            ("PointerScale", Self::Pointer),
            ("SmoothZoom", Self::Smooth),
            ("ZoomSpeed", Self::ZoomSpeed),
            ("ScrollSpeed", Self::ScrollSpeed),
            ("BackgroundRecording", Self::BackgroundRecording),
            ("VxlFXAA", Self::VxlFxaa),
            ("ActionLines", Self::ActionLines),
            ("Tooltips", Self::Tooltips),
            ("GameSpeed", Self::Rate),
            ("ResetScale", Self::Reset),
        ]
        .into_iter()
        .find_map(|(key, item)| key.eq_ignore_ascii_case(name).then_some(item))
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PanelValues {
    pub volumes: [u8; 3],
    tps: u32,
    smooth: bool,
    zoom: u16,
    scroll: u16,
    resolution: [u32; 2],
    muted: [bool; 2],
}

#[cfg(test)]
impl Default for PanelValues {
    fn default() -> Self {
        Self {
            volumes: [100; 3],
            tps: 15,
            smooth: true,
            zoom: 100,
            scroll: 100,
            resolution: [1280, 800],
            muted: [false; 2],
        }
    }
}

fn active(b: bool) -> &'static str {
    if b { "开" } else { "关" }
}
fn scale_label(n: u16) -> String {
    if n == 100 {
        "自动".into()
    } else {
        format!("{n}%")
    }
}

impl PanelValues {
    pub(in crate::window) fn label(&self, button: &Button, display: DisplayPreferences) -> String {
        let title = &button.label;
        let Action::CommandAction(name) = &button.action else {
            return title.clone();
        };
        let value = match Setting::parse(name) {
            Some(Setting::Mode) => {
                if display.borderless {
                    "无边框全屏".to_owned()
                } else {
                    "窗口".to_owned()
                }
            }
            Some(Setting::Size) => {
                let [w, h] = self.resolution;
                format!("{w} × {h}")
            }
            Some(Setting::Ui) => scale_label(display.ui),
            Some(Setting::Font) => scale_label(display.font),
            Some(Setting::Pointer) => scale_label(display.pointer),
            Some(Setting::Smooth) => active(self.smooth).into(),
            Some(Setting::ScrollSpeed) => format!("{}%", self.scroll),
            Some(Setting::ZoomSpeed) => format!("{}%", self.zoom),
            Some(Setting::BackgroundRecording) => active(display.background_recording).into(),
            Some(Setting::VxlFxaa) => active(display.vxl_fxaa).into(),
            Some(Setting::ActionLines) => active(display.action_lines).into(),
            Some(Setting::Tooltips) => active(display.tooltips).into(),
            Some(Setting::Rate) => crate::presentation::timing::rate_label(self.tps, "TPS"),
            _ if name.eq_ignore_ascii_case("ToggleFxMute") => active(self.muted[0]).into(),
            _ if name.eq_ignore_ascii_case("ToggleEvaMute") => active(self.muted[1]).into(),
            _ => return title.clone(),
        };
        format!("{title}   {value}")
    }
}

fn step<T: Copy + PartialEq>(current: T, items: &[T]) -> T {
    let i = items
        .iter()
        .position(|v| *v == current)
        .map_or(0, |i| (i + 1) % items.len());
    items[i]
}

fn cycle_size(size: [u32; 2], maximum: [u32; 2], launcher: [u32; 2]) -> [u32; 2] {
    let mut sizes = vec![
        [800, 600],
        [1024, 768],
        [1280, 720],
        [1280, 800],
        [1366, 768],
        [1600, 900],
        [1920, 1080],
        [1920, 1200],
        [2560, 1440],
        [2560, 1600],
        [3440, 1440],
        [3840, 2160],
        [5120, 1440],
        launcher,
    ];
    sizes.retain(|[w, h]| *w <= maximum[0] && *h <= maximum[1]);
    sizes.sort_unstable();
    sizes.dedup();
    if sizes.is_empty() {
        size
    } else {
        step(size, &sizes)
    }
}

impl App {
    pub(in crate::window) fn panel_values(&self) -> PanelValues {
        let camera = self.hotkeys.camera;
        PanelValues {
            volumes: [self.overlay.fx, self.overlay.eva, self.overlay.music],
            tps: self.tps,
            smooth: camera.smooth_zoom,
            zoom: camera.zoom_speed,
            scroll: camera.scroll_speed,
            resolution: self
                .camera
                .map_or(self.window_size, |c| c.size.map(|n| n as u32)),
            muted: [self.overlay.fx_muted, self.overlay.eva_muted],
        }
    }

    pub(in crate::window) fn adjust_setting(&mut self, setting: Setting) {
        if let Err(error) = self.try_setting(setting) {
            self.settings_error(error)
        }
    }
    pub(super) fn settings_error(&mut self, error: io::Error) {
        self.reload_notice = Some(super::reload::ReloadNotice {
            text: format!("无法保存设置  {error}"),
            failed: true,
            expires: Some(Instant::now() + Duration::from_secs(5)),
        });
    }

    fn try_setting(&mut self, setting: Setting) -> io::Result<()> {
        let mut prefs = self.canvas.config.display;
        let mut camera = self.hotkeys.camera;
        let scales = &[50, 75, 90, 100, 110, 125, 150, 175, 200];
        let speed = &[10, 25, 50, 75, 100, 125, 150, 175, 200, 250, 300, 400];
        match setting {
            Setting::Mode => {
                if !prefs.borderless
                    && let Some(c) = self.camera
                {
                    let size = c.size.map(|n| n as u32);
                    if (320..=16384).contains(&size[0]) && (200..=16384).contains(&size[1]) {
                        prefs.window_size = Some(size)
                    }
                }
                prefs.borderless = !prefs.borderless;
            }
            Setting::Size => {
                if prefs.borderless {
                    return Ok(());
                }
                let max = self
                    .gpu
                    .as_ref()
                    .and_then(|g| g.window.current_monitor())
                    .map_or([16384, 16384], |m| [m.size().width, m.size().height]);
                prefs.window_size = Some(cycle_size(
                    self.panel_values().resolution,
                    max,
                    self.window_size,
                ));
            }
            Setting::Ui => prefs.ui = step(prefs.ui, scales),
            Setting::Font => prefs.font = step(prefs.font, scales),
            Setting::Pointer => prefs.pointer = step(prefs.pointer, scales),
            Setting::BackgroundRecording => {
                prefs.background_recording = !prefs.background_recording
            }
            Setting::VxlFxaa => prefs.vxl_fxaa = !prefs.vxl_fxaa,
            Setting::ActionLines => prefs.action_lines = !prefs.action_lines,
            Setting::Tooltips => prefs.tooltips = !prefs.tooltips,
            Setting::Smooth => camera.smooth_zoom = !camera.smooth_zoom,
            Setting::ScrollSpeed => camera.scroll_speed = step(camera.scroll_speed, speed),
            Setting::ZoomSpeed => camera.zoom_speed = step(camera.zoom_speed, speed),
            Setting::Rate => {
                self.set_rate(step(self.tps, &crate::presentation::timing::SPEEDS));
            }
            Setting::Reset => {
                prefs.ui = 100;
                prefs.pointer = 100;
                prefs.font = 100;
            }
        }
        if camera != self.hotkeys.camera {
            self.hotkeys.save_camera(camera)?;
        }
        self.apply_display(prefs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolution_cycles_only_over_supported_window_sizes_and_keeps_launcher_choice() {
        assert_eq!(
            cycle_size([1280, 720], [1280, 800], [1272, 760]),
            [1280, 800]
        );
        assert_eq!(
            cycle_size([1280, 800], [1280, 800], [1272, 760]),
            [800, 600]
        );
        assert_eq!(
            cycle_size([1024, 768], [1280, 800], [1272, 760]),
            [1272, 760]
        );
        assert_eq!(cycle_size([480, 320], [480, 320], [1920, 1080]), [480, 320]);
    }
}
