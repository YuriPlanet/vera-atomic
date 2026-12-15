// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Local presentation-only key bindings; never part of simulation or recordings.
use crate::ini;
use std::io;
use winit::keyboard::{Key, KeyCode};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Action {
    Stop,
    Scatter,
    Cheer,
    Guard,
    Deploy,
    Repair,
    Sell,
    Route,
    Structure,
    Defense,
    Infantry,
    Unit,
    SelectType,
    Home,
    Event,
    FormationLine,
    FormationLock,
    NextUnit,
    PreviousUnit,
    Combat,
    Rank,
    Health,
    Follow,
    AttackMove,
}

impl Action {
    /// Persistent pointer tools share the same binding for keys and canvas buttons.
    pub(crate) fn tool(self) -> Option<crate::sidebar::TacticalAbility> {
        use crate::sidebar::TacticalAbility;
        match self {
            Self::Repair => Some(TacticalAbility::Repair),
            Self::Sell => Some(TacticalAbility::Sell),
            _ => None,
        }
    }
}

const ACTIONS: [(Action, &str, char); 24] = [
    (Action::Stop, "Stop", 'S'),
    (Action::Scatter, "Scatter", 'X'),
    (Action::Cheer, "Cheer", 'C'),
    (Action::Guard, "Guard", 'G'),
    (Action::Deploy, "Deploy", 'D'),
    (Action::Repair, "Repair", 'K'),
    (Action::Sell, "Sell", 'L'),
    (Action::Route, "Route", 'Z'),
    (Action::Structure, "Structure", 'Q'),
    (Action::Defense, "Defense", 'W'),
    (Action::Infantry, "Infantry", 'E'),
    (Action::Unit, "Unit", 'R'),
    (Action::SelectType, "SelectType", 'T'),
    (Action::Home, "Home", 'H'),
    (Action::Event, "Event", ' '),
    (Action::FormationLine, "FormationLine", 'F'),
    (Action::FormationLock, "FormationLock", 'O'),
    (Action::NextUnit, "NextUnit", 'M'),
    (Action::PreviousUnit, "PreviousUnit", 'N'),
    (Action::Combat, "Combat", 'P'),
    (Action::Rank, "Rank", 'Y'),
    (Action::Health, "Health", 'U'),
    (Action::Follow, "Follow", 'V'),
    (Action::AttackMove, "AttackMove", 'A'),
];

/// Resolve a presentation command; held-only bindings are not click actions.
pub(crate) fn action_named(name: &str) -> Option<Action> {
    ACTIONS.iter().find_map(|(action, key, _)| {
        (*action != Action::FormationLine && key.eq_ignore_ascii_case(name)).then_some(*action)
    })
}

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

/// Resolve a clickable command using the same group indices as digit keys.
pub(crate) fn command_named(name: &str) -> Option<WindowKey> {
    if let Some(action) = action_named(name) {
        return Some(WindowKey::Action(action));
    }
    let (prefix, digit) = name.split_at_checked(5)?;
    if !prefix.eq_ignore_ascii_case("Group") || digit.len() != 1 {
        return None;
    }
    let value = digit.as_bytes()[0];
    value.is_ascii_digit().then(|| {
        WindowKey::Group(if value == b'0' {
            9
        } else {
            usize::from(value - b'1')
        })
    })
}

#[path = "hotkeys_editor.rs"]
mod editor;
pub struct Hotkeys {
    defaults: Option<[Option<char>; ACTIONS.len()]>,
    editor: Option<editor::Draft>,
    bindings: [Option<char>; ACTIONS.len()],
    edge_scroll: bool,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            defaults: None,
            editor: None,
            bindings: ACTIONS.map(|(_, _, key)| Some(key)),
            edge_scroll: false,
        }
    }
}

impl Hotkeys {
    pub(crate) const MAX_BYTES: usize = 65_536;

