// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Local match controls. No action in this module is a simulation command.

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
    let rates = crate::presentation::timing::SPEEDS;
    let index = rates.iter().position(|&rate| rate == current).unwrap_or(0);
    let next = if faster {
        (index + 1).min(rates.len() - 1)
    } else {
        index.saturating_sub(1)
    };
    rates[next]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Continue,
    Pause,
    FxMute,
    EvaMute,
    Slower,
    Faster,
    Inspector,
    Reload,
    Help,
    Exit,
}

pub(super) struct Overlay {
    pub paused: bool,
    pub policy: ClockPolicy,
    pub fx: u8,
    pub eva: u8,
    pub music: u8,
    pub fx_muted: bool,
    pub eva_muted: bool,
    pub music_muted: bool,
    pub help: bool,
}

impl Overlay {
    pub fn new(policy: ClockPolicy, muted: bool) -> Self {
        Self {
            paused: false,
            policy,
            fx: 100,
            eva: 100,
            music: 100,
            fx_muted: muted,
            eva_muted: muted,
            music_muted: muted,
            help: false,
        }
    }

    pub(super) fn apply_to_player(&self, player: &mut crate::session::audio_output::AudioPlayer) {
        use crate::presentation::audio::AudioChannel;
        player.set_paused(self.paused);
        for (channel, level, muted) in [
            (AudioChannel::Effect, self.fx, self.fx_muted),
            (AudioChannel::Eva, self.eva, self.eva_muted),
            (AudioChannel::Music, self.music, self.music_muted),
        ] {
            player.set_volume(channel, if muted { 0 } else { level });
        }
    }

    pub fn close(&mut self) {
        self.paused = false;
        self.help = false;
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
            Action::FxMute => self.fx_muted = !self.fx_muted,
            Action::EvaMute => self.eva_muted = !self.eva_muted,
            Action::Help => self.help = !self.help,
            _ => {}
        }
        true
    }
}

impl super::App {
    pub(super) fn active_tool(&self) -> bool {
        self.patrol.is_some()
            || self.canvas_cast.active()
            || self.target_mode.is_some()
            || self.tactical_mode.is_some()
            || self
                .sidebar
                .as_ref()
                .is_some_and(|sidebar| sidebar.has_active_tool())
    }

    pub(super) fn local_overlay_action(&mut self, action: Action) {
        let was_paused = self.overlay.paused;
        if !self.overlay.apply(action) {
            return;
        }
        if was_paused != self.overlay.paused {
            self.next_tick = std::time::Instant::now() + self.tick_period;
            self.previous_frame = self.frame.clone();
        }
        self.apply_audio_levels();
        match action {
            Action::Slower => self.change_speed(false),
            Action::Faster => self.change_speed(true),
            _ => {}
        }
    }

    pub(super) fn overlay_action(
        &mut self,
        action: Action,
        event_loop: &winit::event_loop::ActiveEventLoop,
    ) {
        match action {
            Action::Inspector if self.reload.is_some() => {
                self.local_overlay_action(Action::Continue);
                self.toggle_inspector();
            }
            Action::Reload if self.reload.is_some() => {
                self.local_overlay_action(Action::Continue);
                self.reload_scenario();
            }
            Action::Exit => event_loop.exit(),
            _ => self.local_overlay_action(action),
        }
    }

    pub(super) fn apply_audio_levels(&mut self) {
        if let Some(player) = &mut self.audio_player {
            self.overlay.apply_to_player(player);
        }
    }
}

#[cfg(test)]
mod tests;
