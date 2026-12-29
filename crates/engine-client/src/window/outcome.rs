// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Result presentation consumes authoritative outcomes. Redraws never start a timer.
use super::{App, hud::dialog::caption, sidebar::LOCAL_HOUSE};
use crate::{
    sidebar::SidebarDraw,
    ui_canvas::{MatchEnd, assets::CanvasAssets, budget::HudBudget, layout::Rect},
};
use engine_sim::{HouseId, HouseOutcome};
use std::time::{Duration, Instant};

pub(super) fn label(outcome: Option<HouseOutcome>) -> Option<&'static str> {
    match outcome {
        Some(HouseOutcome::Victorious) => Some("VICTORY"),
        Some(HouseOutcome::Defeated) => Some("DEFEAT"),
        Some(HouseOutcome::Active) | None => None,
    }
}

#[derive(Default)]
pub(super) struct ResultDisplay {
    local: Option<(HouseOutcome, u64)>,
    finished: Option<u64>,
    audio_deadline: Option<Instant>,
}

// Only public participants count. The neutral house must never keep an ended game alive.
fn ended(states: impl Iterator<Item = Option<HouseOutcome>>) -> bool {
    let mut defeated = false;
    let mut active = false;
    for state in states {
        match state {
            Some(HouseOutcome::Victorious) => return true,
            Some(HouseOutcome::Defeated) => defeated = true,
            _ => active = true,
        }
    }
    defeated && !active
}

impl ResultDisplay {
    pub(super) fn finished(&self) -> bool {
        self.finished.is_some()
    }

    fn observe(&mut self, frame: u64, local: Option<HouseOutcome>, complete: bool) -> bool {
        if self.local.is_none()
            && let Some(result @ (HouseOutcome::Defeated | HouseOutcome::Victorious)) = local
        {
            self.local = Some((result, frame));
        }
        if complete && !self.finished() {
            self.finished = Some(frame);
            return true;
        }
        false
    }

    // An eliminated player's short caption is never replayed when another side wins.
    pub(super) fn visible(&self, frame: u64, delay: u64) -> Option<HouseOutcome> {
        self.local.and_then(|(value, start)| {
            let final_result = self
                .finished
                .is_some_and(|stop| stop.saturating_sub(start) < delay);
            (final_result || frame.saturating_sub(start) < delay).then_some(value)
        })
    }

    fn ready(
        &mut self,
        frame: u64,
        delay: u64,
        now: Instant,
        busy: bool,
        bounded: bool,
        pending: bool,
    ) -> bool {
        if bounded
            || pending
            || !self
                .finished
                .is_some_and(|start| frame.saturating_sub(start) >= delay)
        {
            return false;
        }
        // The rule timer follows game speed. Once it expires a stalled audio device
        // can hold the window for at most two further wall-clock seconds.
        !busy
            || now
                >= *self
                    .audio_deadline
                    .get_or_insert_with(|| now + Duration::from_secs(2))
    }
}

impl App {
    pub(super) fn result_delay(&self) -> u64 {
        self.canvas
            .config
            .match_end
            .as_ref()
            .map_or(90, |spec| u64::from(spec.ticks))
    }
    pub(super) fn observe_outcome(&mut self) {
        let sim = self.session.host.sim();
        let local = (!self.session.host.spectating())
            .then(|| sim.house_outcome(LOCAL_HOUSE))
            .flatten();
        let complete = ended(
            self.popups
                .roster
                .iter()
                .map(|row| sim.house_outcome(HouseId(row.house))),
        );
        if self.popups.result.observe(self.ticks, local, complete) {
            self.dismiss_popups();
            self.clear_pointer_capture();
            self.orders.clear();
            self.selected.clear();
            self.refresh_comms(Instant::now());
        }
    }
    pub(super) fn auto_exit_ready(&mut self, now: Instant) -> bool {
        if !self.popups.result.finished() {
            return false;
        }
        let delay = self.result_delay();
        let busy = !self.overlay.eva_muted
            && self.overlay.eva > 0
            && self.audio_player.as_ref().is_some_and(|p| p.eva_busy());
        self.popups.result.ready(
            self.ticks,
            delay,
            now,
            busy,
            self.recording || self.frames.is_some(),
            self.bug_report_pending,
        )
    }
}

fn centered(rect: Rect, size: [u32; 2], scale: f32) -> Rect {
    let [l, t, r, b] = rect;
    let [w, h] = size.map(|n| n.max(1) as f32);
    let s = scale.min((r - l) / w).min((b - t) / h).max(0.);
    let x = (l + r - w * s) * 0.5;
    let y = (t + b - h * s) * 0.5;
    [x, y, x + w * s, y + h * s].map(f32::round)
}

