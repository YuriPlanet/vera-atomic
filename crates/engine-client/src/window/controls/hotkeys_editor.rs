// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! User overrides never modify the pack. The session owns the editable draft.
use super::*;
use std::path::PathBuf;

pub(super) struct Draft {
    keys: Vec<Option<char>>,
    index: usize,
    message: String,
}
fn path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
        .map(|p| p.join("VERA-Atomic").join("hotkeys.ini"))
}
fn encode(actions: &[(Action, String)], keys: &[Option<char>]) -> String {
    let mut out = String::from("[Hotkeys]\n");
    for ((action, name), key) in actions.iter().zip(keys) {
        if let Some(c) = key {
            out.push_str(&format!("{name}={}\n", shortcut(*c)));
        } else if action.optional() {
            out.push_str(&format!("{name}=Unbound\n"));
        }
    }
    out
}
impl Hotkeys {
    pub(crate) fn with_user(mut self) -> Self {
        self.defaults = Some(self.bindings.clone());
        if let Some(path) = path()
            && path
                .metadata()
                .is_ok_and(|m| m.len() <= Self::MAX_BYTES as u64)
            && let Ok(text) = std::fs::read_to_string(path)
            && let Ok(saved) = Self::parse("user", &text)
        {
            self.apply_user(&saved);
        }
        self
    }
    pub(super) fn apply_user(&mut self, saved: &Self) {
        // User overrides cannot create tools in another pack or depend on
        // the order of the pack's bindings.
        let keys: Vec<_> = self
            .actions
            .iter()
            .zip(&self.bindings)
            .map(|((action, _), current)| {
                saved
                    .actions
                    .iter()
                    .position(|a| a.0 == *action)
                    .map_or(*current, |i| saved.bindings[i])
            })
            .collect();
        if keys
            .iter()
            .enumerate()
            .all(|(i, k)| k.is_none() || !keys[..i].contains(k))
        {
            self.bindings = keys;
        }
    }
    pub(crate) fn editing(&self) -> bool {
        self.editor.is_some()
    }
    pub(crate) fn edit(&mut self) {
        self.editor = Some(Draft {
            keys: self.bindings.clone(),
            index: 0,
            message: String::new(),
        });
    }
    pub(crate) fn instructions(&self) -> Option<Vec<String>> {
        let edit = self.editor.as_ref()?;
        let mut out = vec![
            "Up/Down: action   Letter/Space: bind   Backspace: defaults".into(),
            "Enter: save    Esc: cancel".into(),
            edit.message.clone(),
        ];
        if self.actions[edit.index].0.optional() {
            out.insert(2, "Numpad 0-9: bind   Delete: clear".to_owned());
        }
        let start = edit.index.saturating_sub(3);
        for (i, (_, name)) in self.actions.iter().enumerate().skip(start).take(7) {
            out.push(format!(
                "{} {name}    {}",
                if i == edit.index { ">" } else { " " },
                match edit.keys[i] {
                    None => "-".to_string(),
                    Some(c) => shortcut(c),
                }
            ))
        }
        Some(out)
    }
    pub(crate) fn edit_key(&mut self, code: KeyCode, key: &Key) -> bool {
        let Some(draft) = &mut self.editor else {
            return false;
        };
        let n = self.actions.len();
        draft.message.clear();
        match code {
            KeyCode::Escape => self.editor = None,
            KeyCode::ArrowUp => draft.index = (draft.index + n - 1) % n,
            KeyCode::ArrowDown => draft.index = (draft.index + 1) % n,
            KeyCode::Delete if self.actions[draft.index].0.optional() => {
                draft.keys[draft.index] = None
            }
            KeyCode::Backspace => {
                draft.keys = self.defaults.as_ref().unwrap_or(&self.bindings).clone()
            }
            KeyCode::Enter => {
                let text = encode(&self.actions, &draft.keys);
                if Self::parse("user", &text).is_err() {
                    draft.message = "Invalid key combination".into();
                    return true;
                }
                if let Some(dest) = path()
                    && let Some(base) = dest.parent()
                    && std::fs::create_dir_all(base).is_ok()
                    && std::fs::write(&dest, text).is_ok()
                {
                    self.bindings = std::mem::take(&mut draft.keys);
                    self.editor = None
                } else {
                    draft.message = "Cannot save user settings".into()
                }
            }
            _ => {
                let c = if self.actions[draft.index].0.optional()
                    && let Some(c) = pad_digit(code)
                {
                    c
                } else if code == KeyCode::Space {
                    ' '
                } else if let Key::Character(s) = key
                    && s.len() == 1
                    && s.as_bytes()[0].is_ascii_alphabetic()
                {
                    char::from(s.as_bytes()[0].to_ascii_uppercase())
                } else {
                    return true;
                };
                if let Some(other) = draft.keys.iter().position(|k| *k == Some(c))
                    && other != draft.index
                {
                    draft.message = format!("Already bound to {}", self.actions[other].1);
                } else {
                    draft.keys[draft.index] = Some(c)
                }
            }
        }
        true
    }
}
#[test]
fn edit_is_staged_conflict_checked_and_round_trips() {
    let mut h = Hotkeys::default();
    h.edit();
    h.edit_key(KeyCode::KeyX, &Key::Character("x".into()));
    assert!(h.instructions().unwrap()[2].contains("Scatter"));
    h.edit_key(KeyCode::KeyB, &Key::Character("b".into()));
    let saved = Hotkeys::parse(
        "saved",
        &encode(&h.actions, &h.editor.as_ref().unwrap().keys),
    )
    .unwrap();
    assert_eq!(saved.binding(Action::Stop), Some('B'));
    h.edit_key(KeyCode::Escape, &Key::Character("b".into()));
    assert_eq!(h.binding(Action::Stop), Some('S'));
}

#[test]
fn rail_overrides_handle_partial_files_clear_and_keypad_conflict() {
    let mut h = Hotkeys::parse("pack", "[Hotkeys]\nRail1=Num1\nRail2=Num2\n").unwrap();
    let old = Hotkeys::parse("user", "[Hotkeys]\nRail1=Num0\n").unwrap();
    h.apply_user(&old);
    assert_eq!(h.binding(Action::Rail(Some(0))), Some('0'));
    assert_eq!(h.binding(Action::Rail(Some(1))), Some('2'));
    h.edit();
    let key = Key::Character("0".into());
    h.edit_key(KeyCode::ArrowUp, &key);
    h.edit_key(KeyCode::Numpad0, &key);
    assert!(h.instructions().unwrap()[3].contains("Already bound to Rail1"));
    h.edit_key(KeyCode::Delete, &key);
    let saved = Hotkeys::parse(
        "saved",
        &encode(&h.actions, &h.editor.as_ref().unwrap().keys),
    )
    .unwrap();
    h.apply_user(&saved);
    assert_eq!(h.binding(Action::Rail(Some(1))), None);
}
