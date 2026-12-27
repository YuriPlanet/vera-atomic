// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Session-local player input. No packets, command playback, hidden units or remote senders.

use super::super::{App, overlay::ClockPolicy};
use super::{LOCAL_HOUSE, TargetMode};
use crate::{Camera, ui_canvas::LocalComms};
use engine_sim::HouseOutcome;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
use winit::{
    event::{ElementState, Ime, WindowEvent},
    keyboard::{KeyCode, PhysicalKey},
};

mod draw;

const MAX_LINES: usize = 4;
const MAX_TEXT_UNITS: usize = 127;
const DISPLAY: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(in crate::window) struct Feedback {
    markers: VecDeque<Marker>,
    selected: Option<usize>,
    lines: VecDeque<(Instant, String)>,
    editing: Option<Edit>,
}
struct Marker {
    point: [f32; 2],
    note: String,
}
struct Edit {
    marker: Option<usize>,
    text: String,
    preedit: String,
}

fn append_text(out: &mut String, input: &str) {
    let mut left = MAX_TEXT_UNITS.saturating_sub(out.encode_utf16().count());
    for ch in input.chars().filter(|c| !c.is_control()) {
        if ch.len_utf16() > left {
            break;
        }
        left -= ch.len_utf16();
        out.push(ch);
    }
}

fn permitted(policy: ClockPolicy, observer: Option<u32>, outcome: Option<HouseOutcome>) -> bool {
    policy == ClockPolicy::Local
        && observer == Some(LOCAL_HOUSE.0)
        && outcome == Some(HouseOutcome::Active)
}

impl Feedback {
    pub(in crate::window) fn editing(&self) -> bool {
        self.editing.is_some()
    }

    fn room(&self, cfg: &LocalComms) -> bool {
        cfg.beacon_limit > 0
            && (cfg.replace_oldest || self.markers.len() < usize::from(cfg.beacon_limit))
    }

    fn place(&mut self, cfg: &LocalComms, point: [f32; 2]) -> bool {
        if !self.room(cfg) || self.editing() {
            return false;
        }
        while self.markers.len() >= usize::from(cfg.beacon_limit) {
            self.markers.pop_front();
        }
        self.markers.push_back(Marker {
            point,
            note: String::new(),
        });
        self.selected = Some(self.markers.len() - 1);
        true
    }

    /// Inverse isometric distance. The original pick radius is half a cell.
    pub(super) fn select(&mut self, point: [f32; 2]) -> bool {
        self.selected = self.markers.iter().rposition(|m| {
            let dx = (m.point[0] - point[0]) / crate::HALF_WIDTH;
            let dy = (m.point[1] - point[1]) / crate::HALF_HEIGHT;
            dx * dx + dy * dy < 0.5
        });
        self.selected.is_some()
    }

    fn delete(&mut self) -> bool {
        self.selected
            .take()
            .and_then(|n| self.markers.remove(n))
            .is_some()
    }

    fn begin(&mut self, allow_chat: bool, annotate: bool) -> bool {
        let marker = if annotate { self.selected } else { None };
        if marker.is_none() && !allow_chat {
            return false;
        }
        let text = marker
            .and_then(|i| self.markers.get(i))
            .map(|m| m.note.clone())
            .unwrap_or_default();
        self.editing = Some(Edit {
            marker,
            text,
            preedit: String::new(),
        });
        true
    }

    fn finish(&mut self, commit: bool, now: Instant) {
        let Some(edit) = self.editing.take().filter(|_| commit) else {
            return;
        };
        if let Some(i) = edit.marker {
            if let Some(mark) = self.markers.get_mut(i) {
                mark.note = edit.text;
            }
            self.selected = None;
        } else if !edit.text.trim().is_empty() {
            if self.lines.len() == MAX_LINES {
                self.lines.pop_front();
            }
            self.lines.push_back((now, edit.text));
        }
    }

    fn refresh(&mut self, now: Instant) {
        while self
            .lines
            .front()
            .is_some_and(|(when, _)| now.saturating_duration_since(*when) >= DISPLAY)
        {
            self.lines.pop_front();
        }
    }
}

impl App {
    pub(in crate::window) fn comms_allowed(&self) -> bool {
        permitted(
            self.overlay.policy,
            self.frame.observer,
            self.session.host.sim().house_outcome(LOCAL_HOUSE),
        )
    }
    pub(super) fn can_place_beacon(&self) -> bool {
        self.comms_allowed() && self.controls.comms.room(&self.canvas.config.comms)
    }
    pub(super) fn place_beacon(&mut self, camera: &Camera) -> bool {
        self.comms_allowed()
            && self.terrain_index.pick_cell(camera, self.cursor).is_some()
            && self
                .controls
                .comms
                .place(&self.canvas.config.comms, camera.world(self.cursor))
    }

    fn comms_ime(&self, enabled: bool) {
        if let Some(gpu) = &self.gpu {
            gpu.window.set_ime_allowed(enabled);
        }
    }

