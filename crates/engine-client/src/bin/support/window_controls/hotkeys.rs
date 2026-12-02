// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Local presentation-only key bindings; never part of simulation or recordings.
use engine_schema::ini_text;
use std::{
    io::{self, Read},
    path::Path,
};
use winit::keyboard::{Key, KeyCode};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Action {
    Stop,
    Guard,
    Deploy,
    Repair,
    Sell,
    Route,
    Structure,
    Defense,
    Infantry,
    Unit,
}

const ACTIONS: [(Action, &str, char); 10] = [
    (Action::Stop, "Stop", 'S'),
    (Action::Guard, "Guard", 'G'),
    (Action::Deploy, "Deploy", 'D'),
    (Action::Repair, "Repair", 'K'),
    (Action::Sell, "Sell", 'L'),
    (Action::Route, "Route", 'Z'),
    (Action::Structure, "Structure", 'Q'),
    (Action::Defense, "Defense", 'W'),
    (Action::Infantry, "Infantry", 'E'),
    (Action::Unit, "Unit", 'R'),
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WindowKey {
    Action(Action),
    Group(usize),
    Escape,
    Enter,
    Up,
    Down,
    Left,
    Right,
}

pub struct Hotkeys {
    bindings: [char; ACTIONS.len()],
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            bindings: ACTIONS.map(|(_, _, key)| key),
        }
    }
}

impl Hotkeys {
    pub fn read(path: &Path) -> io::Result<Self> {
        let mut text = String::new();
        std::fs::File::open(path)?
            .take(65_537)
            .read_to_string(&mut text)?;
        if text.len() > 65_536 {
            return Err(io::Error::other("hotkeys INI exceeds 65536 bytes"));
        }
        Self::parse(&text)
    }

    fn parse(text: &str) -> io::Result<Self> {
        let mut result = Self::default();
        let mut seen = [false; ACTIONS.len()];
        let mut section = false;
        for line in ini_text::lines(text.trim_start_matches('\u{feff}')) {
            if line.content.is_empty() {
                continue;
            }
            if line.content.starts_with('[') {
                if section
                    || line
                        .section()
                        .is_none_or(|s| !s.trim().eq_ignore_ascii_case("Hotkeys"))
                {
                    return Err(io::Error::other(format!(
                        "hotkeys line {}: expected one [Hotkeys] section",
                        line.number
                    )));
                }
                section = true;
                continue;
            }
            if !section {
                return Err(io::Error::other(format!(
                    "hotkeys line {}: field outside section",
                    line.number
                )));
            }
            let (name, value) = line.pair().ok_or_else(|| {
                io::Error::other(format!(
                    "hotkeys line {}: expected Action=Letter",
                    line.number
                ))
            })?;
            let index = ACTIONS
                .iter()
                .position(|(_, action, _)| action.eq_ignore_ascii_case(name.trim()))
                .ok_or_else(|| {
                    io::Error::other(format!(
                        "hotkeys line {}: unknown action {}",
                        line.number,
                        name.trim()
                    ))
                })?;
            if seen[index] {
                return Err(io::Error::other(format!(
                    "hotkeys line {}: duplicate action {}",
                    line.number,
                    name.trim()
                )));
            }
            let value = value.trim().as_bytes();
            if value.len() != 1 || !value[0].is_ascii_alphabetic() {
                return Err(io::Error::other(format!(
                    "hotkeys line {}: key must be one ASCII letter",
                    line.number
                )));
            }
            seen[index] = true;
            result.bindings[index] = char::from(value[0].to_ascii_uppercase());
        }
        if !section {
            return Err(io::Error::other("hotkeys INI requires [Hotkeys]"));
        }
        for index in 0..result.bindings.len() {
            if result.bindings[..index].contains(&result.bindings[index]) {
                return Err(io::Error::other(format!(
                    "hotkeys conflict: {}",
                    result.bindings[index]
                )));
            }
        }
        Ok(result)
    }

    pub(super) fn letter(&self, action: Action) -> char {
        let index = ACTIONS
            .iter()
            .position(|entry| entry.0 == action)
            .expect("known action");
        self.bindings[index]
    }

    pub(crate) fn resolve(&self, physical: KeyCode, logical: &Key) -> Option<WindowKey> {
        let group = match physical {
            KeyCode::Digit1 => Some(0),
            KeyCode::Digit2 => Some(1),
            KeyCode::Digit3 => Some(2),
            KeyCode::Digit4 => Some(3),
            KeyCode::Digit5 => Some(4),
            KeyCode::Digit6 => Some(5),
            KeyCode::Digit7 => Some(6),
            KeyCode::Digit8 => Some(7),
            KeyCode::Digit9 => Some(8),
            KeyCode::Digit0 => Some(9),
            _ => None,
        };
        if let Some(group) = group {
            return Some(WindowKey::Group(group));
        }
        match physical {
            KeyCode::Escape => return Some(WindowKey::Escape),
            KeyCode::Enter => return Some(WindowKey::Enter),
            KeyCode::ArrowUp => return Some(WindowKey::Up),
            KeyCode::ArrowDown => return Some(WindowKey::Down),
            KeyCode::ArrowLeft => return Some(WindowKey::Left),
            KeyCode::ArrowRight => return Some(WindowKey::Right),
            _ => {}
        }
        let Key::Character(text) = logical else {
            return None;
        };
        let bytes = text.as_bytes();
        if bytes.len() != 1 || !bytes[0].is_ascii_alphabetic() {
            return None;
        }
        let key = char::from(bytes[0].to_ascii_uppercase());
        self.bindings
            .iter()
            .position(|&binding| binding == key)
            .map(|i| WindowKey::Action(ACTIONS[i].0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn binding_overrides_are_strict_and_do_not_touch_physical_groups() {
        let keys = Hotkeys::parse("\u{feff}[Hotkeys]\r\nStop=X\r\nGuard=S\r\n").unwrap();
        assert_eq!(
            keys.resolve(KeyCode::KeyQ, &Key::Character("x".into())),
            Some(WindowKey::Action(Action::Stop))
        );
        assert_eq!(
            keys.resolve(KeyCode::Digit1, &Key::Character("!".into())),
            Some(WindowKey::Group(0))
        );
        assert_eq!(
            keys.resolve(KeyCode::KeyS, &Key::Character("q".into())),
            Some(WindowKey::Action(Action::Structure))
        );
        assert_eq!(
            keys.resolve(KeyCode::Space, &Key::Character("?".into())),
            None
        );
        for bad in [
            "",
            "Stop=X",
            "[Hotkeys]\nStop=F1",
            "[Hotkeys]\nStop=1",
            "[Hotkeys]\nStop=G",
            "[Hotkeys]\nStop=X\nStop=Y",
            "[Hotkeys]\nUnknown=X",
            "[Hotkeys]\n[Hotkeys]",
        ] {
            assert!(Hotkeys::parse(bad).is_err(), "{bad}");
        }
    }
}
