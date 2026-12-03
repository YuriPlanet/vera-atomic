// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Local match controls. No action in this module is a simulation command.
use engine_client::sidebar::SidebarDraw;
use engine_client::sidebar::hud_layout::HudLayout;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ClockPolicy {
    Local,
    #[allow(dead_code)] // Reserved for a future frame-locked session entry point.
    FrameLocked,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum EscapeRoute {
    DismissNotice,
    CancelTool,
    Open,
    Close,
}

pub(super) fn escape_route(open: bool, notice: bool, active_tool: bool) -> EscapeRoute {
    if open {
        EscapeRoute::Close
    } else if notice {
        EscapeRoute::DismissNotice
    } else if active_tool {
        EscapeRoute::CancelTool
    } else {
        EscapeRoute::Open
    }
}

pub(super) fn next_rate(current: u32, faster: bool) -> u32 {
    let rates = engine_client::presentation::timing::RATES;
    let index = rates.iter().position(|&rate| rate == current).unwrap_or(0);
    let next = if faster {
        (index + 1).min(rates.len() - 1)
    } else {
        index.saturating_sub(1)
    };
    rates[next]
}

pub(super) fn settings_hit(layout: &HudLayout, point: [f32; 2]) -> bool {
    layout
        .settings
        .is_some_and(|rect| HudLayout::contains(rect, point))
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum PointerRoute {
    Block,
    BeginSettings,
    EndSettings(bool),
    World,
}

/// Route settings and world input through the same exclusive pointer ownership.
pub(super) fn pointer_route(
    button: winit::event::MouseButton,
    state: winit::event::ElementState,
    right_down: bool,
    left_down: bool,
    settings_down: bool,
    settings_hit: bool,
) -> PointerRoute {
    use winit::event::{ElementState, MouseButton};
    if settings_down {
        return if button == MouseButton::Left && state == ElementState::Released {
            PointerRoute::EndSettings(settings_hit)
        } else {
            PointerRoute::Block
        };
    }
    if matches!(button, MouseButton::Left | MouseButton::Right)
        && !super::window_controls::exclusive_pointer(
            button == MouseButton::Right,
            state == ElementState::Pressed,
            right_down,
            left_down,
        )
    {
        return PointerRoute::Block;
    }
    if button == MouseButton::Left && state == ElementState::Pressed && settings_hit {
        return if left_down {
            PointerRoute::Block
        } else {
            PointerRoute::BeginSettings
        };
    }
    PointerRoute::World
}

pub(super) fn settings_draws(layout: &HudLayout) -> Vec<SidebarDraw> {
    let Some(rect) = layout.settings else {
        return Vec::new();
    };
    vec![
        SidebarDraw::Rect {
            rect,
            color: [0.16, 0.22, 0.20, 1.0],
        },
        SidebarDraw::Text {
            origin: [rect[0] + 5.0, 6.0],
            text: "OPTIONS".into(),
            color: [1.0, 1.0, 0.9, 1.0],
            scale: 1,
        },
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Continue,
    Pause,
    FxDown,
    FxUp,
    FxMute,
    EvaDown,
    EvaUp,
    EvaMute,
    Slower,
    Faster,
    Inspector,
    Reload,
    Help,
    Exit,
}

pub(super) struct Overlay {
    pub open: bool,
    pub paused: bool,
    pub policy: ClockPolicy,
    pub fx: u8,
    pub eva: u8,
    pub fx_muted: bool,
    pub eva_muted: bool,
    pub help: bool,
    pressed: Option<Action>,
}

impl Overlay {
    pub fn new(policy: ClockPolicy, muted: bool) -> Self {
        Self {
            open: false,
            paused: false,
            policy,
            fx: 100,
            eva: 100,
            fx_muted: muted,
            eva_muted: muted,
            help: false,
            pressed: None,
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.paused = false;
        self.pressed = None;
        self.help = false;
    }

    pub fn press(&mut self, size: [f32; 2], position: [f32; 2]) {
        self.pressed = self.hit(size, position);
    }

    pub fn release(&mut self, size: [f32; 2], position: [f32; 2]) -> Option<Action> {
        let pressed = self.pressed.take();
        pressed.filter(|action| Some(*action) == self.hit(size, position))
    }

    pub fn cancel_press(&mut self) {
        self.pressed = None;
    }

    /// Returns whether an external action is permitted by the session clock.
    pub fn apply(&mut self, action: Action) -> bool {
        match action {
            Action::Continue => self.close(),
            Action::Pause if self.policy == ClockPolicy::Local => self.paused = !self.paused,
            Action::Pause | Action::Slower | Action::Faster
                if self.policy == ClockPolicy::FrameLocked =>
            {
                return false;
            }
            Action::FxDown => self.fx = self.fx.saturating_sub(10),
            Action::FxUp => self.fx = self.fx.saturating_add(10).min(100),
            Action::FxMute => self.fx_muted = !self.fx_muted,
            Action::EvaDown => self.eva = self.eva.saturating_sub(10),
            Action::EvaUp => self.eva = self.eva.saturating_add(10).min(100),
            Action::EvaMute => self.eva_muted = !self.eva_muted,
            Action::Help => self.help = !self.help,
            _ => {}
        }
        true
    }

    fn hit(&self, size: [f32; 2], position: [f32; 2]) -> Option<Action> {
        self.buttons(size)
            .into_iter()
            .find_map(|(action, rect, _)| {
                (position[0] >= rect[0]
                    && position[0] < rect[2]
                    && position[1] >= rect[1]
                    && position[1] < rect[3])
                    .then_some(action)
            })
    }

    fn buttons(&self, size: [f32; 2]) -> Vec<(Action, [f32; 4], String)> {
        let width = size[0].clamp(1.0, 420.0);
        let x = (size[0] - width) / 2.0;
        let y = ((size[1] - 360.0) / 2.0).max(0.0);
        let row = |n: f32, left: f32, right: f32| {
            [
                x + width * left,
                y + 35.0 + n * 35.0,
                x + width * right,
                y + 64.0 + n * 35.0,
            ]
        };
        vec![
            (Action::Continue, row(0.0, 0.04, 0.49), "CONTINUE".into()),
            (
                Action::Pause,
                row(0.0, 0.51, 0.96),
                if self.policy == ClockPolicy::FrameLocked {
                    "PAUSE UNAVAILABLE"
                } else if self.paused {
                    "RESUME"
                } else {
                    "PAUSE"
                }
                .into(),
            ),
            (Action::FxDown, row(1.0, 0.04, 0.20), "FX -".into()),
            (
                Action::FxMute,
                row(1.0, 0.22, 0.78),
                format!(
                    "FX {}% {}",
                    self.fx,
                    if self.fx_muted { "MUTED" } else { "ON" }
                ),
            ),
            (Action::FxUp, row(1.0, 0.80, 0.96), "FX +".into()),
            (Action::EvaDown, row(2.0, 0.04, 0.20), "EVA -".into()),
            (
                Action::EvaMute,
                row(2.0, 0.22, 0.78),
                format!(
                    "EVA {}% {}",
                    self.eva,
                    if self.eva_muted { "MUTED" } else { "ON" }
                ),
            ),
            (Action::EvaUp, row(2.0, 0.80, 0.96), "EVA +".into()),
            (Action::Slower, row(3.0, 0.04, 0.49), "SPEED -  F6".into()),
            (Action::Faster, row(3.0, 0.51, 0.96), "SPEED +  F7".into()),
            (
                Action::Inspector,
                row(4.0, 0.04, 0.49),
                "INSPECTOR F3".into(),
            ),
            (Action::Reload, row(4.0, 0.51, 0.96), "RELOAD F5".into()),
            (Action::Help, row(5.0, 0.04, 0.96), "HELP F1".into()),
            (Action::Exit, row(6.0, 0.04, 0.96), "EXIT MATCH".into()),
        ]
    }

    pub fn draws(&self, size: [f32; 2], tps: u32) -> Vec<SidebarDraw> {
        let mut draws = vec![SidebarDraw::Rect {
            rect: [0.0, 0.0, size[0], size[1]],
            color: [0.0, 0.0, 0.0, 0.65],
        }];
        let width = size[0].clamp(1.0, 420.0);
        let x = (size[0] - width) / 2.0;
        let y = ((size[1] - 360.0) / 2.0).max(0.0);
        let panel = [x, y, x + width, (y + 360.0).min(size[1])];
        draws.push(SidebarDraw::Rect {
            rect: panel,
            color: [0.08, 0.12, 0.14, 0.98],
        });
        draws.push(SidebarDraw::Text {
            origin: [x + 12.0, y + 10.0],
            text: format!("MATCH OPTIONS  {tps} TPS"),
            color: [1.0, 1.0, 1.0, 1.0],
            scale: 2,
        });
        for (action, rect, label) in self.buttons(size) {
            let disabled = self.policy == ClockPolicy::FrameLocked
                && matches!(action, Action::Pause | Action::Slower | Action::Faster);
            draws.push(SidebarDraw::Rect {
                rect,
                color: if disabled {
                    [0.12, 0.12, 0.12, 1.0]
                } else if self.pressed == Some(action) {
                    [0.38, 0.42, 0.24, 1.0]
                } else {
                    [0.20, 0.27, 0.25, 1.0]
                },
            });
            draws.push(SidebarDraw::Text {
                origin: [rect[0] + 4.0, rect[1] + 10.0],
                text: label,
                color: [0.95, 0.95, 0.85, 1.0],
                scale: 1,
            });
        }
        if self.help {
            draws.push(SidebarDraw::Text {
                origin: [x + 8.0, y + 290.0],
                text: "ESC CLOSE  F3 INSPECT  F5 RELOAD  F6/F7 SPEED".into(),
                color: [1.0, 1.0, 0.7, 1.0],
                scale: 1,
            });
        }
        draws
    }
}

impl super::App {
    pub(super) fn overlay_open(&mut self) {
        self.overlay.open = true;
        self.settings_pressed = false;
        self.command_pressed = None;
        self.strip_pressed = false;
        self.world_pressed = None;
        self.sidebar_pressed = None;
        self.right_pressed = None;
        self.right_dragged = false;
        self.pan = None;
        self.dragging_minimap = false;
    }

    pub(super) fn active_tool(&self) -> bool {
        self.patrol.is_some()
            || self.target_mode.is_some()
            || self.tactical_mode.is_some()
            || self
                .sidebar
                .as_ref()
                .is_some_and(|sidebar| sidebar.has_active_tool())
    }

    pub(super) fn overlay_action(
        &mut self,
        action: Action,
        event_loop: &winit::event_loop::ActiveEventLoop,
    ) {
        let was_paused = self.overlay.paused;
        if !self.overlay.apply(action) {
            return;
        }
        if was_paused != self.overlay.paused {
            self.next_tick = std::time::Instant::now() + self.tick_period;
            self.previous_frame = self.frame.clone();
        }
        use engine_client::presentation::audio::AudioChannel;
        if let Some(player) = &mut self.audio_player {
            player.set_volume(
                AudioChannel::Effect,
                if self.overlay.fx_muted {
                    0
                } else {
                    self.overlay.fx
                },
            );
            player.set_volume(
                AudioChannel::Eva,
                if self.overlay.eva_muted {
                    0
                } else {
                    self.overlay.eva
                },
            );
        }
        match action {
            Action::Slower => self.change_speed(false),
            Action::Faster => self.change_speed(true),
            Action::Inspector if self.reload.is_some() => {
                self.overlay_action(Action::Continue, event_loop);
                self.toggle_inspector();
            }
            Action::Reload if self.reload.is_some() => {
                self.overlay_action(Action::Continue, event_loop);
                self.reload_sandbox();
            }
            Action::Exit => event_loop.exit(),
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "window_overlay/tests.rs"]
mod tests;