    pub(crate) fn parse(source: &str, text: &str) -> io::Result<Self> {
        let invalid = |line, message: &str| {
            io::Error::other(ini::diagnostic(source, "Hotkeys", line, message))
        };
        if text.len() > Self::MAX_BYTES {
            return Err(invalid(0, "hotkeys INI exceeds 65536 bytes"));
        }
        let mut result = Self::default();
        let mut binding_lines = [0; ACTIONS.len()];
        let mut section_line = 0;
        let mut edge_line = 0;
        for line in ini::lines(text) {
            if line.content.starts_with('[') {
                if section_line != 0
                    || line
                        .section()
                        .is_none_or(|s| !s.trim().eq_ignore_ascii_case("Hotkeys"))
                {
                    return Err(invalid(line.number, "expected one [Hotkeys] section"));
                }
                section_line = line.number;
                continue;
            }
            if section_line == 0 {
                return Err(invalid(line.number, "field outside section"));
            }
            let (name, value) = line
                .pair()
                .ok_or_else(|| invalid(line.number, "expected Action=Letter"))?;
            if name.trim().eq_ignore_ascii_case("EdgeScroll") {
                if edge_line != 0 {
                    return Err(invalid(line.number, "duplicate EdgeScroll"));
                }
                edge_line = line.number;
                result.edge_scroll = match value.trim().to_ascii_lowercase().as_str() {
                    "true" | "yes" | "1" => true,
                    "false" | "no" | "0" => false,
                    _ => return Err(invalid(line.number, "EdgeScroll must be true or false")),
                };
                continue;
            }
            let index = ACTIONS
                .iter()
                .position(|(_, action, _)| action.eq_ignore_ascii_case(name.trim()))
                .ok_or_else(|| invalid(line.number, &format!("unknown action {}", name.trim())))?;
            if binding_lines[index] != 0 {
                return Err(invalid(
                    line.number,
                    &format!("duplicate action {}", name.trim()),
                ));
            }
            let value = value.trim().as_bytes();
            let key = if value.eq_ignore_ascii_case(b"Space") {
                ' '
            } else if value.len() == 1 && value[0].is_ascii_alphabetic() {
                char::from(value[0].to_ascii_uppercase())
            } else {
                return Err(invalid(
                    line.number,
                    "key must be one ASCII letter or Space",
                ));
            };
            binding_lines[index] = line.number;
            result.bindings[index] = Some(key);
        }
        if section_line == 0 {
            return Err(invalid(0, "hotkeys INI requires [Hotkeys]"));
        }
        for index in 0..result.bindings.len() {
            let Some(key) = result.bindings[index] else {
                continue;
            };
            if let Some(first) = result.bindings[..index]
                .iter()
                .position(|&binding| binding == Some(key))
            {
                return Err(invalid(
                    binding_lines[first].max(binding_lines[index]),
                    &format!("hotkeys conflict: {key}"),
                ));
            }
        }
        Ok(result)
    }

    pub(crate) fn binding(&self, action: Action) -> Option<char> {
        let index = ACTIONS
            .iter()
            .position(|entry| entry.0 == action)
            .expect("known action");
        self.bindings[index]
    }

    pub(super) fn letter(&self, action: Action) -> char {
        self.binding(action).expect("displayed shortcut is bound")
    }

