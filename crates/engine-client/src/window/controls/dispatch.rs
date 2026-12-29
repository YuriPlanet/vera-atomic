// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Bind a physical press once. Its release still belongs to the same device and
//! surface after modifier changes, mouse travel, or a second action in between.
use super::*;
use crate::ui_canvas::{Widget, layout::contains};
use std::time::Instant;
use winit::event::{ElementState, MouseButton};

#[derive(Clone, Copy, Debug)]
pub(in crate::window) struct Pointer {
    source: Trigger,
    action: Option<Action>,
    start: [f32; 2],
    scroll: bool,
    dragged: bool,
    radar: bool,
}

impl Pointer {
    pub(in crate::window) fn sample(&mut self, point: [f32; 2]) {
        self.dragged |= is_drag(self.start, point);
    }
    pub(super) fn scrolling(&self) -> bool {
        self.scroll && self.dragged
    }
    pub(in crate::window) fn scroll_vector(&self, point: [f32; 2]) -> Option<[f32; 2]> {
        (self.scroll && self.dragged && is_drag(self.start, point))
            .then(|| [point[0] - self.start[0], point[1] - self.start[1]])
    }
}

impl crate::window::App {
    pub(in crate::window) fn mods(&self) -> Mods {
        Mods {
            ctrl: self.control,
            shift: self.shift,
            alt: self.alt,
        }
    }
    pub(in crate::window) fn action_for(&self, trigger: Trigger) -> Option<Action> {
        self.hotkeys.lookup(Binding {
            trigger,
            mods: self.mods(),
        })
    }
    pub(super) fn pointer_chord(&self) -> Option<Chord> {
        if let Some(press) = self.controls.pointer {
            return press.action.and_then(Action::chord);
        }
        // Only advertise a chord on the ordinary order button before a press.
        // Separate (e.g. side) buttons take over feedback while held.
        let primary = self.hotkeys.binding(Action::SelectOrder)?;
        self.action_for(primary.trigger).and_then(Action::chord)
    }

    fn emit(&mut self, action: Action, source: Trigger, amount: f32) {
        match action {
            Action::SelectType => self.controls.type_key.press(source, Instant::now()),
            Action::FormationLine => self.formation_key = Some(source),
            Action::ZoomIn | Action::ZoomOut => {
                if self.over_field() {
                    self.queue_zoom(if action == Action::ZoomIn {
                        amount
                    } else {
                        -amount
                    });
                }
            }
            Action::Group(i, action) => self.group_key(i, Some(action)),
            Action::EditKeys => {
                self.clear_pointer_capture();
                self.hotkeys.edit();
            }
            Action::Diplomacy => self.toggle_diplomacy(),
            Action::Cancel => self.release_right(false),
            _ => self.key(action.key()),
        }
    }
    fn release_held(&mut self, source: Trigger) {
        if self.controls.type_key.release(source, Instant::now())
            && !self.canvas.modal()
            && !self.canvas.presented_modal()
            && self.display_camera.is_some()
        {
            self.key(WindowKey::Action(Action::SelectType));
        }
        if self.formation_key == Some(source) {
            self.formation_key = None;
        }
    }

    fn over_field(&self) -> bool {
        self.canvas.presented_hit(self.cursor).is_none()
            && self
                .canvas
                .presented_layout()
                .is_some_and(|layout| contains(layout.tactical, self.cursor))
    }

