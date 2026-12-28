// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Local presentation-only key bindings; never part of simulation or recordings.
mod binding;
use super::groups::GroupAction;
use crate::ini;
use crate::sidebar::{TacticalAbility, ToolName};
pub(crate) use binding::{Binding, Mods, ReservedKey, Trigger};
use std::io;
#[cfg(test)]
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
    SelectOrder,
    Cancel,
    Scroll,
    ZoomIn,
    ZoomOut,
    PanLeft,
    PanRight,
    PanDown,
    PanUp,
    ForceAttack,
    ForceMove,
    AttackMoveTarget,
    GuardTarget,
    Group(usize, GroupAction),
    Diplomacy,
    EditKeys,
    View(usize),
    SetView(usize),
    Slower,
    Faster,
    TogglePause,
    ToggleFxMute,
    ToggleEvaMute,
    Confirm,
    ConfirmSecondary,
    Chat,
    BeaconNote,
    DeleteBeacon,
}

impl Action {
    pub(crate) fn chord(self) -> Option<super::Chord> {
        use super::{Chord, TargetMode};
        Some(match self {
            Self::ForceAttack => Chord::Order(TargetMode::ForceAttack),
            Self::ForceMove => Chord::ForceMove,
            Self::AttackMoveTarget => Chord::Order(TargetMode::AttackMove),
            Self::GuardTarget => Chord::Order(TargetMode::Guard),
            _ => return None,
        })
    }
    pub(crate) fn key(self) -> WindowKey {
        match self {
            Self::Group(i, GroupAction::Recall) => WindowKey::Group(i),
            Self::PanLeft => WindowKey::Left,
            Self::PanRight => WindowKey::Right,
            Self::PanDown => WindowKey::Down,
            Self::PanUp => WindowKey::Up,
            _ => WindowKey::Action(self),
        }
    }
    fn conflicts_with(self, other: Self) -> bool {
        if self == Self::Scroll || other == Self::Scroll {
            let tap = if self == Self::Scroll { other } else { self };
            return tap.chord().is_some()
                || matches!(
                    tap,
                    Self::SelectOrder | Self::FormationLine | Self::SelectType | Self::Scroll
                );
        }
        true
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

pub(crate) fn shortcut(key: Binding) -> String {
    key.to_string()
}

const ACTIONS: &[(Action, &str, &str)] = &[
    (Action::Stop, "Stop", "S"),
    (Action::Scatter, "Scatter", "X"),
    (Action::Cheer, "Cheer", "C"),
    (Action::Guard, "Guard", "G"),
    (Action::Deploy, "Deploy", "D"),
    (Action::Route, "Route", "Z"),
    (Action::Structure, "Structure", "Q"),
    (Action::Defense, "Defense", "W"),
    (Action::Infantry, "Infantry", "E"),
    (Action::Unit, "Unit", "R"),
    (Action::SelectType, "SelectType", "T"),
    (Action::Home, "Home", "H"),
    (Action::Event, "Event", "Space"),
    (Action::FormationLine, "FormationLine", "F"),
    (Action::FormationLock, "FormationLock", "O"),
    (Action::NextUnit, "NextUnit", "M"),
    (Action::PreviousUnit, "PreviousUnit", "N"),
    (Action::Combat, "Combat", "P"),
    (Action::Rank, "Rank", "Y"),
    (Action::Health, "Health", "U"),
    (Action::Follow, "Follow", "V"),
    (Action::AttackMove, "AttackMove", "A"),
    (Action::SelectOrder, "SelectOrder", "MouseLeft"),
    (Action::Cancel, "Cancel", "MouseRight"),
    (Action::Scroll, "Scroll", "MouseRight"),
    (Action::ZoomIn, "ZoomIn", "WheelUp"),
    (Action::ZoomOut, "ZoomOut", "WheelDown"),
    (Action::ForceAttack, "ForceAttack", "Ctrl+MouseLeft"),
    (Action::ForceMove, "ForceMove", "Alt+MouseLeft"),
    (
        Action::AttackMoveTarget,
        "AttackMoveTarget",
        "Ctrl+Shift+MouseLeft",
    ),
    (Action::GuardTarget, "GuardTarget", "Ctrl+Alt+MouseLeft"),
    (Action::PanLeft, "PanLeft", "ArrowLeft"),
    (Action::PanRight, "PanRight", "ArrowRight"),
    (Action::PanUp, "PanUp", "ArrowUp"),
    (Action::PanDown, "PanDown", "ArrowDown"),
    (Action::Diplomacy, "Diplomacy", "Tab"),
    (Action::EditKeys, "EditKeys", "Ctrl+K"),
    (Action::View(0), "View1", "F1"),
    (Action::View(1), "View2", "F2"),
    (Action::View(2), "View3", "F3"),
    (Action::View(3), "View4", "F4"),
    (Action::SetView(0), "SetView1", "Ctrl+F1"),
    (Action::SetView(1), "SetView2", "Ctrl+F2"),
    (Action::SetView(2), "SetView3", "Ctrl+F3"),
    (Action::SetView(3), "SetView4", "Ctrl+F4"),
    (Action::Slower, "Slower", "F6"),
    (Action::Faster, "Faster", "F7"),
    (Action::TogglePause, "TogglePause", "Pause"),
    (Action::ToggleFxMute, "ToggleFxMute", "Unbound"),
    (Action::ToggleEvaMute, "ToggleEvaMute", "Unbound"),
    (Action::Confirm, "Confirm", "Enter"),
    (Action::ConfirmSecondary, "ConfirmSecondary", "NumpadEnter"),
    (Action::Chat, "Chat", "Backslash"),
    (Action::BeaconNote, "BeaconNote", "Backspace"),
    (Action::DeleteBeacon, "DeleteBeacon", "Delete"),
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
        (matches!(
            action,
            Action::Stop
                | Action::Scatter
                | Action::Cheer
                | Action::Guard
                | Action::Deploy
                | Action::Route
                | Action::Structure
                | Action::Defense
                | Action::Infantry
                | Action::Unit
                | Action::SelectType
                | Action::Home
                | Action::Event
                | Action::FormationLock
                | Action::NextUnit
                | Action::PreviousUnit
                | Action::Combat
                | Action::Rank
                | Action::Health
                | Action::Follow
                | Action::AttackMove
                | Action::View(_)
                | Action::SetView(_)
        ) && key.eq_ignore_ascii_case(name))
        .then_some(*action)
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WindowKey {
    Action(Action),
    Group(usize),
    Escape,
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CameraSettings {
    pub smooth_zoom: bool,
    pub zoom_speed: u16,
    pub scroll_speed: u16,
}

impl Default for CameraSettings {
    fn default() -> Self {
        Self {
            smooth_zoom: true,
            zoom_speed: 100,
            scroll_speed: 100,
        }
    }
}

impl CameraSettings {
    fn set(&mut self, key: &str, value: &str) -> Option<()> {
        let speed = || value.parse::<u16>().ok().filter(|v| (10..=400).contains(v));
        match key {
            "smoothzoom" => {
                self.smooth_zoom = match value.to_ascii_lowercase().as_str() {
                    "true" | "yes" | "1" => true,
                    "false" | "no" | "0" => false,
                    _ => return None,
                }
            }
            "zoomspeed" => self.zoom_speed = speed()?,
            "scrollspeed" => self.scroll_speed = speed()?,
            _ => return None,
        }
        Some(())
    }
}

pub struct Hotkeys {
    actions: Vec<(Action, String)>,
    defaults: Option<Vec<Option<Binding>>>,
    editor: Option<editor::Draft>,
    bindings: Vec<Option<Binding>>,
    explicit: Vec<bool>,
    pub(crate) camera: CameraSettings,
    camera_keys: std::collections::BTreeSet<String>,
}

impl Default for Hotkeys {
    fn default() -> Self {
        let mut actions = Vec::new();
        let mut bindings = Vec::new();
        let mut bind = |action, name: &str, value: &str| {
            actions.push((action, name.to_owned()));
            bindings.push(
                (value != "Unbound").then(|| Binding::parse(value).expect("valid default binding")),
            );
        };
        for &(action, name, value) in ACTIONS {
            bind(action, name, value);
        }
        for (i, digit) in (1..=9).chain([0]).enumerate() {
            for (action, prefix, modifier) in [
                (GroupAction::Recall, "", ""),
                (GroupAction::Assign, "Assign", "Ctrl+"),
                (GroupAction::Add, "Add", "Shift+"),
                (GroupAction::Center, "Center", "Alt+"),
            ] {
                bind(
                    Action::Group(i, action),
                    &format!("{prefix}Group{digit}"),
                    &format!("{modifier}Digit{digit}"),
                );
            }
        }
        Self {
            explicit: vec![false; actions.len()],
            defaults: None,
            editor: None,
            actions,
            bindings,
            camera: Default::default(),
            camera_keys: Default::default(),
        }
    }
}

impl Hotkeys {
    pub(crate) const MAX_BYTES: usize = 65_536;

    fn conflict(&self, keys: &[Option<Binding>], index: usize, binding: Binding) -> Option<usize> {
        keys.iter().enumerate().find_map(|(i, key)| {
            (i != index
                && *key == Some(binding)
                && self.actions[index].0.conflicts_with(self.actions[i].0))
            .then_some(i)
        })
    }

    pub(crate) fn parse(source: &str, text: &str) -> io::Result<Self> {
        let invalid = |line, message: &str| {
            io::Error::other(ini::diagnostic(source, "Hotkeys", line, message))
        };
        if text.len() > Self::MAX_BYTES {
            return Err(invalid(0, "hotkeys INI exceeds 65536 bytes"));
        }
        let mut result = Self::default();
        let mut lines = vec![0; result.actions.len()];
        let (mut hotkeys, mut camera, mut in_camera) = (false, false, false);
        for line in ini::lines(text) {
            if line.content.starts_with('[') {
                match line.section().map(str::trim) {
                    Some(s) if !hotkeys && s.eq_ignore_ascii_case("Hotkeys") => {
                        hotkeys = true;
                        in_camera = false;
                    }
                    Some(s) if !camera && s.eq_ignore_ascii_case("Camera") => {
                        camera = true;
                        in_camera = true;
                    }
                    _ => {
                        return Err(invalid(
                            line.number,
                            "expected one [Hotkeys] and optional [Camera]",
                        ));
                    }
                }
                continue;
            }
            if !hotkeys && !camera {
                return Err(invalid(line.number, "field outside section"));
            }
            let (name, value) = line
                .pair()
                .ok_or_else(|| invalid(line.number, "expected name=value"))?;
            let (name, value) = (name.trim(), value.trim());
            if in_camera {
                let key = name.to_ascii_lowercase();
                if !result.camera_keys.insert(key.clone())
                    || result.camera.set(&key, value).is_none()
                {
                    return Err(io::Error::other(ini::diagnostic(
                        source,
                        "Camera",
                        line.number,
                        format!(
                            "invalid or duplicate {name} (SmoothZoom is boolean, speeds are 10..400)"
                        ),
                    )));
                }
                continue;
            }
            let index = if let Some(i) = result
                .actions
                .iter()
                .position(|(_, n)| n.eq_ignore_ascii_case(name))
            {
                i
            } else {
                let action = optional_action(name)
                    .or_else(|| {
                        name.strip_prefix("Tool.")
                            .and_then(ToolName::new)
                            .map(Action::Tool)
                    })
                    .ok_or_else(|| invalid(line.number, &format!("unknown action {name}")))?;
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
                result.explicit.push(false);
                lines.push(0);
                result.actions.len() - 1
            };
            if result.explicit[index] {
                return Err(invalid(line.number, &format!("duplicate action {name}")));
            }
            result.explicit[index] = true;
            lines[index] = line.number;
            result.bindings[index] = if value.eq_ignore_ascii_case("Unbound") {
                None
            } else {
                Some(
                    Binding::parse(value)
                        .filter(|k| k.valid_for(result.actions[index].0))
                        .ok_or_else(|| {
                            invalid(line.number, &format!("invalid binding for {name}: {value}"))
                        })?,
                )
            };
        }
        if !hotkeys {
            return Err(invalid(0, "hotkeys INI requires [Hotkeys]"));
        }
        for (i, key) in result.bindings.iter().enumerate() {
            if let Some(key) = *key
                && let Some(first) = result.conflict(&result.bindings[..i], i, key)
            {
                return Err(invalid(
                    lines[first].max(lines[i]),
                    &format!("hotkeys conflict: {key}"),
                ));
            }
        }
        Ok(result)
    }

    pub(crate) fn binding(&self, action: Action) -> Option<Binding> {
        self.actions
            .iter()
            .position(|entry| entry.0 == action)
            .and_then(|i| self.bindings[i])
    }

    pub(crate) fn label(&self, action: Action) -> String {
        self.binding(action)
            .map(shortcut)
            .unwrap_or_else(|| "-".into())
    }

    pub(crate) fn selectors(&self) -> impl Iterator<Item = ToolName> + '_ {
        self.actions.iter().filter_map(|(a, _)| match a {
            Action::Select(name) => Some(*name),
            _ => None,
        })
    }

    pub(crate) fn tools(&self) -> impl Iterator<Item = (ToolName, Option<Binding>)> + '_ {
        self.actions
            .iter()
            .zip(&self.bindings)
            .filter_map(|((a, _), key)| match a {
                Action::Tool(tool) => Some((*tool, *key)),
                _ => None,
            })
    }

    pub(crate) fn lookup(&self, binding: Binding) -> Option<Action> {
        if matches!(binding.trigger, Trigger::Code(code) if binding.mods.reserved(code).is_some()) {
            return None;
        }
        let find = |key| {
            self.actions
                .iter()
                .zip(&self.bindings)
                .find_map(|((a, _), k)| (*a != Action::Scroll && *k == Some(key)).then_some(*a))
        };
        if let Some(a) = find(binding) {
            return Some(a);
        }
        let mods = binding.mods;
        if mods.ctrl
            && mods.shift
            && mods.alt
            && let Some(Action::AttackMoveTarget) = find(Binding {
                mods: Mods { alt: false, ..mods },
                ..binding
            })
        {
            return Some(Action::AttackMoveTarget);
        }
        let plain = find(Binding {
            mods: Mods::default(),
            ..binding
        })?;
        let allow = match plain {
            Action::Confirm
            | Action::ConfirmSecondary
            | Action::BeaconNote
            | Action::Chat
            | Action::DeleteBeacon => !mods.ctrl && !mods.alt,
            Action::Route
            | Action::SelectOrder
            | Action::Cancel
            | Action::ZoomIn
            | Action::ZoomOut => true,
            Action::Combat
            | Action::Rank
            | Action::Health
            | Action::FormationLine
            | Action::PanUp
            | Action::PanLeft
            | Action::PanRight
            | Action::PanDown => !mods.ctrl && !mods.alt,
            _ => false,
        };
        allow.then_some(plain)
    }

    #[cfg(test)]
    pub(crate) fn resolve(&self, physical: KeyCode, logical: &Key) -> Option<WindowKey> {
        self.lookup(Binding {
            trigger: Trigger::keyboard(physical, logical)?,
            mods: Default::default(),
        })
        .map(Action::key)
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
                .map(|(name, key)| (name.as_str().to_owned(), key.unwrap().to_string()))
                .collect::<Vec<_>>(),
            [
                ("Service".to_owned(), "J".to_owned()),
                ("Custom".to_owned(), "B".to_owned())
            ]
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
        assert_eq!(custom.binding(Action::FormationLine), Binding::parse("J"));
        assert_eq!(custom.binding(Action::FormationLock), Binding::parse("I"));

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
    fn navigation_can_be_overridden_without_conflicts() {
        let keys = Hotkeys::parse(
            "keys.ini",
            "[Hotkeys]\nEvent=V\nFollow=T\nHome=Space\nSelectType=H\n",
        )
        .unwrap();
        assert_eq!(
            keys.resolve(KeyCode::Space, &Key::Character(" ".into())),
            Some(WindowKey::Action(Action::Home))
        );
        assert_eq!(
            keys.resolve(KeyCode::KeyV, &Key::Character("v".into())),
            Some(WindowKey::Action(Action::Event))
        );
    }

    #[test]
    fn named_screen_shortcuts_can_be_unbound_and_share_the_command_bar() {
        let key = "Select.TemporaryControl";
        let selector = ToolName::new("TemporaryControl").unwrap();
        let action = Action::Select(selector);
        let ini = "[Hotkeys]\nSelect.TemporaryControl=Unbound";
        let keys = Hotkeys::parse("keys", ini).unwrap();
        assert_eq!(keys.selectors().collect::<Vec<_>>(), [selector]);
        assert_eq!(keys.binding(action), None);
        let bound = Hotkeys::parse("keys", &ini.replace("Unbound", "Num9")).unwrap();
        assert_eq!(bound.binding(action), Binding::parse("Num9"));
        assert_eq!(command_named(key), Some(WindowKey::Action(action)));
        assert!(Hotkeys::parse("keys", &format!("{ini}\n{key}=Num9")).is_err());
    }
}