pub(super) fn result_draws(
    outcome: HouseOutcome,
    spec: Option<&MatchEnd>,
    assets: &mut CanvasAssets,
    tactical: Rect,
    scale: f32,
    font_scale: f32,
) -> Vec<SidebarDraw> {
    let (image, text) = match outcome {
        HouseOutcome::Victorious => (
            spec.map(|s| &s.victory),
            spec.map_or("Victory", |s| s.victory_label.as_str()),
        ),
        HouseOutcome::Defeated => (
            spec.map(|s| &s.defeat),
            spec.map_or("Defeat", |s| s.defeat_label.as_str()),
        ),
        HouseOutcome::Active => return Vec::new(),
    };
    if let Some(image) = image
        && let Some(size) = assets.image_size(image)
    {
        return assets.draw(
            image,
            None,
            centered(tactical, size, scale),
            tactical,
            scale,
        );
    }
    // A pack can omit the optional caption image and supply a localized string.
    let mut draws = Vec::new();
    caption(
        &mut draws,
        centered(tactical, [436, 112], scale),
        tactical,
        text,
        font_scale * 2.5,
        [1., 0.94, 0.69, 1.],
        &mut HudBudget::default(),
    );
    draws
}

pub(super) fn status(size: [f32; 2], paused: bool, recording: bool) -> Vec<SidebarDraw> {
    let text = if paused {
        "PAUSED"
    } else if recording {
        "RECORDING"
    } else {
        return Vec::new();
    };
    let [width, height] = size;
    if width <= 0. || height <= 0. {
        return Vec::new();
    }
    let scale = ((width / (text.len() as f32 * 6.0 + 16.0)).floor() as u32).clamp(1, 3);
    let text_width = text.len() as f32 * 6.0 * scale as f32;
    let banner_width = (text_width + 24.0).min(width);
    let left = ((width - banner_width) * 0.5).round();
    let top = 26.0_f32.min((height - 1.0).max(0.0));
    let bottom = (top + 8.0 * scale as f32 + 12.0).min(height);
    let text_x = ((width - text_width) * 0.5).max(0.0).round();
    vec![
        SidebarDraw::Rect {
            rect: [left, top, left + banner_width, bottom],
            color: [0.04, 0.06, 0.07, 0.92],
        },
        SidebarDraw::Text {
            origin: [text_x, top + 6.],
            text: text.into(),
            color: [1.; 4],
            scale,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use HouseOutcome::{Active, Defeated, Victorious};

    #[test]
    fn pause_takes_precedence_over_explicit_recording() {
        for (paused, expected) in [(true, "PAUSED"), (false, "RECORDING")] {
            assert!(
                matches!(&status([800.,600.],paused,true)[1],SidebarDraw::Text{text,..}if text==expected)
            )
        }
        assert!(status([800., 600.], false, false).is_empty());
    }

    #[test]
    fn match_result_excludes_neutral_does_not_replay_or_stop_on_early_defeat() {
        let mut r = ResultDisplay::default();
        let is_done = |outcomes: &[HouseOutcome]| ended(outcomes.iter().copied().map(Some));
        assert!(!is_done(&[]));
        assert!(!is_done(&[Active, Defeated]));
        assert!(is_done(&[Defeated, Defeated]));
        assert!(is_done(&[Victorious, Victorious, Defeated]));
        assert!(!r.observe(5, Some(Defeated), false));
        assert_eq!(r.visible(94, 90), Some(Defeated));
        assert_eq!(r.visible(95, 90), None);
        assert!(r.observe(200, Some(Defeated), true));
        assert_eq!(r.visible(201, 90), None);
        assert!(!r.observe(210, Some(Defeated), true));
        assert_eq!(r.finished, Some(200));
        assert_eq!(label(Some(Defeated)), Some("DEFEAT"));
        assert_eq!(label(Some(Victorious)), Some("VICTORY"));
    }

    #[test]
    fn terminal_result_counts_logical_ticks_waits_for_audio_and_honors_explicit_capture() {
        let now = Instant::now();
        for result in [Victorious, Defeated] {
            let mut r = ResultDisplay::default();
            assert!(r.observe(13, Some(result), true));
            assert_eq!(r.visible(103, 90), Some(result));
            assert!(!r.ready(102, 90, now, false, false, false));
            assert!(!r.ready(103, 90, now, false, true, false));
            assert!(!r.ready(103, 90, now, false, false, true));
            assert!(!r.ready(103, 90, now, true, false, false));
            assert!(r.ready(104, 90, now, false, false, false));
            assert!(r.ready(200, 90, now + Duration::from_secs(2), true, false, false));
        }
    }

    #[test]
    fn terminal_caption_centers_on_tactical_rect_and_falls_back_to_text() {
        assert_eq!(
            centered([0., 0., 1720., 1000.], [436, 112], 1.),
            [642., 444., 1078., 556.]
        );
        let draws = result_draws(
            Defeated,
            None,
            &mut CanvasAssets::default(),
            [0., 0., 1720., 1000.],
            1.,
            1.,
        );
        assert!(
            draws
                .iter()
                .any(|d| matches!(d,SidebarDraw::ClippedText{text,..} if text=="Defeat"))
        );
    }
}
