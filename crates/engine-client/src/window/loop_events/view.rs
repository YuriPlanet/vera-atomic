// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Coalesce only the view. The simulation publishes every tick in sequence.
use super::*;
#[cfg(test)]
use std::time::Duration;

#[derive(Default)]
pub(in crate::window) struct ViewClock {
    next: Option<Instant>,
    pub(super) pending: bool,
}

impl ViewClock {
    fn due(&self, now: Instant, fixed: bool, percent: u8) -> bool {
        fixed || percent == 100 || self.next.is_none_or(|deadline| now >= deadline)
    }

    fn assembled(&mut self, start: Instant, end: Instant, percent: u8) {
        // Use the actual cost of preparing the last view. Do not withhold
        // another view for longer than a normal UI refresh interval.
        let elapsed = end.saturating_duration_since(start);
        let share = u32::from(percent.clamp(1, 100));
        let gap = elapsed.saturating_mul(100 - share) / share;
        self.next = Some(end + gap.min(timing::REDRAW_INTERVAL));
        self.pending = false;
    }
}

impl App {
    fn capture_view(&mut self) -> engine_render_proto::fx::CueFrame {
        self.session
            .host
            .update_local_frame(LOCAL_HOUSE, &self.frame, &mut self.previous_frame);
        std::mem::swap(&mut self.frame, &mut self.previous_frame);
        std::mem::replace(
            &mut self.frame.transient_fx,
            engine_render_proto::fx::CueFrame {
                frame: self.frame.frame,
                ..Default::default()
            },
        )
    }

    pub(super) fn observe_step(&mut self, force: bool) -> Result<(), crate::visuals::VisualError> {
        let spectator = self.session.host.spectating();
        let now = Instant::now();
        let due = force
            || self.bug_report_pending
            || self.view_clock.due(
                now,
                !self.tick_period.is_zero(),
                self.canvas.config.display.fast_forward_view_percent,
            );
        // Players always pass through the per-frame fog and identity filter.
        // Only the authorized full-map spectator can omit an intermediate projection.
        let cues = if spectator && !due {
            self.session.host.presentation_frame()
        } else {
            self.capture_view()
        };
        let result = self.presentation.publish(&cues);
        let result = if result == Err(PublishError::FrameGap) {
            self.presentation
                .skip_gap(cues.frame)
                .and_then(|()| self.presentation.publish(&cues))
        } else {
            result
        };
        if let Err(error) = result
            && error != PublishError::Capacity
        {
            eprintln!("presentation cue delivery error: {error:?}");
        }
        self.view_clock.pending = true;
        if due
            || self.presentation.remaining_capacity()
                < engine_sim::MAX_PRESENTATION_EVENTS_PER_FRAME
            || (!spectator && !self.session.host.sim().counter_receipts().is_empty())
        {
            self.flush_view()?;
        }
        Ok(())
    }

    pub(super) fn flush_view(&mut self) -> Result<(), crate::visuals::VisualError> {
        if !self.view_clock.pending {
            return Ok(());
        }
        let start = Instant::now();
        if self.frame.frame != self.session.host.sim().frame() {
            // This tick's cues have already entered the handoff.
            let _ = self.capture_view();
        }
        self.deliver_cues()?;
        self.view_clock.assembled(
            start,
            Instant::now(),
            self.canvas.config.display.fast_forward_view_percent,
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coalescing_is_adaptive_and_never_delays_fixed_rates() {
        let mut clock = ViewClock::default();
        let start = Instant::now();
        assert!(clock.due(start, false, 20));
        let end = start + Duration::from_millis(2);
        clock.assembled(start, end, 20);
        assert!(clock.due(end, true, 20));
        assert!(clock.due(end, false, 100));
        assert!(!clock.due(end + Duration::from_millis(7), false, 20));
        assert!(clock.due(end + Duration::from_millis(8), false, 20));
        clock.assembled(start, end, 1);
        assert!(clock.due(end + timing::REDRAW_INTERVAL, false, 1));
    }
}