    pub(crate) fn edge_scroll(&self) -> bool {
        self.edge_scroll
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
            KeyCode::Space => {
                return self
                    .bindings
                    .iter()
                    .position(|&key| key == Some(' '))
                    .map(|i| WindowKey::Action(ACTIONS[i].0));
            }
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
            .position(|&binding| binding == Some(key))
            .map(|i| WindowKey::Action(ACTIONS[i].0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formation_defaults_reject_conflicts_unless_explicitly_rebound() {
        let resolve = |keys: &Hotkeys, character: &str| {
            keys.resolve(KeyCode::KeyA, &Key::Character(character.into()))
        };
        let defaults = Hotkeys::parse("default.ini", "[Hotkeys]\n").unwrap();
        assert_eq!(
            resolve(&defaults, "f"),
            Some(WindowKey::Action(Action::FormationLine))
        );
        assert_eq!(
            resolve(&defaults, "O"),
            Some(WindowKey::Action(Action::FormationLock))
        );
        assert_eq!(action_named("formationline"), None);
        assert_eq!(action_named("FormationLock"), Some(Action::FormationLock));

        assert!(Hotkeys::parse("conflict", "[Hotkeys]\nStop=F\nGuard=O").is_err());
        let custom = Hotkeys::parse(
            "custom.ini",
            "[Hotkeys]\nStop=F\nGuard=O\nFormationLine=J\nFormationLock=I\n",
        )
        .unwrap();
        assert_eq!(resolve(&custom, "f"), Some(WindowKey::Action(Action::Stop)));
        assert_eq!(
            resolve(&custom, "o"),
            Some(WindowKey::Action(Action::Guard))
        );
        assert_eq!(
            resolve(&custom, "j"),
            Some(WindowKey::Action(Action::FormationLine))
        );
        assert_eq!(
            resolve(&custom, "i"),
            Some(WindowKey::Action(Action::FormationLock))
        );
        assert_eq!(custom.binding(Action::FormationLine), Some('J'));
        assert_eq!(custom.binding(Action::FormationLock), Some('I'));

        for ini in [
            "[Hotkeys]\nStop=F\nFormationLine=F\n",
            "[Hotkeys]\nGuard=O\nFormationLock=O\n",
            "[Hotkeys]\nFormationLine=J\nFormationLock=J\n",
            "[Hotkeys]\nFormationLine=S\n",
        ] {
            assert!(Hotkeys::parse("conflict.ini", ini).is_err(), "{ini}");
        }
    }

    #[test]
    fn binding_overrides_are_strict_and_do_not_touch_physical_groups() {
        assert_eq!(
            Hotkeys::default().resolve(KeyCode::KeyX, &Key::Character("x".into())),
            Some(WindowKey::Action(Action::Scatter))
        );
        let keys = Hotkeys::parse(
            "keys.ini",
            "\u{feff}[Hotkeys]\r\nStop=Y\r\nRank=G\r\nGuard=S\r\n",
        )
        .unwrap();
        assert_eq!(
            keys.resolve(KeyCode::KeyQ, &Key::Character("y".into())),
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
            Some(WindowKey::Action(Action::Event))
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
            assert!(Hotkeys::parse("keys.ini", bad).is_err(), "{bad}");
        }
        let Err(conflict) = Hotkeys::parse("edited.keys.ini", "[Hotkeys]\r\nStop=G\r\n") else {
            panic!("conflicting binding accepted");
        };
        assert_eq!(
            conflict.to_string(),
            "edited.keys.ini:2 [Hotkeys]: hotkeys conflict: G"
        );
    }

    #[test]
    fn navigation_and_edge_scrolling_can_be_overridden_without_conflicts() {
        let keys = Hotkeys::parse(
            "keys.ini",
            "[Hotkeys]\nEvent=V\nFollow=T\nHome=Space\nSelectType=H\nEdgeScroll=yes\n",
        )
        .unwrap();
        assert!(keys.edge_scroll());
        assert_eq!(
            keys.resolve(KeyCode::Space, &Key::Character(" ".into())),
            Some(WindowKey::Action(Action::Home))
        );
        assert_eq!(
            keys.resolve(KeyCode::KeyV, &Key::Character("v".into())),
            Some(WindowKey::Action(Action::Event))
        );
        assert!(!Hotkeys::default().edge_scroll());
        assert!(Hotkeys::parse("keys.ini", "[Hotkeys]\nEdgeScroll=maybe").is_err());
        assert!(
            Hotkeys::parse("keys.ini", "[Hotkeys]\nEdgeScroll=true\nEdgeScroll=false").is_err()
        );
    }
}