    /// HUD buttons keep their local left/right meanings. The radar shares the
    /// battlefield mapping. Both use the same presented layout and capture.
    pub(in crate::window) fn device_input(
        &mut self,
        source: Trigger,
        key: Trigger,
        state: ElementState,
        amount: f32,
        mut canvas: impl FnMut(&mut Self, MouseButton, ElementState) -> bool,
    ) {
        let down = state == ElementState::Pressed;
        if !self.focused || self.canvas.presented_budget_exceeded() {
            self.clear_pointer_capture();
            return;
        }
        let action = self.action_for(key);
        if self.input_dialog() {
            // Opening a dialog already released battlefield capture. A key-up
            // must not invalidate its displayed buttons or a held popup click.
            if self.controls.diplomacy && down && action == Some(Action::Diplomacy) {
                self.toggle_diplomacy();
            }
            return;
        }
        if !down {
            self.release_held(source);
        }
        let hit = self.canvas.presented_hit(self.cursor);
        let radar = hit
            .and_then(|id| self.canvas.config.node(id))
            .is_some_and(|node| matches!(node.widget, Widget::Minimap(_)));
        if self.session.host.spectating() {
            if self
                .controls
                .pointer
                .is_some_and(|p| p.source == source && !p.radar)
            {
                if !down {
                    self.controls.pointer = None;
                }
                return;
            }
            if !(radar || !down && self.dragging_minimap) {
                if down && self.display_camera.is_some() {
                    if let Some(
                        a @ (Action::PanLeft
                        | Action::PanRight
                        | Action::PanUp
                        | Action::PanDown
                        | Action::ZoomIn
                        | Action::ZoomOut
                        | Action::View(_)
                        | Action::SetView(_)
                        | Action::Faster
                        | Action::Slower
                        | Action::TogglePause
                        | Action::ToggleFxMute
                        | Action::ToggleEvaMute),
                    ) = action
                    {
                        self.emit(a, source, amount);
                    } else if self.over_field()
                        && self
                            .hotkeys
                            .binding(Action::Scroll)
                            .is_some_and(|b| b.trigger == key && b.mods == self.mods())
                    {
                        self.controls.pointer = Some(Pointer {
                            source,
                            action: None,
                            start: self.cursor,
                            scroll: true,
                            dragged: false,
                            radar: false,
                        });
                    }
                }
                return;
            }
            if !matches!(source, Trigger::Button(_)) {
                return;
            }
        }
        let modal = self.canvas.modal() || self.canvas.presented_modal();
        if let Trigger::Button(button) = source
            && self.controls.pointer.is_none()
            && (modal || self.canvas.capture.is_some() || (hit.is_some() && !radar))
        {
            canvas(self, button, state);
            return;
        }
        if modal {
            // Permit only menu operations. A closing menu keeps capture until its last frame retires.
            if down
                && self.canvas.modal()
                && matches!(source, Trigger::Code(_))
                && let Some(
                    a @ (Action::EditKeys
                    | Action::Slower
                    | Action::Faster
                    | Action::ToggleFxMute
                    | Action::ToggleEvaMute),
                ) = action
            {
                self.emit(a, source, amount);
            }
            return;
        }
        if self.display_camera.is_none() {
            return;
        }
        if down {
            let scroll = self.hotkeys.binding(Action::Scroll).is_some_and(|binding| {
                binding.trigger == key
                    && (binding.mods == self.mods()
                        || (binding.mods == Mods::default()
                            && matches!(action, None | Some(Action::Cancel))))
            });
            if matches!(source, Trigger::Wheel(_)) && action == Some(Action::Cancel) {
                if self.controls.pointer.is_none() && self.over_field() {
                    self.release_right(false);
                }
                return;
            }
            let pointer = action.is_some_and(|a| {
                matches!(a, Action::SelectOrder | Action::Cancel) || a.chord().is_some()
            });
            if !pointer && !scroll {
                if let Some(action) = action {
                    self.emit(action, source, amount);
                }
                return;
            }
            if self.controls.pointer.is_some()
                || self.canvas.capture.is_some()
                || self.world_pressed.is_some()
                || (!radar && !self.over_field())
            {
                return;
            }
            if radar && !pointer {
                return;
            }
            self.controls.pointer = Some(Pointer {
                source,
                action,
                start: self.cursor,
                scroll: scroll && !radar,
                dragged: false,
                radar,
            });
        }
        let Some(press) = self.controls.pointer.filter(|p| p.source == source) else {
            return;
        };
        if !press.radar && (press.scroll || press.action == Some(Action::Cancel)) {
            if !down {
                self.controls.pointer = None;
                let dragged = press.dragged || is_drag(press.start, self.cursor);
                if let Some(action) = press.action
                    && self.over_field()
                {
                    if action == Action::Cancel {
                        self.release_right(dragged);
                    } else if !dragged {
                        self.emit(action, source, amount);
                    }
                }
            }
            return;
        }
        let button = if press.action == Some(Action::Cancel) {
            MouseButton::Right
        } else {
            MouseButton::Left
        };
        if !canvas(self, button, state) && !press.radar {
            self.world_select(state);
        }
        if !down {
            self.controls.pointer = None;
        }
        // Instant wheel actions have no physical release event.
        if down && matches!(source, Trigger::Wheel(_)) {
            if !canvas(self, button, ElementState::Released) && !press.radar {
                self.world_select(ElementState::Released);
            }
            self.controls.pointer = None;
        }
    }
}
