// Copyright (c) 2026 VERA Atomic Contributors
// SPDX-License-Identifier: GPL-3.0-only

//! Stage changes in memory. A failed validation or write leaves the live map untouched.
use super::*;
use winit::keyboard::KeyCode;

pub(super) struct Draft {
    keys: Vec<Option<Binding>>,
    index: usize,
    message: String,
    capture: bool,
}

fn encode(
    actions: &[(Action, String)],
    keys: &[Option<Binding>],
    camera: CameraSettings,
) -> String {
    let mut out = String::from("[Hotkeys]\n");
    for ((_, name), key) in actions.iter().zip(keys) {
        let value = key.map(shortcut).unwrap_or_else(|| "Unbound".into());
        out.push_str(&format!("{name}={value}\n"));
    }
    out.push_str(&format!(
        "\n[Camera]\nSmoothZoom={}\nZoomSpeed={}\nScrollSpeed={}\n",
        camera.smooth_zoom, camera.zoom_speed, camera.scroll_speed
    ));
    out
}

impl Hotkeys {
    pub(crate) fn with_user(mut self) -> Self {
        self.defaults = Some(self.bindings.clone());
        if let Some(path) = crate::window::profile_path("hotkeys.ini")
            && path.is_file()
        {
            let load = || -> io::Result<Self> {
                if path.metadata()?.len() > Self::MAX_BYTES as u64 {
                    return Err(io::Error::other("hotkeys.ini exceeds 65536 bytes"));
                }
                Self::parse("user/hotkeys.ini", &std::fs::read_to_string(path)?)
            };
            match load() {
                Ok(saved) => self.apply_user(&saved),
                Err(error) => eprintln!("Ignoring user/hotkeys.ini: {error}"),
            }
        }
        self
    }

    pub(super) fn apply_user(&mut self, saved: &Self) {
        // Never create a tool absent from this pack, nor override unspecified actions.
        let mut keys = self.bindings.clone();
        for ((action, _), key) in self.actions.iter().zip(&mut keys) {
            if let Some(i) = saved.actions.iter().position(|a| a.0 == *action)
                && saved.explicit[i]
            {
                *key = saved.bindings[i];
            }
        }
        for (i, key) in keys.iter().enumerate() {
            if let Some(key) = *key
                && let Some(j) = self.conflict(&keys[..i], i, key)
            {
                eprintln!(
                    "Ignoring user/hotkeys.ini: {key} conflicts with {} and {}",
                    self.actions[i].1, self.actions[j].1
                );
                return;
            }
        }
        self.bindings = keys;
        for key in &saved.camera_keys {
            match key.as_str() {
                "smoothzoom" => self.camera.smooth_zoom = saved.camera.smooth_zoom,
                "zoomspeed" => self.camera.zoom_speed = saved.camera.zoom_speed,
                "scrollspeed" => self.camera.scroll_speed = saved.camera.scroll_speed,
                _ => unreachable!(),
            }
        }
    }

    fn write_profile(&self, keys: &[Option<Binding>], camera: CameraSettings) -> io::Result<()> {
        let text = encode(&self.actions, keys, camera);
        Self::parse("user/hotkeys.ini", &text)?;
        let dest = crate::window::profile_path("hotkeys.ini")
            .ok_or_else(|| io::Error::other("No user profile"))?;
        if let Some(dir) = dest.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let pending = dest.with_extension(format!("{}.tmp", std::process::id()));
        std::fs::write(&pending, text)?;
        std::fs::rename(pending, dest)
    }

    pub(crate) fn save_camera(&mut self, camera: CameraSettings) -> io::Result<()> {
        self.write_profile(&self.bindings, camera)?;
        self.camera = camera;
        Ok(())
    }

    pub(crate) fn cancel_edit(&mut self) {
        self.editor = None;
    }

    pub(crate) fn editing(&self) -> bool {
        self.editor.is_some()
    }

    pub(crate) fn edit(&mut self) {
        self.editor = Some(Draft {
            keys: self.bindings.clone(),
            index: 0,
            message: String::new(),
            capture: false,
        });
    }

    pub(crate) fn page_start(&self) -> usize {
        self.editor.as_ref().map_or(0, |d| {
            d.index
                .saturating_sub(3)
                .min(self.actions.len().saturating_sub(7))
        })
    }

    pub(crate) fn capture_index(&mut self, index: usize) {
        if let Some(d) = &mut self.editor
            && index < self.actions.len()
        {
            d.index = index;
            d.capture = true;
            d.message = "请按键、单击鼠标或滚动滚轮，Esc 取消录入".into();
        }
    }

