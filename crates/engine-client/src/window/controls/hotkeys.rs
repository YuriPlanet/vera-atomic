// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Local presentation-only key bindings; never part of simulation or recordings.
use crate::ini;
use crate::sidebar::{TacticalAbility, ToolName};
use std::io;
use winit::keyboard::{Key, KeyCode};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Action {
    Stop,
    Scatter,
    Cheer,
    Guard,
    Deploy,
    Tool(ToolName),
    Select(ToolName),
    Rail(Option<u8>),
    Beacon,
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
    fn optional(self) -> bool {
        matches!(self, Self::Rail(_) | Self::Beacon | Self::Select(_))
    }
    /// Persistent pointer tools share the same binding for keys and canvas buttons.
    pub(crate) fn tool(self) -> Option<TacticalAbility> {
        match self {
            Self::Tool(name) => Some(TacticalAbility::PickSelf(name)),
            _ => None,
        }
    }
}

/// Optional positional bindings are never implicitly assigned. Numpad digits
/// are distinct from the physical digit row reserved for control groups.
fn optional_action(name: &str) -> Option<Action> {
    if let Some(id) = name.strip_prefix("Select.") {
        return ToolName::new(id).map(Action::Select);
    }
    if name == "Beacon" {
        return Some(Action::Beacon);
    }
    if name == "ToggleRail" {
        return Some(Action::Rail(None));
    }
    let n = name.strip_prefix("Rail")?.parse::<u8>().ok()?;
    (1..=10).contains(&n).then(|| Action::Rail(Some(n - 1)))
}

fn pad_digit(code: KeyCode) -> Option<char> {
    use KeyCode::*;
    let codes = [
        Numpad0, Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7, Numpad8, Numpad9,
    ];
    codes
        .iter()
        .position(|c| *c == code)
        .map(|i| char::from(b'0' + i as u8))
}

pub(crate) fn shortcut(key: char) -> String {
    match key {
        ' ' => "Space".into(),
        '0'..='9' => format!("Num{key}"),
        _ => key.to_string(),
    }
}