    pub(in crate::window) fn refresh_comms(&mut self, now: Instant) {
        let allowed = self.comms_allowed();
        let editing = self.controls.comms.editing();
        if !allowed {
            self.controls.comms = Default::default();
            if self.target_mode == Some(TargetMode::Beacon) {
                self.target_mode = None;
            }
        } else {
            self.controls.comms.refresh(now);
        }
        if editing && !allowed {
            self.comms_ime(false);
        }
    }

    pub(in crate::window) fn comms_input(&mut self, event: &WindowEvent) -> bool {
        if let Some(edit) = &mut self.controls.comms.editing {
            let commit = match event {
                WindowEvent::Focused(false) => false,
                WindowEvent::Ime(Ime::Preedit(text, _)) => {
                    edit.preedit.clear();
                    append_text(&mut edit.preedit, text);
                    return true;
                }
                WindowEvent::Ime(Ime::Commit(text)) => {
                    edit.preedit.clear();
                    append_text(&mut edit.text, text);
                    return true;
                }
                WindowEvent::KeyboardInput {
                    event,
                    is_synthetic,
                    ..
                } if event.state == ElementState::Pressed => {
                    if *is_synthetic || !edit.preedit.is_empty() {
                        return true;
                    }
                    match event.physical_key {
                        PhysicalKey::Code(KeyCode::Enter | KeyCode::NumpadEnter)
                            if !event.repeat =>
                        {
                            true
                        }
                        PhysicalKey::Code(KeyCode::Escape) => false,
                        PhysicalKey::Code(KeyCode::Backspace) => {
                            edit.text.pop();
                            return true;
                        }
                        _ => {
                            if !self.control
                                && !self.alt
                                && let Some(chars) = &event.text
                            {
                                append_text(&mut edit.text, chars);
                            }
                            return true;
                        }
                    }
                }
                _ => return false,
            };
            self.controls
                .comms
                .finish(commit && self.comms_allowed(), Instant::now());
            self.comms_ime(false);
            return !matches!(event, WindowEvent::Focused(false));
        }
        let WindowEvent::KeyboardInput {
            event,
            is_synthetic: false,
            ..
        } = event
        else {
            return false;
        };
        if event.state != ElementState::Pressed
            || event.repeat
            || !self.focused
            || self.control
            || self.alt
            || self.canvas.modal()
            || self.input_dialog()
            || self.active_tool()
            || !self.comms_allowed()
        {
            return false;
        }
        match event.physical_key {
            PhysicalKey::Code(KeyCode::Delete) => return self.controls.comms.delete(),
            PhysicalKey::Code(
                KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Backslash | KeyCode::Backspace,
            ) => {}
            _ => return false,
        }
        if !self.controls.comms.begin(
            self.canvas.config.comms.chat,
            event.physical_key != PhysicalKey::Code(KeyCode::Backslash),
        ) {
            return false;
        }
        self.clear_pointer_capture();
        self.controls.type_key = Default::default();
        self.formation_key = None;
        self.comms_ime(true);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_is_local_and_permissions_expire() {
        let active = Some(HouseOutcome::Active);
        assert!(permitted(ClockPolicy::Local, Some(0), active));
        for (policy, observer, outcome) in [
            (ClockPolicy::Local, Some(1), active),
            (ClockPolicy::Local, None, active),
            (ClockPolicy::Local, Some(0), None),
            (ClockPolicy::FrameLocked, Some(0), active),
        ] {
            assert!(!permitted(policy, observer, outcome));
        }
        let now = Instant::now();
        let mut log = Feedback::default();
        assert!(!log.begin(false, false));
        for text in ["discard", "a", "b", "c", "d", "e"] {
            assert!(log.begin(true, false));
            append_text(&mut log.editing.as_mut().unwrap().text, text);
            log.finish(text != "discard", now);
        }
        assert_eq!(log.lines.len(), MAX_LINES);
        assert_eq!(log.lines[0].1, "b");
        log.refresh(now + DISPLAY);
        assert!(log.lines.is_empty());
    }

    #[test]
    fn marker_labels_are_bounded_and_newest_wins_overlap() {
        let now = Instant::now();
        let mut log = Feedback::default();
        let mut cfg = LocalComms::default();
        assert!(!log.place(&cfg, [0., 0.]));
        cfg.beacon_limit = 3;
        for x in [0., 50., 100.] {
            assert!(log.place(&cfg, [x, 0.]));
        }
        assert!(!log.place(&cfg, [140., 0.]));
        cfg.replace_oldest = true;
        assert!(log.place(&cfg, [101., 0.]));
        assert!(!log.select([0., 0.]));
        assert!(log.select([100., 0.]));
        assert_eq!(log.selected, Some(2));
        assert!(log.begin(false, true));
        let edit = log.editing.as_mut().unwrap();
        append_text(&mut edit.text, "塔\n\t");
        append_text(&mut edit.text, &"😃".repeat(200));
        assert!(!log.place(&cfg, [10., 10.]));
        log.finish(true, now);
        assert_eq!(log.markers[2].note.encode_utf16().count(), 127);
        assert_eq!(log.markers[2].note.chars().nth(1), Some('😃'));
        assert!(log.lines.is_empty());
        assert!(log.select([101., 0.]) && log.delete());
        assert!(log.select([100., 0.]));
        assert_eq!(log.selected, Some(1));
        assert!(log.markers[1].note.is_empty());
    }
}