    pub(crate) fn capturing(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.capture)
    }

    pub(crate) fn instructions(&self) -> Option<Vec<String>> {
        let edit = self.editor.as_ref()?;
        let mut out = vec![
            "单击动作或用 ↑ ↓ 选择，再按键、单击鼠标或滚动滚轮".into(),
            "Delete 清除    Backspace 恢复默认    Enter 保存    Esc 取消".into(),
            edit.message.clone(),
        ];
        let start = self.page_start();
        for (i, (_, name)) in self.actions.iter().enumerate().skip(start).take(7) {
            out.push(format!(
                "{} {name}   {}",
                if i == edit.index { ">" } else { " " },
                edit.keys[i].map(shortcut).unwrap_or_else(|| "-".into())
            ));
        }
        Some(out)
    }

    pub(crate) fn edit_input(&mut self, trigger: Trigger, mods: Mods) -> bool {
        let Some(mut draft) = self.editor.take() else {
            return false;
        };
        let n = self.actions.len();
        draft.message.clear();
        match trigger {
            Trigger::Code(KeyCode::Escape) if draft.capture => draft.capture = false,
            Trigger::Code(KeyCode::Escape) => return true,
            Trigger::Code(KeyCode::ArrowUp) if !draft.capture && mods == Mods::default() => {
                draft.index = (draft.index + n - 1) % n
            }
            Trigger::Code(KeyCode::ArrowDown) if !draft.capture && mods == Mods::default() => {
                draft.index = (draft.index + 1) % n
            }
            Trigger::Code(KeyCode::PageUp) if !draft.capture => {
                draft.index = draft.index.saturating_sub(7)
            }
            Trigger::Code(KeyCode::PageDown) if !draft.capture => {
                draft.index = (draft.index + 7).min(n - 1)
            }
            Trigger::Code(KeyCode::Delete) if !draft.capture => draft.keys[draft.index] = None,
            Trigger::Code(KeyCode::Backspace) if !draft.capture => {
                draft.keys = self.defaults.as_ref().unwrap_or(&self.bindings).clone()
            }
            Trigger::Code(KeyCode::Enter) if !draft.capture => {
                match self.write_profile(&draft.keys, self.camera) {
                    Ok(()) => {
                        self.bindings = draft.keys;
                        return true;
                    }
                    Err(error) => draft.message = format!("保存失败，{error}"),
                }
            }
            Trigger::Code(
                KeyCode::ControlLeft
                | KeyCode::ControlRight
                | KeyCode::AltLeft
                | KeyCode::AltRight
                | KeyCode::ShiftLeft
                | KeyCode::ShiftRight,
            ) => {}
            _ => {
                let key = Binding { trigger, mods };
                if !key.valid_for(self.actions[draft.index].0)
                    || Binding::parse(&key.to_string()) != Some(key)
                {
                    draft.message = "该按键已保留或不适用于此动作".into();
                } else if let Some(other) = self.conflict(&draft.keys, draft.index, key) {
                    draft.message = format!("已绑定到 {}", self.actions[other].1);
                } else {
                    draft.capture = false;
                    draft.keys[draft.index] = Some(key);
                }
            }
        }
        self.editor = Some(draft);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(h: &mut Hotkeys, key: KeyCode) {
        assert!(h.edit_input(Trigger::Code(key), Mods::default()));
    }
    fn draft(h: &Hotkeys) -> Hotkeys {
        Hotkeys::parse(
            "saved",
            &encode(&h.actions, &h.editor.as_ref().unwrap().keys, h.camera),
        )
        .unwrap()
    }

    #[test]
    fn edit_is_staged_conflict_checked_and_round_trips() {
        let mut h = Hotkeys::default();
        h.edit();
        key(&mut h, KeyCode::KeyX);
        assert!(h.instructions().unwrap()[2].contains("Scatter"));
        key(&mut h, KeyCode::KeyB);
        assert_eq!(draft(&h).label(Action::Stop), "B");
        key(&mut h, KeyCode::Backspace);
        assert_eq!(draft(&h).label(Action::Stop), "S");
        key(&mut h, KeyCode::Delete);
        assert_eq!(draft(&h).binding(Action::Stop), None);
        key(&mut h, KeyCode::Escape);
        assert_eq!(h.label(Action::Stop), "S");
    }

    #[test]
    fn view_bindings_preserve_system_diagnostics_and_editor_escape() {
        for bad in [
            "View1=F2",
            "SetView4=Ctrl+F3",
            "View1=F6",
            "Faster=Pause",
            "Confirm=Delete",
            "Chat=NumpadEnter",
            "View1=Alt+F1",
            "View2=Alt+F3",
            "View3=Shift+F4",
            "View4=Alt+F4",
            "View4=Ctrl+Alt+Delete",
            "TogglePause=Alt+Tab",
            "Slower=F5",
            "Faster=Ctrl+F9",
            "Chat=Escape",
        ] {
            assert!(
                Hotkeys::parse("keys", &format!("[Hotkeys]\n{bad}")).is_err(),
                "{bad}"
            );
        }
        let mut h = Hotkeys::parse("keys", "[Hotkeys]\nView1=Unbound\nStop=F1").unwrap();
        h.edit();
        h.capture_index(0);
        key(&mut h, KeyCode::F7);
        assert!(h.instructions().unwrap()[2].contains("Faster"));
        let shift = Mods {
            shift: true,
            ..Mods::default()
        };
        h.edit_input(Trigger::Code(KeyCode::F4), shift);
        assert!(h.capturing());
        assert_eq!(draft(&h).label(Action::Stop), "F1");
        key(&mut h, KeyCode::Escape);
        assert!(h.editing() && !h.capturing());
        h.capture_index(0);
        h.edit_input(Trigger::Code(KeyCode::F2), shift);
        assert_eq!(draft(&h).label(Action::Stop), "Shift+F2");
        key(&mut h, KeyCode::Escape);
        assert!(!h.editing());
        assert_eq!(h.label(Action::Stop), "F1");
    }

    #[test]
    fn rail_overrides_handle_partial_files_clear_and_keypad_conflict() {
        let mut h = Hotkeys::parse("pack", "[Hotkeys]\nRail1=Num1\nRail2=Num2\nStop=I\n").unwrap();
        let user = Hotkeys::parse("user", "[Hotkeys]\nRail1=Num0\n").unwrap();
        h.apply_user(&user);
        assert_eq!(h.label(Action::Rail(Some(0))), "Num0");
        assert_eq!(h.label(Action::Rail(Some(1))), "Num2");
        assert_eq!(h.label(Action::Stop), "I");
        h.edit();
        key(&mut h, KeyCode::ArrowUp);
        key(&mut h, KeyCode::Numpad0);
        assert!(h.instructions().unwrap()[2].contains("已绑定到 Rail1"));
        key(&mut h, KeyCode::Delete);
        h.apply_user(&draft(&h));
        assert_eq!(h.binding(Action::Rail(Some(1))), None);
    }

    #[test]
    fn camera_and_mouse_overrides_share_one_round_trip() {
        let keys=Hotkeys::parse("pack","[Hotkeys]\nDeploy=MouseBack\nScroll=MouseMiddle\nAttackMove=Alt+J\nForceAttack=Ctrl+MouseForward\nZoomIn=Equal\nGroup1=Ctrl+Q\n[Camera]\nSmoothZoom=no\nZoomSpeed=400\nScrollSpeed=10\n").unwrap();
        let text = encode(&keys.actions, &keys.bindings, keys.camera);
        let mut h = Hotkeys::default();
        h.apply_user(&Hotkeys::parse("user", &text).unwrap());
        assert_eq!(h.label(Action::Scroll), "MouseMiddle");
        assert_eq!(h.label(Action::Deploy), "MouseBack");
        assert_eq!(h.label(Action::ForceAttack), "Ctrl+MouseForward");
        assert_eq!(h.label(Action::AttackMove), "Alt+J");
        assert_eq!(h.label(Action::ZoomIn), "Equal");
        assert_eq!(
            h.camera,
            CameraSettings {
                smooth_zoom: false,
                zoom_speed: 400,
                scroll_speed: 10
            }
        );
        for bad in [
            "Scroll=WheelUp",
            "Scroll=MouseLeft",
            "Stop=Ctrl+Ctrl+X",
            "Guard=Ctrl+Digit1",
            "SelectOrder=WheelDown",
            "[Camera]\nSmoothZoom=fast",
            "[Camera]\nZoomSpeed=9",
            "[Camera]\nScrollSpeed=401",
            "[Camera]\nScrollSpeed=10\nScrollSpeed=20",
        ] {
            assert!(
                Hotkeys::parse("bad", &format!("[Hotkeys]\n{bad}")).is_err(),
                "{bad}"
            );
        }
    }
}