const ACTIONS: [(Action, &str, char); 22] = [
    (Action::Stop, "Stop", 'S'),
    (Action::Scatter, "Scatter", 'X'),
    (Action::Cheer, "Cheer", 'C'),
    (Action::Guard, "Guard", 'G'),
    (Action::Deploy, "Deploy", 'D'),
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
    if let Some(action @ (Action::Select(_) | Action::Beacon)) = optional_action(name) {
        return Some(action);
    }
    if let Some(name) = name.strip_prefix("Tool.") {
        return ToolName::new(name).map(Action::Tool);
    }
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
    actions: Vec<(Action, String)>,
    defaults: Option<Vec<Option<char>>>,
    editor: Option<editor::Draft>,
    bindings: Vec<Option<char>>,
    edge_scroll: bool,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            defaults: None,
            editor: None,
            actions: ACTIONS.iter().map(|&(a, s, _)| (a, s.to_owned())).collect(),
            bindings: ACTIONS.iter().map(|&(_, _, key)| Some(key)).collect(),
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
        let mut binding_lines = vec![0; ACTIONS.len()];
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
            let name = name.trim();
            let optional = optional_action(name);
            let index = if let Some(action) = optional {
                if matches!(action, Action::Select(_))
                    && result.selectors().count() >= crate::sidebar::MAX_SELECTORS
                {
                    return Err(invalid(line.number, "too many screen selectors"));
                }
                if result.actions.iter().any(|(a, _)| *a == action) {
                    return Err(invalid(line.number, &format!("duplicate action {name}")));
                }
                result.actions.push((action, name.to_owned()));
                result.bindings.push(None);
                binding_lines.push(0);
                if value.trim().eq_ignore_ascii_case("Unbound") {
                    continue;
                }
                result.bindings.len() - 1
            } else if let Some(raw) = name.strip_prefix("Tool.") {
                let key =
                    ToolName::new(raw).ok_or_else(|| invalid(line.number, "invalid tool name"))?;
                if result.actions.iter().any(|(a, _)| *a == Action::Tool(key)) {
                    return Err(invalid(line.number, &format!("duplicate action {name}")));
                }
                if result.actions.iter().filter(|(a, _)| !a.optional()).count()
                    > (b'A'..=b'Z').len()
                {
                    return Err(invalid(line.number, "no more available hotkeys"));
                }
                result.actions.push((Action::Tool(key), name.to_owned()));
                result.bindings.push(None);
                binding_lines.push(0);
                result.bindings.len() - 1
            } else {
                ACTIONS
                    .iter()
                    .position(|(_, action, _)| action.eq_ignore_ascii_case(name))
                    .ok_or_else(|| invalid(line.number, &format!("unknown action {name}")))?
            };
            if binding_lines[index] != 0 {
                return Err(invalid(
                    line.number,
                    &format!("duplicate action {}", name.trim()),
                ));
            }
            let value = value.trim().as_bytes();
            let key = if optional.is_some()
                && value.len() == 4
                && value[..3].eq_ignore_ascii_case(b"Num")
                && value[3].is_ascii_digit()
            {
                char::from(value[3])
            } else if value.eq_ignore_ascii_case(b"Space") {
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
        self.actions
            .iter()
            .position(|entry| entry.0 == action)
            .and_then(|i| self.bindings[i])
    }

    pub(super) fn letter(&self, action: Action) -> char {
        self.binding(action).expect("displayed shortcut is bound")
    }

    pub(crate) fn selectors(&self) -> impl Iterator<Item = ToolName> + '_ {
        self.actions.iter().filter_map(|(a, _)| match a {
            Action::Select(name) => Some(*name),
            _ => None,
        })
    }

    pub(crate) fn tools(&self) -> impl Iterator<Item = (ToolName, char)> + '_ {
        self.actions
            .iter()
            .zip(&self.bindings)
            .filter_map(|((a, _), key)| {
                if let (Action::Tool(tool), Some(k)) = (a, key) {
                    Some((*tool, *k))
                } else {
                    None
                }
            })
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
                    .map(|i| WindowKey::Action(self.actions[i].0));
            }
            _ => {}
        }
        if let Some(c) = pad_digit(physical) {
            return self
                .bindings
                .iter()
                .position(|&key| key == Some(c))
                .map(|i| WindowKey::Action(self.actions[i].0));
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
            .map(|i| WindowKey::Action(self.actions[i].0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_pick_tools_are_checked_and_remapped_by_name() {
        let parse = |lines: &str| Hotkeys::parse("keys", &format!("[Hotkeys]\n{lines}"));
        for bad in [
            "Tool.A=B\nTool.A=I",
            "Tool.=B",
            "Tool.X.X=B",
            "Tool.A=G",
            "Tool.Any=K\nTool.Other=K",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        let mut pack = parse("Tool.Service=K\nTool.Custom=L").unwrap();
        let user = parse("Tool.Custom=B\nTool.Service=J\nTool.Unmounted=I").unwrap();
        pack.apply_user(&user);
        assert_eq!(
            pack.tools()
                .map(|(name, key)| (name.as_str().to_owned(), key))
                .collect::<Vec<_>>(),
            [("Service".to_owned(), 'J'), ("Custom".to_owned(), 'B')]
        );
        assert_eq!(
            pack.resolve(KeyCode::KeyJ, &Key::Character("j".into())),
            command_named("Tool.Service")
        );
        assert_eq!(
            pack.resolve(KeyCode::KeyI, &Key::Character("i".into())),
            None
        );
    }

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

    #[test]
    fn named_screen_shortcuts_can_be_unbound_and_share_the_command_bar() {
        let key = "Select.Controlled";
        let selector = ToolName::new("Controlled").unwrap();
        let action = Action::Select(selector);
        let ini = "[Hotkeys]\nSelect.Controlled=Unbound";
        let keys = Hotkeys::parse("keys", ini).unwrap();
        assert_eq!(keys.selectors().collect::<Vec<_>>(), [selector]);
        assert_eq!(keys.binding(action), None);
        let bound = Hotkeys::parse("keys", &ini.replace("Unbound", "Num9")).unwrap();
        assert_eq!(bound.binding(action), Some('9'));
        assert_eq!(command_named(key), Some(WindowKey::Action(action)));
        assert!(Hotkeys::parse("keys", &format!("{ini}\n{key}=Num9")).is_err());
    }
}
