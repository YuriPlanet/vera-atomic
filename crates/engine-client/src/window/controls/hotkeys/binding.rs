// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! A physical release is matched to its press, even after a layout/modifier change.
//! Printable letters use the logical key, so the configured letter follows the layout.
use super::Action;
use std::fmt::{self, Display, Formatter};
use winit::event::MouseButton;
use winit::keyboard::{Key, KeyCode};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Trigger {
    Code(KeyCode),
    Button(MouseButton),
    Wheel(bool),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Binding {
    pub trigger: Trigger,
    pub mods: Mods,
}

use KeyCode::*;
const LETTERS: [KeyCode; 26] = [
    KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO, KeyP,
    KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
];

macro_rules! named_keys {
    ($($code:ident),* $(,)?) => {&[$((stringify!($code), Trigger::Code($code)),)*]};
}
// Text editing and modal navigation consume their keys before battlefield dispatch.
const KEYS: &[(&str, Trigger)] = named_keys![
    Digit0,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    Space,
    Tab,
    Pause,
    Enter,
    NumpadEnter,
    Backslash,
    Backspace,
    Delete,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    BracketLeft,
    BracketRight,
    Backquote,
    Comma,
    Equal,
    Minus,
    Period,
    Quote,
    Semicolon,
    Slash,
    Home,
    End,
    Insert,
    NumpadAdd,
    NumpadSubtract,
    NumpadDivide,
    NumpadMultiply,
    NumpadDecimal,
    F1,
    F2,
    F3,
    F4,
    F6,
    F7,
    F8,
    F10,
    F11,
    F12,
    F13,
    F14,
    F15,
    F16,
    F17,
    F18,
    F19,
    F20,
    F21,
    F22,
    F23,
    F24
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReservedKey {
    System,
    Escape,
    Help,
    Inspector,
    PathOverlay,
    Reload,
    Report,
}

impl Mods {
    /// The editor, INI validator and window must agree on the exact reserved combinations.
    pub(crate) fn reserved(self, code: KeyCode) -> Option<ReservedKey> {
        Some(match code {
            Tab | F4 | Space if self.alt => ReservedKey::System,
            Escape => ReservedKey::Escape,
            Delete if self.ctrl && self.alt => ReservedKey::System,
            F1 if self.alt => ReservedKey::Help,
            F3 if self.alt => ReservedKey::Inspector,
            F4 if self.shift => ReservedKey::PathOverlay,
            F5 => ReservedKey::Reload,
            F9 => ReservedKey::Report,
            _ => return None,
        })
    }
}
const BUTTONS: &[(&str, Trigger)] = &[
    ("Num0", Trigger::Code(Numpad0)),
    ("Num1", Trigger::Code(Numpad1)),
    ("Num2", Trigger::Code(Numpad2)),
    ("Num3", Trigger::Code(Numpad3)),
    ("Num4", Trigger::Code(Numpad4)),
    ("Num5", Trigger::Code(Numpad5)),
    ("Num6", Trigger::Code(Numpad6)),
    ("Num7", Trigger::Code(Numpad7)),
    ("Num8", Trigger::Code(Numpad8)),
    ("Num9", Trigger::Code(Numpad9)),
    ("MouseLeft", Trigger::Button(MouseButton::Left)),
    ("MouseRight", Trigger::Button(MouseButton::Right)),
    ("MouseMiddle", Trigger::Button(MouseButton::Middle)),
    ("MouseBack", Trigger::Button(MouseButton::Back)),
    ("MouseForward", Trigger::Button(MouseButton::Forward)),
    ("WheelUp", Trigger::Wheel(true)),
    ("WheelDown", Trigger::Wheel(false)),
];

fn named() -> impl Iterator<Item = (&'static str, Trigger)> {
    KEYS.iter().chain(BUTTONS).copied()
}

impl Trigger {
    fn letter(name: &str) -> Option<Self> {
        match name.as_bytes() {
            [b] if b.is_ascii_alphabetic() => Some(Self::Code(
                LETTERS[(b.to_ascii_uppercase() - b'A') as usize],
            )),
            _ => None,
        }
    }

    pub(crate) fn keyboard(code: KeyCode, logical: &Key) -> Option<Self> {
        if LETTERS.contains(&code) {
            if let Key::Character(s) = logical
                && let Some(letter) = Self::letter(s)
            {
                return Some(letter);
            }
            return Some(Self::Code(code));
        }
        named().find_map(|(_, k)| (k == Self::Code(code)).then_some(k))
    }
}

impl Binding {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        let mut parts = value.split('+').map(str::trim);
        let key = parts.next_back()?;
        let trigger = Trigger::letter(key).or_else(|| {
            named().find_map(|(name, k)| key.eq_ignore_ascii_case(name).then_some(k))
        })?;
        let mut mods = Mods::default();
        for part in parts {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" if !mods.ctrl => mods.ctrl = true,
                "shift" if !mods.shift => mods.shift = true,
                "alt" if !mods.alt => mods.alt = true,
                _ => return None,
            }
        }
        Some(Self { trigger, mods })
    }
    pub(super) fn valid_for(self, action: Action) -> bool {
        let held = matches!(
            action,
            Action::Scroll | Action::SelectOrder | Action::FormationLine | Action::SelectType
        );
        (!held || !matches!(self.trigger, Trigger::Wheel(_)))
            && !matches!(self.trigger, Trigger::Code(code) if self.mods.reserved(code).is_some())
            && !matches!(self.trigger, Trigger::Button(MouseButton::Other(_)))
    }
}

impl Display for Binding {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if self.mods.ctrl {
            f.write_str("Ctrl+")?;
        }
        if self.mods.shift {
            f.write_str("Shift+")?;
        }
        if self.mods.alt {
            f.write_str("Alt+")?;
        }
        if let Trigger::Code(code) = self.trigger
            && let Some(i) = LETTERS.iter().position(|k| *k == code)
        {
            return write!(f, "{}", char::from(b'A' + i as u8));
        }
        f.write_str(
            named()
                .find_map(|(n, k)| (self.trigger == k).then_some(n))
                .unwrap_or("-"),
        )
    }
}
