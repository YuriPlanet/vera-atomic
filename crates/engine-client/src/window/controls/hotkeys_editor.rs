// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! User overrides never modify the pack. The session owns the editable draft.
use super::*;
use std::path::PathBuf;

pub(super) struct Draft {
    keys: [Option<char>; ACTIONS.len()],
    index: usize,
    message: String,
}
fn path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
        .map(|p| p.join("VERA-Atomic").join("hotkeys.ini"))
}
fn encode(keys: &[Option<char>]) -> String {
    let mut out = String::from("[Hotkeys]\n");
    for ((_, name, _), key) in ACTIONS.iter().zip(keys) {
        if let Some(c) = key {
            out.push_str(&format!(
                "{name}={}\n",
                if *c == ' ' {
                    "Space".to_owned()
                } else {
                    c.to_string()
                }
            ));
        }
    }
    out
}
impl Hotkeys {
    pub(crate) fn with_user(mut self) -> Self {
        self.defaults = Some(self.bindings);
        if let Some(path) = path()
            && path
                .metadata()
                .is_ok_and(|m| m.len() <= Self::MAX_BYTES as u64)
            && let Ok(text) = std::fs::read_to_string(path)
            && let Ok(saved) = Self::parse("user", &text)
        {
            self.bindings = saved.bindings
        }
        self
    }
    pub(crate) fn editing(&self) -> bool {
        self.editor.is_some()
    }
    pub(crate) fn edit(&mut self) {
        self.editor = Some(Draft {
            keys: self.bindings,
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
        let start = edit.index.saturating_sub(3);
        for (i, (_, name, _)) in ACTIONS.iter().enumerate().skip(start).take(7) {
            out.push(format!(
                "{} {name}    {}",
                if i == edit.index { ">" } else { " " },
                match edit.keys[i] {
                    None => "-".to_string(),
                    Some(' ') => "Space".to_string(),
                    Some(c) => c.to_string(),
                }
            ))
        }
        Some(out)
    }
    pub(crate) fn edit_key(&mut self, code: KeyCode, key: &Key) -> bool {
        let Some(draft) = &mut self.editor else {
            return false;
        };
        let n = ACTIONS.len();
        draft.message.clear();
        match code {
            KeyCode::Escape => self.editor = None,
            KeyCode::ArrowUp => draft.index = (draft.index + n - 1) % n,
            KeyCode::ArrowDown => draft.index = (draft.index + 1) % n,
            KeyCode::Backspace => draft.keys = self.defaults.unwrap_or(self.bindings),
            KeyCode::Enter => {
                let text = encode(&draft.keys);
                if Self::parse("user", &text).is_err() {
                    draft.message = "Invalid key combination".into();
                    return true;
                }
                if let Some(dest) = path()
                    && let Some(base) = dest.parent()
                    && std::fs::create_dir_all(base).is_ok()
                    && std::fs::write(&dest, text).is_ok()
                {
                    self.bindings = draft.keys;
                    self.editor = None
                } else {
                    draft.message = "Cannot save user settings".into()
                }
            }
            _ => {
                let c = if code == KeyCode::Space {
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
                    draft.message = format!("Already bound to {}", ACTIONS[other].1);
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
    let saved = Hotkeys::parse("saved", &encode(&h.editor.as_ref().unwrap().keys)).unwrap();
    assert_eq!(saved.binding(Action::Stop), Some('B'));
    h.edit_key(KeyCode::Escape, &Key::Character("b".into()));
    assert_eq!(h.binding(Action::Stop), Some('S'));
}
