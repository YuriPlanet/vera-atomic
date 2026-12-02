// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

impl App {
    pub(super) fn title(&self) -> String {
        let mode = self.patrol.as_ref().map_or(String::new(), |points| {
            format!(
                " | Patrol: {} points, Enter to send, Esc to cancel",
                points.len()
            )
        });
        format!(
            "VERA Atomic{} | frame {} | selected {}{} | shortcuts in HUD | Ctrl+click: fire Alt+click: move | Ctrl+1..0: group | arrows: pan wheel: zoom{}{}",
            match window_outcome::label(self.session.host.sim().house_outcome(LOCAL_HOUSE)) {
                Some("VICTORY") => " | VICTORY",
                Some("DEFEAT") => " | DEFEAT",
                _ => "",
            },
            self.frame.frame,
            self.selected.len(),
            format_args!(
                "{}{}",
                mode,
                if self.order_rejected {
                    " | order rejected"
                } else {
                    ""
                }
            ),
            self.sidebar_hint(),
            self.target_mode.map_or("", |mode| mode.hint()),
        )
    }

    fn sidebar_hint(&self) -> &'static str {
        if let Some(sidebar) = &self.sidebar {
            if let Some(target) = sidebar.target {
                return match target.input {
                    CastInput::Cell => " | Select a target cell, Esc cancels",
                    CastInput::Entity => " | Select a target entity, Esc cancels",
                };
            }
            if sidebar.preview.is_some() {
                return " | Footprint preview, Esc closes";
            }
            if sidebar.cast_active() {
                return " | Skill in progress";
            }
        }
        if let Some(mode) = self.tactical_mode {
            return match mode {
                engine_client::sidebar::TacticalAbility::Repair => {
                    " | Repair: click an owned entity, Esc cancels"
                }
                engine_client::sidebar::TacticalAbility::Sell => {
                    " | Sell: click an owned entity, Esc cancels"
                }
                engine_client::sidebar::TacticalAbility::Deploy => "",
            };
        }
        ""
    }

    pub(super) fn title_state(&self) -> TitleState {
        TitleState {
            frame: self.frame.frame,
            selected: self.selected.len(),
            patrol_points: self.patrol.as_ref().map(Vec::len),
            order_rejected: self.order_rejected,
            sidebar_hint: self.sidebar_hint(),
            target_mode: self.target_mode,
            outcome: self.session.host.sim().house_outcome(LOCAL_HOUSE),
        }
    }

    pub(super) fn update_title(&mut self) {
        if self
            .reload_notice
            .as_ref()
            .is_some_and(|notice| notice.failed)
        {
            return;
        }
        let state = self.title_state();
        if self.shown_title != Some(state)
            && let Some(gpu) = &self.gpu
        {
            gpu.window.set_title(&self.title());
            self.shown_title = Some(state);
        }
    }
}
